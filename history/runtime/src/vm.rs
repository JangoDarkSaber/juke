//! Bytecode machine, object store, fixed-tick scheduler and transactional reload.
use crate::{
    compile::*,
    syntax::{At, Error, Res},
};
use std::{
    cell::Cell,
    collections::{BTreeMap, BTreeSet, VecDeque},
    rc::Rc,
};

#[cfg(test)]
mod native;
#[cfg(test)]
mod speed;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Handle {
    pub slot: u32,
    pub generation: u32,
}
#[derive(Clone, Copy, Default, Debug)]
pub struct Input {
    pub x: f32,
    pub y: f32,
    pub jump: bool,
    pub dash: bool,
}
#[derive(Clone, Debug)]
pub enum Val {
    None,
    Num(f32),
    Bool(bool),
    Text(Name),
    Vec([f32; 3]),
    Handle(Handle),
    Obj(Handle),
    Tuning(Handle, Name),
    Input(Input),
    Stick(f32, f32),
    Button(bool),
    Action(Rc<(Rc<Fun>, Rc<Prog>, Vec<Val>)>),
    Outcome(bool),
    Tween(Rc<TweenState>),
    /// The tick it was last restarted.
    Stopwatch(Option<u64>),
    /// The tick it finishes.
    Countdown(u64),
    Boost(Rc<Vec<Effect>>),
    /// The tasks that hold it. It is on while one of them does, so nothing ever has to switch it off.
    Flag(Rc<Vec<u64>>),
}
#[derive(Clone, Debug)]
pub struct Effect {
    name: Name,
    amount: f32,
    end: End,
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum End {
    Tick(u64),
    /// With the task that holds it.
    Task(u64),
}
impl Effect {
    /// How much it changes, up or down: half and double are equally strong.
    fn strength(&self) -> f32 {
        let a = self.amount.abs();
        if a < 1.0 { 1.0 / a } else { a }
    }
    /// Whether a new effect under the same name leaves nothing of this one to notice.
    fn is_replaced_by(&self, new: &Effect) -> bool {
        self.name == new.name
            && match (self.end, new.end) {
                (End::Tick(a), End::Tick(b)) => a <= b && self.strength().total_cmp(&new.strength()).is_le(),
                (a, b) => a == b, // one task holds one amount, the last it asked for
            }
    }
}
type Overrides = BTreeMap<Name, Val>;
#[derive(Clone, Debug)]
enum Slot {
    Val(Val),
    Tuning(Name, Overrides),
}

struct Obj {
    ty: Name,
    name: Name,
    host_id: u64,
    on_ground: bool,
    /// For a body whose movement the library works out. None until gameplay code uses it.
    motion: Option<Motion>,
    fields: Vec<(Name, Slot)>,
    /// For a body: the object it belongs to.
    owner: Option<Handle>,
    /// Tasks this object owns, by id.
    started: Vec<u64>,
}
#[derive(Clone, Copy, Default)]
struct Motion {
    velocity: [f32; 3],
    gravity: f32,
    /// Extra distance for this tick, from slides.
    push: [f32; 3],
}
struct Place {
    generation: u32,
    obj: Option<Obj>,
}
struct Frame {
    code: Rc<Code>,
    prog: Option<Rc<Prog>>,
    ip: usize,
    stack: Vec<Val>,
    slots: Vec<Val>,
}
struct Task {
    id: u64,
    key: Option<Name>,
    owner: Handle,
    fun: Rc<Fun>,
    wake: u64,
    stepped: Option<u64>,
    frame: Option<Frame>,
    dead: bool,
    /// Objects it cannot go on without, besides its owner.
    needs: Vec<Handle>,
    /// The task it replaced, until its own first turn.
    stands_in_for: Option<u64>,
}
enum Out {
    Done(Val),
    Suspend,
    /// The task that is running was ended by its own code, so not one more line of it may run.
    Ended,
}
#[derive(Clone, Copy)]
pub struct Move {
    pub object: Handle,
    pub host_id: u64,
    pub d: [f32; 3],
}
pub struct Message {
    pub fault: bool,
    pub tick: u64,
    pub text: String,
}
#[derive(Default, Debug)]
pub struct Refusal {
    pub code: bool,
    pub at: At,
    pub message: String,
    pub field: String,
    pub task: String,
    pub owner: String,
}

pub struct World {
    pub hz: u32,
    dt: f32,
    max_tasks: usize,
    pub tick_no: u64,
    places: Vec<Place>,
    tasks: Vec<Task>,
    next_task: u64,
    in_tasks: bool,
    /// The task whose code is running now.
    running: Option<u64>,
    /// Tasks that were replaced by one that has not had a turn yet. What the old one held goes on until then,
    /// so that an effect that is renewed has no gap.
    replaced: BTreeSet<u64>,
    pub messages: VecDeque<Message>,
    /// Why tasks ended before they were done, unless their own code ended them.
    pub endings: VecDeque<Message>,
    /// Faults that keep happening, and the last tick each one did.
    faults: Vec<(String, u64)>,
    pub moves: Vec<Move>,
    pub prog: Rc<Prog>,
    defaults: BTreeMap<(Name, Name), Val>,
}

const MAX_CALLS: u32 = 64;
const BUDGET: i64 = 20000;
const LAST_MESSAGES: usize = 200;

pub fn constant(code: Rc<Code>) -> Res<Val> {
    let mut f = Frame { code, prog: None, ip: 0, stack: vec![], slots: vec![] };
    match exec(&mut f, None, &mut None, &mut 1000, 0)? {
        Out::Done(v) => Ok(v),
        Out::Suspend | Out::Ended => unreachable!(),
    }
}
fn frame(fun: &Rc<Fun>, prog: Rc<Prog>, args: Vec<Val>) -> Frame {
    Frame { code: fun.code.clone(), prog: Some(prog), ip: 0, stack: vec![], slots: args }
}

/// `task` carries (last tick that took a tween step, tick to wake at) for the running task.
fn exec(
    fr: &mut Frame,
    mut world: Option<&mut World>,
    task: &mut Option<(Option<u64>, u64)>,
    budget: &mut i64,
    depth: u32,
) -> Res<Out> {
    let code = fr.code.clone();
    macro_rules! fault {
        ($m:expr) => {
            return Err(Error { message: $m.to_string(), at: At { line: code.lines[fr.ip.saturating_sub(1)], col: 0 } })
        };
    }
    macro_rules! pop {
        () => {
            fr.stack.pop().expect("stack")
        };
    }
    macro_rules! num {
        () => {
            match pop!() {
                Val::Num(v) => v,
                v => panic!("expected a number, got {v:?}"),
            }
        };
    }
    macro_rules! vec3 {
        () => {
            match pop!() {
                Val::Vec(v) => v,
                v => panic!("expected a vector, got {v:?}"),
            }
        };
    }
    macro_rules! truth {
        () => {
            match pop!() {
                Val::Bool(v) => v,
                v => panic!("expected a bool, got {v:?}"),
            }
        };
    }
    macro_rules! push {
        ($v:expr) => {{
            let v = $v;
            fr.stack.push(v)
        }};
    }
    macro_rules! world {
        () => {
            world.as_deref_mut().expect("world")
        };
    }
    if depth > MAX_CALLS {
        fault!("Too many nested calls")
    }
    loop {
        *budget -= 1;
        if *budget < 0 {
            fault!("This ran too long and was stopped")
        }
        let (op, a) = code.ops[fr.ip];
        fr.ip += 1;
        let i = a as usize;
        match op {
            Op::Const => push!(code.consts[i].clone()),
            Op::Load => push!(fr.slots[i].clone()),
            Op::Store => {
                let v = pop!();
                if fr.slots.len() <= i {
                    fr.slots.resize(i + 1, Val::None)
                }
                fr.slots[i] = v
            }
            Op::Pop => {
                pop!();
            }
            Op::Dup => push!(fr.stack.last().expect("stack").clone()),
            Op::GetF => {
                let v = pop!();
                push!(get_field(world.as_deref(), v, &code.names[i]))
            }
            Op::SetF => {
                let v = pop!();
                let Val::Obj(h) = pop!() else { panic!("object") };
                world!().set_field(h, &code.names[i], v)
            }
            Op::GetT => {
                let Val::Tuning(h, f) = pop!() else { panic!("tuning") };
                push!(world!().tuned(h, &f, &code.names[i]).expect("tuning"))
            }
            Op::Comp => push!(Val::Num(vec3!()[i])),
            Op::SetComp => {
                let y = num!();
                let mut v = vec3!();
                v[i] = y;
                push!(Val::Vec(v))
            }
            Op::Add => {
                let y = num!();
                push!(Val::Num(num!() + y))
            }
            Op::Sub => {
                let y = num!();
                push!(Val::Num(num!() - y))
            }
            Op::Mul => {
                let y = num!();
                push!(Val::Num(num!() * y))
            }
            Op::Div => {
                let y = num!();
                push!(Val::Num(num!() / y))
            }
            Op::VAdd => {
                let y = vec3!();
                let x = vec3!();
                push!(Val::Vec(std::array::from_fn(|i| x[i] + y[i])))
            }
            Op::VSub => {
                let y = vec3!();
                let x = vec3!();
                push!(Val::Vec(std::array::from_fn(|i| x[i] - y[i])))
            }
            Op::MulV => {
                let y = vec3!();
                let x = num!();
                push!(Val::Vec(y.map(|v| v * x)))
            }
            Op::VMul => {
                let y = num!();
                push!(Val::Vec(vec3!().map(|v| v * y)))
            }
            Op::VDiv => {
                let y = num!();
                push!(Val::Vec(vec3!().map(|v| v / y)))
            }
            Op::Neg => push!(Val::Num(-num!())),
            Op::VNeg => push!(Val::Vec(vec3!().map(|v| -v))),
            Op::Not => push!(Val::Bool(!truth!())),
            Op::Lt => {
                let y = num!();
                push!(Val::Bool(num!() < y))
            }
            Op::Le => {
                let y = num!();
                push!(Val::Bool(num!() <= y))
            }
            Op::Gt => {
                let y = num!();
                push!(Val::Bool(num!() > y))
            }
            Op::Ge => {
                let y = num!();
                push!(Val::Bool(num!() >= y))
            }
            Op::Eq | Op::Ne => {
                let y = pop!();
                let same = match (pop!(), y) {
                    (Val::Num(a), Val::Num(b)) => a == b,
                    (Val::Bool(a), Val::Bool(b)) => a == b,
                    (Val::Text(a), Val::Text(b)) => a == b,
                    (Val::Vec(a), Val::Vec(b)) => a == b,
                    _ => panic!("compare"),
                };
                push!(Val::Bool(same == (op == Op::Eq)))
            }
            Op::Jmp => fr.ip = i,
            Op::JFalse => {
                if !truth!() {
                    fr.ip = i
                }
            }
            Op::JTrue => {
                if truth!() {
                    fr.ip = i
                }
            }
            Op::JNone => {
                if matches!(fr.stack.last(), Some(Val::None)) {
                    pop!();
                    fr.ip = i
                }
            }
            Op::Call => {
                let (n, c) = &code.calls[i];
                let args = fr.stack.split_off(fr.stack.len() - c);
                let prog = fr.prog.clone().expect("program");
                let f = prog.fns[n].clone();
                match exec(&mut frame(&f, prog, args), world.as_deref_mut(), &mut None, budget, depth + 1)? {
                    Out::Done(v) => push!(v),
                    Out::Ended => return Ok(Out::Ended),
                    Out::Suspend => panic!("suspend"),
                }
            }
            Op::Action => {
                let (n, c) = &code.calls[i];
                let args = fr.stack.split_off(fr.stack.len() - c);
                let prog = fr.prog.clone().expect("program");
                push!(Val::Action(Rc::new((prog.fns[n].clone(), prog.clone(), args))))
            }
            Op::Host => {
                let (f, c) = code.hosts[i];
                let args = fr.stack.split_off(fr.stack.len() - c);
                match host(f, args, world.as_deref_mut()) {
                    Ok(v) => push!(v),
                    Err(m) => fault!(m),
                }
                if matches!(f, HostFn::Stop | HostFn::Replace | HostFn::Needs) && world!().running_has_ended() {
                    return Ok(Out::Ended);
                }
            }
            Op::Ret => return Ok(Out::Done(pop!())),
            Op::Tween => {
                let d = num!();
                if !(d < 1e6) {
                    fault!("This duration is too long")
                }
                push!(Val::Tween(Rc::new(TweenState { k: Cell::new(0), n: world!().ticks(d), d })))
            }
            Op::Next => {
                // at most one tween step per task per tick, and an exact 1 on the last
                let Some(Val::Tween(t)) = fr.stack.last().cloned() else { panic!("tween") };
                let w = world!();
                let at = task.as_mut().expect("task");
                if t.k.get() == t.n {
                    pop!();
                    fr.ip = i;
                    continue;
                }
                if at.0 == Some(w.tick_no) {
                    at.1 = w.tick_no + 1;
                    fr.ip -= 1;
                    return Ok(Out::Suspend);
                }
                pop!();
                t.k.set(t.k.get() + 1);
                at.0 = Some(w.tick_no);
                push!(Val::Num(if t.k.get() == t.n { 1.0 } else { (t.k.get() as f64 * w.dt as f64) as f32 / t.d }))
            }
            Op::Sleep => {
                let d = num!();
                if !(d < 1e6) {
                    fault!("This duration is too long")
                }
                let w = world!();
                task.as_mut().expect("task").1 = w.tick_no + w.ticks(d);
                return Ok(Out::Suspend);
            }
        }
    }
}
fn get_field(w: Option<&World>, v: Val, n: &Name) -> Val {
    match v {
        Val::Input(i) => match &**n {
            "move" => Val::Stick(i.x, i.y),
            "direction" => Val::Vec([i.x, 0.0, i.y]),
            "jump" => Val::Button(i.jump),
            _ => Val::Button(i.dash),
        },
        Val::Stick(x, y) => Val::Num(if &**n == "x" { x } else { y }),
        Val::Button(b) => Val::Bool(b),
        Val::Obj(h) => {
            let o = w.expect("world").object(h).expect("object");
            if &*o.ty == "CharacterBody" {
                let m = o.motion.unwrap_or_default();
                return match &**n {
                    "velocity" => Val::Vec(m.velocity),
                    "gravity" => Val::Num(m.gravity),
                    _ => Val::Bool(o.on_ground),
                };
            }
            match o.field(n).expect("field") {
                Slot::Val(v) => v.clone(),
                Slot::Tuning(..) => Val::Tuning(h, n.clone()),
            }
        }
        v => panic!("no fields on {v:?}"),
    }
}
const TOO_LONG: &str = "This duration is too long";
fn keep(all: &mut VecDeque<Message>, new: Message) {
    if all.len() >= LAST_MESSAGES {
        all.pop_front();
    }
    all.push_back(new)
}
/// How long is left of a duration, or why it cannot be used.
fn until(w: &World, d: f32) -> Result<u64, &'static str> {
    if d < 1e6 { Ok(w.tick_no + w.ticks(d)) } else { Err(TOO_LONG) }
}
fn host(f: HostFn, args: Vec<Val>, w: Option<&mut World>) -> Result<Val, &'static str> {
    use Val::*;
    Ok(match (f, args.as_slice()) {
        (HostFn::EaseOut, [Num(t)]) => Num(t * (2.0 - t)),
        (HostFn::EaseIn, [Num(t)]) => Num(t * t),
        (HostFn::Vec3, [Num(x), Num(y), Num(z)]) => Vec([*x, *y, *z]),
        (HostFn::Same, [v]) => v.clone(),
        (HostFn::Lerp, [Num(a), Num(b), Num(t)]) => Num(a + (b - a) * t),
        (HostFn::Lerp, [Vec(a), Vec(b), Num(t)]) => Vec(std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)),
        (HostFn::Min, [Num(a), Num(b)]) => Num(if a.is_nan() || b.is_nan() { f32::NAN } else { a.min(*b) }),
        (HostFn::Max, [Num(a), Num(b)]) => Num(if a.is_nan() || b.is_nan() { f32::NAN } else { a.max(*b) }),
        (HostFn::Warn, [Text(t)]) => {
            w.expect("world").note(false, t.to_string());
            None
        }
        (HostFn::IsZero, [Vec(v)]) => Bool(v.iter().all(|x| *x == 0.0)),
        (HostFn::Normalized, [Vec(v)]) => {
            let d = v.map(|x| x as f64);
            let n = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
            Vec(d.map(|x| if n != 0.0 && !n.is_nan() { (x / n) as f32 } else { 0.0 }))
        }
        (HostFn::Get, [Handle(h)]) => {
            if w.expect("world").object(*h).is_some() {
                Obj(*h)
            } else {
                None
            }
        }
        (HostFn::Get, [None]) => None,
        (HostFn::Spawn, [Handle(h), Action(a)]) => Outcome(w.expect("world").start(*h, Option::None, a)),
        (HostFn::Replace, [Handle(h), Text(k), Action(a)]) => Outcome(w.expect("world").start(*h, Some(k.clone()), a)),
        (HostFn::Spawn | HostFn::Replace, [None, ..]) => Outcome(false),
        (HostFn::Stop, [Handle(h), Text(k)]) => {
            w.expect("world").stop(*h, k);
            None
        }
        (HostFn::Stop, [None, ..]) => None,
        (HostFn::IsErr, [Outcome(ok)]) => Bool(!ok),
        (HostFn::Move, [Obj(b), Vec(d)]) => {
            let w = w.expect("world");
            let id = w.object(*b).expect("body").host_id;
            let object = w.object(*b).and_then(|o| o.owner).unwrap_or(*b);
            w.moves.push(Move { object, host_id: id, d: *d });
            None
        }
        (HostFn::Run, [Obj(b), Vec(v)]) => {
            let m = w.expect("world").motion(*b);
            (m.velocity[0], m.velocity[2]) = (v[0], v[2]);
            None
        }
        (HostFn::Slide, [Obj(b), Vec(distance), Num(before), Num(t)]) => {
            let w = w.expect("world");
            // a task can outlive the body it moves
            if w.object(*b).is_some() {
                let ease = |t: f32| t * (2.0 - t);
                let push = &mut w.motion(*b).push;
                for i in 0..3 {
                    push[i] += distance[i] * ease(*t) - distance[i] * ease(*before)
                }
            }
            None
        }
        (HostFn::Restart, [Obj(o), Text(f)]) => {
            let w = w.expect("world");
            w.set_field(*o, f, Stopwatch(Some(w.tick_no)));
            None
        }
        (HostFn::Clear, [Obj(o), Text(f)]) => {
            w.expect("world").set_field(*o, f, Stopwatch(Option::None));
            None
        }
        (HostFn::Within, [o @ Obj(_), Text(f), Num(d)]) => {
            let w = w.expect("world");
            let Stopwatch(at) = get_field(Some(w), o.clone(), f) else { panic!("stopwatch") };
            // whole ticks with half a tick of slack, so rounding cannot cost the player the last one
            Bool(at.is_some_and(|at| (w.tick_no - at) as f64 <= *d as f64 * w.hz as f64 + 0.5))
        }
        (HostFn::Begin, [Obj(o), Text(f), Num(d)]) => {
            let w = w.expect("world");
            let end = until(w, *d)?;
            w.set_field(*o, f, Countdown(end));
            None
        }
        (HostFn::Finished, [o @ Obj(_), Text(f)]) => {
            let w = w.expect("world");
            let Countdown(end) = get_field(Some(w), o.clone(), f) else { panic!("countdown") };
            Bool(w.tick_no >= end)
        }
        (HostFn::AddBoost, [o @ Obj(h), Text(f), Text(name), Num(amount), time @ ..]) => {
            let w = w.expect("world");
            let end = if let [Num(d)] = time { End::Tick(until(w, *d)?) } else { End::Task(w.running.expect("task")) };
            let Boost(all) = get_field(Some(w), o.clone(), f) else { panic!("boost") };
            let all = w.with_effect(all, Effect { name: name.clone(), amount: *amount, end });
            w.set_field(*h, f, Boost(all));
            None
        }
        (HostFn::Amount, [o @ Obj(_), Text(f)]) => {
            let w = w.expect("world");
            let Boost(all) = get_field(Some(w), o.clone(), f) else { panic!("boost") };
            Num(w.amount(&all))
        }
        (HostFn::Hold, [o @ Obj(h), Text(f)]) => {
            let w = w.expect("world");
            let id = w.running.expect("task");
            let Flag(mut all) = get_field(Some(w), o.clone(), f) else { panic!("flag") };
            let list = Rc::make_mut(&mut all);
            list.retain(|t| *t != id && w.holds(*t));
            list.push(id);
            w.set_field(*h, f, Flag(all));
            None
        }
        (HostFn::IsOn, [o @ Obj(_), Text(f)]) => {
            let w = w.expect("world");
            let Flag(all) = get_field(Some(w), o.clone(), f) else { panic!("flag") };
            Bool(all.iter().any(|t| w.holds(*t)))
        }
        (HostFn::Needs, [who]) => {
            let w = w.expect("world");
            let i = w.running.and_then(|id| w.task_index(id)).expect("task");
            match who {
                Handle(h) if w.object(*h).is_some() => {
                    if !w.tasks[i].needs.contains(h) {
                        w.tasks[i].needs.push(*h)
                    }
                }
                _ => {
                    let t = w.tasks.remove(i);
                    w.forget(&t, Some("what it needs is gone"))
                }
            }
            None
        }
        (f, a) => panic!("bad call {f:?} {a:?}"),
    })
}
impl Obj {
    fn field(&self, n: &str) -> Option<&Slot> {
        self.fields.iter().find(|f| &*f.0 == n).map(|f| &f.1)
    }
}

fn initial(f: &FieldInfo, body: Option<Handle>) -> Slot {
    Slot::Val(match &f.ty {
        Ty::Handle(o) => match body {
            Some(b) if &**o == "CharacterBody" => Val::Handle(b),
            _ => Val::None,
        },
        Ty::Ref(n) => return Slot::Tuning(n.clone(), Overrides::new()),
        Ty::Lib(Lib::Stopwatch) => Val::Stopwatch(None),
        Ty::Lib(Lib::Countdown) => Val::Countdown(0),
        Ty::Lib(Lib::Boost) => Val::Boost(Rc::default()),
        Ty::Lib(Lib::Flag) => Val::Flag(Rc::default()),
        t => f.value.clone().unwrap_or(match t {
            Ty::Bool => Val::Bool(false),
            Ty::Q(_, true) => Val::Vec([0.0; 3]),
            Ty::Text => Val::Text("".into()),
            Ty::Rec("Input") => Val::Input(Input::default()),
            Ty::Rec("Stick") => Val::Stick(0.0, 0.0),
            Ty::Rec(_) => Val::Button(false),
            _ => Val::Num(0.0),
        }),
    })
}

impl World {
    pub fn new(src: &str, hz: u32, max_tasks: usize) -> Res<World> {
        let prog = Rc::new(compile(src)?);
        let mut w = World {
            hz,
            dt: (1.0 / hz as f64) as f32,
            max_tasks,
            tick_no: 0,
            places: vec![],
            tasks: vec![],
            next_task: 1,
            in_tasks: false,
            running: None,
            replaced: BTreeSet::new(),
            messages: VecDeque::new(),
            endings: VecDeque::new(),
            faults: vec![],
            moves: vec![],
            prog: prog.clone(),
            defaults: BTreeMap::new(),
        };
        w.install(prog);
        Ok(w)
    }
    fn install(&mut self, p: Rc<Prog>) {
        self.defaults = p
            .structs
            .iter()
            .filter(|s| s.tuning)
            .flat_map(|s| {
                s.fields.iter().map(|f| ((s.name.clone(), f.name.clone()), f.value.clone().expect("default")))
            })
            .collect();
        self.prog = p;
    }
    fn note(&mut self, fault: bool, text: String) {
        if fault && self.keeps_happening(&text) {
            return;
        }
        keep(&mut self.messages, Message { fault, tick: self.tick_no, text })
    }
    /// A fault in every tick is one message. It is told again if it comes back after a second without it.
    fn keeps_happening(&mut self, text: &str) -> bool {
        let (now, second) = (self.tick_no, self.hz as u64);
        self.faults.retain(|f| now - f.1 <= second);
        if let Some(f) = self.faults.iter_mut().find(|f| f.0 == text) {
            f.1 = now;
            return true;
        }
        self.faults.push((text.into(), now));
        false
    }
    /// How many ticks a duration lasts, as a whole number, so rounding can never add an extra step.
    fn ticks(&self, d: f32) -> u64 {
        (d as f64 * self.hz as f64 - 1e-3).ceil().max(1.0) as u64
    }
    fn object(&self, h: Handle) -> Option<&Obj> {
        self.places.get(h.slot as usize).filter(|p| p.generation == h.generation)?.obj.as_ref()
    }
    fn object_mut(&mut self, h: Handle) -> Option<&mut Obj> {
        self.places.get_mut(h.slot as usize).filter(|p| p.generation == h.generation)?.obj.as_mut()
    }
    fn motion(&mut self, body: Handle) -> &mut Motion {
        self.object_mut(body).expect("body").motion.get_or_insert_default()
    }
    fn set_field(&mut self, h: Handle, n: &str, v: Val) {
        let o = self.object_mut(h).expect("object");
        if &*o.ty == "CharacterBody" {
            let m = o.motion.get_or_insert_default();
            match v {
                Val::Vec(v) => m.velocity = v,
                Val::Num(v) => m.gravity = v,
                v => panic!("{n} cannot be {v:?}"),
            }
            return;
        }
        o.fields.iter_mut().find(|f| &*f.0 == n).expect("field").1 = Slot::Val(v)
    }
    fn tuned(&self, h: Handle, f: &str, n: &Name) -> Option<Val> {
        let Slot::Tuning(ty, over) = self.object(h)?.field(f)? else { return None };
        over.get(n).or_else(|| self.defaults.get(&(ty.clone(), n.clone()))).cloned()
    }
    fn body_of(&self, o: &Obj) -> Option<Handle> {
        o.fields.iter().find_map(|f| {
            if let Slot::Val(Val::Handle(h)) = &f.1 {
                self.object(*h).filter(|o| &*o.ty == "CharacterBody").map(|_| *h)
            } else {
                None
            }
        })
    }
    fn add(&mut self, obj: Obj) -> Handle {
        let slot = self.places.iter().position(|p| p.obj.is_none()).unwrap_or_else(|| {
            self.places.push(Place { generation: 0, obj: None });
            self.places.len() - 1
        });
        let p = &mut self.places[slot];
        p.generation += 1;
        p.obj = Some(obj);
        Handle { slot: slot as u32, generation: p.generation }
    }
    pub fn spawn(&mut self, ty: &str, name: &str, host_id: u64) -> Option<Handle> {
        let prog = self.prog.clone();
        let s = prog.strukt(ty).filter(|s| !s.tuning)?;
        let new = |ty: Name, fields| Obj {
            ty,
            name: name.into(),
            host_id,
            on_ground: true,
            motion: None,
            fields,
            owner: None,
            started: vec![],
        };
        let body = self.add(new("CharacterBody".into(), vec![]));
        let fields = s.fields.iter().map(|f| (f.name.clone(), initial(f, Some(body)))).collect();
        let object = self.add(new(s.name.clone(), fields));
        self.object_mut(body)?.owner = Some(object);
        Some(object)
    }
    pub fn despawn(&mut self, h: Handle) -> bool {
        let Some(o) = self.object(h) else { return false };
        let (body, why) = (self.body_of(o), format!("{} is gone", o.name));
        let gone = |x: &Handle| *x == h || Some(*x) == body;
        for t in self.tasks.extract_if(.., |t| gone(&t.owner) || t.needs.iter().any(gone)).collect::<Vec<_>>() {
            self.forget(&t, Some(&why))
        }
        self.places[h.slot as usize].obj = None;
        if let Some(b) = body {
            self.places[b.slot as usize].obj = None
        }
        true
    }
    fn start(&mut self, owner: Handle, key: Option<Name>, a: &Rc<(Rc<Fun>, Rc<Prog>, Vec<Val>)>) -> bool {
        let Some(o) = self.object(owner) else { return false };
        let same_key = |i: &usize| key.is_some() && self.tasks[*i].key == key;
        let old = o.started.iter().filter_map(|id| self.task_index(*id)).find(same_key);
        if self.tasks.len() - old.is_some() as usize >= self.max_tasks {
            return false;
        }
        let mut stands_in_for = None;
        if let Some(i) = old {
            let t = if self.tasks[i].fun.name == a.0.name {
                self.end(i, "it was started again")
            } else {
                self.end(i, &format!("{} took its place", a.0.name))
            };
            if !t.dead {
                let before = t.stands_in_for.unwrap_or(t.id);
                self.replaced.insert(before);
                stands_in_for = Some(before)
            }
        }
        let id = self.next_task;
        self.object_mut(owner).expect("object").started.push(id);
        let wake = self.tick_no + self.in_tasks as u64;
        self.tasks.push(Task {
            id,
            key,
            owner,
            fun: a.0.clone(),
            wake,
            stepped: None,
            frame: Some(frame(&a.0, a.1.clone(), a.2.clone())),
            dead: false,
            needs: vec![],
            stands_in_for,
        });
        self.next_task += 1;
        true
    }
    fn stop(&mut self, owner: Handle, key: &Name) {
        let running = |t: &Task| t.owner == owner && t.key.as_ref() == Some(key);
        let Some(o) = self.object(owner) else { return };
        let found = o.started.iter().filter_map(|id| self.task_index(*id)).find(|i| running(&self.tasks[*i]));
        if let Some(i) = found {
            self.end(i, "it was told to");
        }
    }
    /// Ends a task because some code asked for it. If that was its own code, the line that asked says enough.
    fn end(&mut self, i: usize, why: &str) -> Task {
        let t = self.tasks.remove(i);
        let by_itself = t.dead || self.running == Some(t.id);
        self.forget(&t, (!by_itself).then_some(why));
        t
    }
    /// Whether what this task holds is still held.
    fn holds(&self, id: u64) -> bool {
        match self.task_index(id) {
            Some(i) => !self.tasks[i].dead,
            None => self.replaced.contains(&id),
        }
    }
    fn running_has_ended(&self) -> bool {
        self.running.is_some_and(|id| self.task_index(id).is_none())
    }
    fn is_active(&self, e: &Effect) -> bool {
        match e.end {
            End::Tick(end) => self.tick_no < end,
            End::Task(id) => self.holds(id),
        }
    }
    fn with_effect(&self, mut all: Rc<Vec<Effect>>, new: Effect) -> Rc<Vec<Effect>> {
        let list = Rc::make_mut(&mut all);
        list.retain(|e| self.is_active(e) && !e.is_replaced_by(&new));
        list.push(new);
        all
    }
    /// Effects multiply. Of those with the same name only the strongest counts, for as long as it lasts.
    fn amount(&self, all: &[Effect]) -> f32 {
        let on: Vec<_> = all.iter().filter(|e| self.is_active(e)).collect();
        let first_of_its_name = |(i, e): &(usize, &&Effect)| on[..*i].iter().all(|o| o.name != e.name);
        on.iter()
            .enumerate()
            .filter(first_of_its_name)
            .map(|(_, e)| {
                let same = on.iter().filter(|o| o.name == e.name);
                same.max_by(|a, b| a.strength().total_cmp(&b.strength())).expect("itself").amount
            })
            .product()
    }
    /// Tasks stay in the order they were created, so their ids are sorted.
    fn task_index(&self, id: u64) -> Option<usize> {
        self.tasks.binary_search_by_key(&id, |t| t.id).ok()
    }
    /// Tidies up after a task that is no longer in the list. `why` is there if something ended it early.
    fn forget(&mut self, t: &Task, why: Option<&str>) {
        if let Some(before) = t.stands_in_for {
            self.replaced.remove(&before);
        }
        if let Some(why) = why {
            self.explain(t.owner, &t.fun.name, false, why)
        }
        if let Some(o) = self.object_mut(t.owner) {
            o.started.retain(|id| *id != t.id)
        }
    }
    fn explain(&mut self, owner: Handle, task: &str, fault: bool, why: &str) {
        let owner = self.object(owner).map_or("an object", |o| &o.name);
        let text = format!("{task} on {owner} stopped: {why}");
        keep(&mut self.endings, Message { fault, tick: self.tick_no, text })
    }
    fn fault(&mut self, name: &str, e: Error) {
        self.note(true, format!("{name} stopped at line {}: {}", e.at.line, e.message))
    }
    fn each(&mut self, update: bool, inputs: &BTreeMap<u32, Input>) {
        let prog = self.prog.clone();
        for h in prog.handlers.iter().filter(|h| h.update == update) {
            for slot in 0..self.places.len() {
                let p = &self.places[slot];
                if p.obj.as_ref().is_none_or(|o| o.ty != h.ty) {
                    continue;
                }
                let mut args = vec![Val::Handle(Handle { slot: slot as u32, generation: p.generation })];
                if update {
                    args.push(Val::Input(inputs.get(&(slot as u32)).copied().unwrap_or_default()))
                }
                args.push(Val::Num(self.dt));
                if let Err(e) =
                    exec(&mut frame(&prog.fns[&h.fun], prog.clone(), args), Some(self), &mut None, &mut { BUDGET }, 0)
                {
                    self.fault(&h.fun, e)
                }
            }
        }
    }
    /// Works out this tick's movement for every body that uses the library.
    fn move_bodies(&mut self) {
        let dt = self.dt;
        for i in 0..self.places.len() {
            let Some(o) = &mut self.places[i].obj else { continue };
            let Some(m) = &mut o.motion else { continue };
            if o.on_ground && m.velocity[1] < 0.0 {
                m.velocity[1] = 0.0
            }
            // Move at the average of this tick's start and end speeds, so the tick rate cannot change a jump
            let fall = m.gravity * dt;
            m.velocity[1] -= fall;
            m.push[1] += fall * dt * 0.5;
            let d = std::array::from_fn(|i| m.velocity[i] * dt + m.push[i]);
            m.push = [0.0; 3];
            let (host_id, owner) = (o.host_id, o.owner);
            if !d.iter().all(|x: &f32| x.is_finite()) {
                *m = Motion::default();
                let name = o.name.clone();
                self.note(true, format!("{name} cannot move, because its velocity or gravity is not a number"));
                continue;
            }
            let body = Handle { slot: i as u32, generation: self.places[i].generation };
            self.moves.push(Move { object: owner.unwrap_or(body), host_id, d });
        }
    }
    /// One fixed step: Update, then tasks in creation order, then Move, then the library's movement.
    pub fn tick(&mut self, inputs: impl Iterator<Item = (Handle, Input, bool)>) -> bool {
        let mut by_slot = BTreeMap::new();
        for (h, i, ground) in inputs {
            let Some(b) = self.object(h).and_then(|o| self.body_of(o)) else { return false };
            by_slot.insert(h.slot, (b, i, ground));
        }
        self.moves.clear();
        self.tick_no += 1;
        for (b, _, g) in by_slot.values() {
            self.object_mut(*b).expect("body").on_ground = *g
        }
        self.each(true, &by_slot.into_iter().map(|(s, x)| (s, x.1)).collect());
        self.in_tasks = true;
        for id in self.tasks.iter().map(|t| t.id).collect::<Vec<_>>() {
            let now = self.tick_no;
            let Some(t) = self.task_index(id).map(|i| &mut self.tasks[i]).filter(|t| !t.dead && t.wake <= now) else {
                continue;
            };
            if let Some(before) = t.stands_in_for.take() {
                self.replaced.remove(&before);
            }
            let mut f = t.frame.take().expect("frame");
            let mut state = Some((t.stepped, t.wake));
            let (name, owner) = (t.fun.name.clone(), t.owner);
            self.running = Some(id);
            let out = exec(&mut f, Some(self), &mut state, &mut { BUDGET }, 0);
            self.running = None;
            let again = matches!(out, Ok(Out::Suspend));
            if let Err(e) = out {
                self.explain(owner, &name, true, &format!("an error at line {}: {}", e.at.line, e.message));
                self.fault(&name, e)
            }
            if let Some(t) = self.task_index(id).map(|i| &mut self.tasks[i]) {
                (t.stepped, t.wake) = state.unwrap();
                t.dead = !again;
                t.frame = again.then_some(f)
            }
        }
        self.in_tasks = false;
        for t in self.tasks.extract_if(.., |t| t.dead).collect::<Vec<_>>() {
            self.forget(&t, None)
        }
        self.each(false, &BTreeMap::new());
        self.move_bodies();
        true
    }
    pub fn live_tasks(&self) -> usize {
        self.tasks.len()
    }

    /// Validate everything first, then swap code, state and tuning together, or change nothing.
    pub fn reload(&mut self, src: &str) -> Result<(), Refusal> {
        let next = match compile(src) {
            Ok(p) => Rc::new(p),
            Err(e) => return Err(Refusal { code: true, at: e.at, message: e.message, ..Default::default() }),
        };
        let old = self.prog.clone();
        let live = |n: &str| self.places.iter().any(|p| p.obj.as_ref().is_some_and(|o| &*o.ty == n));
        let refuse = |message: String, at: At, field: String, t: Option<&Task>| {
            Err(Refusal {
                code: false,
                at,
                message,
                field,
                task: t.map(|t| t.fun.name.to_string()).unwrap_or_default(),
                owner: t.and_then(|t| self.object(t.owner)).map(|o| o.name.to_string()).unwrap_or_default(),
            })
        };
        let describe = |t: &Task| {
            format!(
                "\"{}\", which is running on {}",
                t.fun.name,
                self.object(t.owner).map(|o| &*o.name).unwrap_or("an object")
            )
        };
        let mut moves: Vec<(&StructInfo, &StructInfo, BTreeMap<Name, Name>)> = vec![];
        for s in &old.structs {
            let Some(n) = next.strukt(&s.name) else {
                if live(&s.name) {
                    return refuse(
                        format!("{} is still used by objects in the level", s.name),
                        At::default(),
                        s.name.to_string(),
                        None,
                    );
                }
                let dot = format!("{}.", s.name);
                if let Some(t) = self.tasks.iter().find(|t| t.fun.deps.iter().any(|d| d.starts_with(&dot))) {
                    return refuse(
                        format!("{} is still used by {}", s.name, describe(t)),
                        At::default(),
                        s.name.to_string(),
                        Some(t),
                    );
                }
                continue;
            };
            if n.tuning != s.tuning && (live(&s.name) || s.tuning) {
                return refuse(
                    format!("{} cannot switch between tuning and state while the game runs", s.name),
                    At::default(),
                    s.name.to_string(),
                    None,
                );
            }
            let renamed: BTreeMap<Name, Name> = n
                .fields
                .iter()
                .filter_map(|x| {
                    let f = x.from.clone()?;
                    (s.field(&f).is_some() && s.field(&x.name).is_none()).then(|| (f, x.name.clone()))
                })
                .collect();
            for x in &s.fields {
                let to = if n.field(&x.name).is_some() { Some(&x.name) } else { renamed.get(&x.name) };
                if let Some(y) = to.and_then(|t| n.field(t))
                    && y.ty != x.ty
                {
                    return refuse(
                        format!(
                            "{}.{} changed from {} to {}, which needs a migration",
                            s.name,
                            y.name,
                            x.ty.show(),
                            y.ty.show()
                        ),
                        y.at,
                        format!("{}.{}", s.name, y.name),
                        None,
                    );
                }
                if to != Some(&x.name) {
                    let dep = format!("{}.{}", s.name, x.name);
                    if let Some(t) = self.tasks.iter().find(|t| t.fun.deps.contains(&*dep)) {
                        return refuse(
                            format!("{dep} is still used by {}. Save again when it finishes", describe(t)),
                            At::default(),
                            dep,
                            Some(t),
                        );
                    }
                }
            }
            moves.push((s, n, renamed));
        }
        let mut done = vec![];
        for (i, p) in self.places.iter().enumerate() {
            let Some(o) = &p.obj else { continue };
            let Some((_, n, renamed)) = moves.iter().find(|m| m.0.name == o.ty) else { continue };
            let fields: Vec<(Name, Slot)> = n
                .fields
                .iter()
                .map(|x| {
                    let from = o.field(&x.name).or_else(|| {
                        let f = x.from.as_ref()?;
                        (renamed.get(f) == Some(&x.name)).then(|| o.field(f)).flatten()
                    });
                    let v = match from {
                        Some(Slot::Tuning(ty, over)) => {
                            let m = moves.iter().find(|m| m.0.name == *ty);
                            Slot::Tuning(
                                ty.clone(),
                                over.iter()
                                    .filter_map(|(k, v)| match m {
                                        None => Some((k.clone(), v.clone())),
                                        Some(m) => {
                                            if m.1.field(k).is_some() {
                                                Some((k.clone(), v.clone()))
                                            } else {
                                                m.2.get(k).map(|k| (k.clone(), v.clone()))
                                            }
                                        }
                                    })
                                    .collect(),
                            )
                        }
                        Some(v) => v.clone(),
                        None => initial(x, None),
                    };
                    (x.name.clone(), v)
                })
                .collect();
            done.push((i, fields));
        }
        for (i, f) in done {
            self.places[i].obj.as_mut().expect("object").fields = f
        }
        self.install(next);
        self.faults.clear(); // what goes wrong after an edit is news
        Ok(())
    }

    fn tuning_slot(&self, h: Handle) -> Option<(Name, &Overrides)> {
        self.object(h)?
            .fields
            .iter()
            .find_map(|f| if let Slot::Tuning(ty, o) = &f.1 { Some((ty.clone(), o)) } else { None })
    }
    /// Every single-valued tuning field: name, type and default.
    pub fn tuning(&self) -> impl Iterator<Item = (&FieldInfo, f32)> {
        self.prog
            .structs
            .iter()
            .filter(|s| s.tuning)
            .flat_map(|s| &s.fields)
            .filter_map(|f| if let Some(Val::Num(v)) = f.value { Some((f, v)) } else { None })
    }
    pub fn get_tuning(&self, h: Handle, n: &str) -> Option<(f32, bool)> {
        let (ty, over) = self.tuning_slot(h)?;
        if let Some(Val::Num(v)) = over.get(n) {
            return Some((*v, true));
        }
        if let Some(Val::Num(v)) = self.defaults.get(&(ty, n.into())) { Some((*v, false)) } else { None }
    }
    pub fn set_override(&mut self, h: Handle, n: &str, v: Option<f32>) -> bool {
        if self.get_tuning(h, n).is_none() {
            return false;
        }
        let Some(over) = self.object_mut(h).and_then(|o| {
            o.fields.iter_mut().find_map(|f| if let Slot::Tuning(_, o) = &mut f.1 { Some(o) } else { None })
        }) else {
            return false;
        };
        match v {
            Some(v) => {
                over.insert(n.into(), Val::Num(v));
            }
            None => {
                over.remove(n);
            }
        }
        true
    }
    pub fn exists(&self, h: Handle) -> bool {
        self.object(h).is_some()
    }
    pub fn hash(&self) -> u64 {
        let mut h = 0xcbf29ce484222325u64;
        let mut add = |b: &[u8]| {
            for x in b {
                h = (h ^ *x as u64).wrapping_mul(0x100000001b3)
            }
        };
        fn val(v: &Val, add: &mut dyn FnMut(&[u8])) {
            match v {
                Val::Num(x) => add(&x.to_bits().to_le_bytes()),
                Val::Vec(v) => {
                    for x in v {
                        add(&x.to_bits().to_le_bytes())
                    }
                }
                Val::Bool(b) => add(&[*b as u8]),
                Val::Handle(h) => {
                    add(&h.slot.to_le_bytes());
                    add(&h.generation.to_le_bytes())
                }
                Val::Stopwatch(at) => add(&at.map_or(0, |at| at + 1).to_le_bytes()),
                Val::Countdown(end) => add(&end.to_le_bytes()),
                Val::Boost(all) => {
                    for e in all.iter() {
                        add(e.name.as_bytes());
                        add(&e.amount.to_bits().to_le_bytes());
                        match e.end {
                            End::Tick(end) => add(&end.to_le_bytes()),
                            End::Task(id) => {
                                add(&[1]);
                                add(&id.to_le_bytes())
                            }
                        }
                    }
                }
                Val::Flag(all) => {
                    for id in all.iter() {
                        add(&id.to_le_bytes())
                    }
                }
                Val::Text(t) => add(t.as_bytes()),
                _ => add(&[0]),
            }
        }
        add(&self.tick_no.to_le_bytes());
        // what decides about later ticks without being in any object yet
        add(&self.hz.to_le_bytes());
        add(&(self.max_tasks as u64).to_le_bytes());
        for ((kind, name), v) in &self.defaults {
            add(kind.as_bytes());
            add(name.as_bytes());
            val(v, &mut add)
        }
        for p in &self.places {
            add(&p.generation.to_le_bytes());
            if let Some(o) = &p.obj {
                add(o.ty.as_bytes());
                add(&[o.on_ground as u8]);
                if let Some(m) = &o.motion {
                    for x in m.velocity.iter().chain([&m.gravity]) {
                        add(&x.to_bits().to_le_bytes())
                    }
                }
                for (n, s) in &o.fields {
                    add(n.as_bytes());
                    match s {
                        Slot::Val(v) => val(v, &mut add),
                        Slot::Tuning(_, o) => {
                            for (k, v) in o {
                                add(k.as_bytes());
                                val(v, &mut add)
                            }
                        }
                    }
                }
            }
        }
        for t in &self.tasks {
            add(&t.id.to_le_bytes());
            add(&t.wake.to_le_bytes());
            add(t.fun.name.as_bytes());
            // and what it is in the middle of
            for who in [&t.owner].into_iter().chain(&t.needs) {
                val(&Val::Handle(*who), &mut add)
            }
            add(&t.stepped.map_or(0, |at| at + 1).to_le_bytes());
            add(&t.stands_in_for.unwrap_or(0).to_le_bytes());
            if let Some(f) = &t.frame {
                add(&f.ip.to_le_bytes());
                add(format!("{:?}{:?}", f.code.ops, f.code.consts).as_bytes());
                for v in f.slots.iter().chain(&f.stack) {
                    add(format!("{v:?}").as_bytes())
                }
            }
        }
        h
    }
}
