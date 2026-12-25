//! Bytecode machine, object store, fixed-tick scheduler and transactional reload.
use crate::{
    compile::*,
    syntax::{At, Error, Res},
};
use std::{
    cell::Cell,
    collections::{BTreeMap, VecDeque},
    rc::Rc,
};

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
    /// Name, amount and the tick it ends.
    Boost(Rc<Vec<(Name, f32, u64)>>),
    /// The tasks that hold it. It is on while one of them is still running, so nothing ever has to switch it off.
    Flag(Rc<Vec<u64>>),
}
type Deferred = Rc<(Rc<Fun>, Rc<Prog>, Vec<Val>)>;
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
    owner_name: Name,
    fun: Rc<Fun>,
    wake: u64,
    stepped: Option<u64>,
    frame: Option<Frame>,
    dead: bool,
    /// Objects it cannot go on without.
    needs: Vec<Handle>,
    on_stop: Vec<Deferred>,
}
enum Out {
    Done(Val),
    Suspend,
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
    tidying: bool,
    /// Why tasks stopped before their last line. The library acts without being asked, so it writes down what it did.
    pub endings: VecDeque<Message>,
    pub messages: VecDeque<Message>,
    pub moves: Vec<Move>,
    pub prog: Rc<Prog>,
    defaults: BTreeMap<(Name, Name), Val>,
}

const MAX_CALLS: u32 = 64;
const BUDGET: i64 = 20000;

pub fn constant(code: Rc<Code>) -> Res<Val> {
    let mut f = Frame { code, prog: None, ip: 0, stack: vec![], slots: vec![] };
    match exec(&mut f, None, &mut None, &mut 1000, 0)? {
        Out::Done(v) => Ok(v),
        Out::Suspend => unreachable!(),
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
                let Out::Done(v) =
                    exec(&mut frame(&f, prog, args), world.as_deref_mut(), &mut None, budget, depth + 1)?
                else {
                    panic!("suspend")
                };
                push!(v)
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
        (HostFn::AddBoost, [o @ Obj(h), Text(f), Text(name), Num(amount), Num(d)]) => {
            let w = w.expect("world");
            let end = until(w, *d)?;
            let Boost(mut all) = get_field(Some(w), o.clone(), f) else { panic!("boost") };
            let list = Rc::make_mut(&mut all);
            list.retain(|b| b.0 != *name && w.tick_no < b.2);
            list.push((name.clone(), *amount, end));
            w.set_field(*h, f, Boost(all));
            None
        }
        (HostFn::Hold, [o @ Obj(h), Text(f)]) => {
            let w = w.expect("world");
            let Some(id) = w.running else {
                return Err("Code that tidies up ends at once, so it cannot hold anything");
            };
            let Flag(mut all) = get_field(Some(w), o.clone(), f) else { panic!("flag") };
            let list = Rc::make_mut(&mut all);
            list.retain(|t| *t != id && w.is_running(*t));
            list.push(id);
            w.set_field(*h, f, Flag(all));
            None
        }
        (HostFn::IsOn, [o @ Obj(_), Text(f)]) => {
            let w = w.expect("world");
            let Flag(all) = get_field(Some(w), o.clone(), f) else { panic!("flag") };
            Bool(all.iter().any(|t| w.is_running(*t)))
        }
        (HostFn::Start, [Handle(h), Text(k), Action(a)]) => {
            w.expect("world").start_tied(*h, k, a);
            None
        }
        (HostFn::Start, [None, ..]) => None,
        (HostFn::OnStop, [Action(a)]) => {
            let w = w.expect("world");
            match w.running.and_then(|id| w.task_index(id)) {
                Some(i) => w.tasks[i].on_stop.push(a.clone()),
                Option::None => w.tidy(vec![a.clone()]), // it stopped itself, and is on its last lines
            }
            None
        }
        (HostFn::Amount, [o @ Obj(_), Text(f)]) => {
            let w = w.expect("world");
            let Boost(all) = get_field(Some(w), o.clone(), f) else { panic!("boost") };
            Num(all.iter().filter(|b| w.tick_no < b.2).map(|b| b.1).product())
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
            tidying: false,
            endings: VecDeque::new(),
            messages: VecDeque::new(),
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
        if self.messages.len() >= 200 {
            self.messages.pop_front();
        }
        self.messages.push_back(Message { fault, tick: self.tick_no, text })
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
        self.places[h.slot as usize].obj = None;
        if let Some(b) = body {
            self.places[b.slot as usize].obj = None
        }
        let gone = |x: &Handle| *x == h || Some(*x) == body;
        let over = self.tasks.extract_if(.., |t| gone(&t.owner) || t.needs.iter().any(gone)).collect::<Vec<_>>();
        for t in over {
            self.over(t, &why)
        }
        true
    }
    /// A task that will not run again: write down why, then run what it left to tidy up, the newest first.
    fn over(&mut self, t: Task, why: &str) {
        self.forget(&t);
        let text = format!("{} on {} stopped: {why}", t.fun.name, t.owner_name);
        self.explain(text);
        self.tidy(t.on_stop)
    }
    fn explain(&mut self, text: String) {
        if self.endings.len() >= 200 {
            self.endings.pop_front();
        }
        self.endings.push_back(Message { fault: false, tick: self.tick_no, text })
    }
    fn tidy(&mut self, left: Vec<Deferred>) {
        let before = (self.running.take(), std::mem::replace(&mut self.tidying, true));
        for a in left.iter().rev() {
            if let Err(e) = exec(&mut frame(&a.0, a.1.clone(), a.2.clone()), Some(self), &mut None, &mut { BUDGET }, 0)
            {
                self.fault(&a.0.name, e)
            }
        }
        (self.running, self.tidying) = before
    }
    fn is_running(&self, id: u64) -> bool {
        self.task_index(id).is_some_and(|i| !self.tasks[i].dead)
    }
    /// Like `replace`, but it also stops as soon as anything handed to it is gone, and there is nothing to check.
    pub fn start_tied(&mut self, owner: Handle, key: &Name, a: &Deferred) {
        let needs: Vec<_> = a.2.iter().filter_map(|v| if let Val::Handle(h) = v { Some(*h) } else { None }).collect();
        if self.object(owner).is_none() || needs.iter().any(|h| self.object(*h).is_none()) {
            return self.explain(format!("{} did not start: something it needs is gone", a.0.name));
        }
        if !self.start(owner, Some(key.clone()), a) {
            let why = if self.tidying { "code that tidies up cannot start anything" } else { "too much is running" };
            return self.note(false, format!("{} did not start: {why}", a.0.name));
        }
        self.tasks.last_mut().expect("task").needs = needs
    }
    pub fn start(&mut self, owner: Handle, key: Option<Name>, a: &Rc<(Rc<Fun>, Rc<Prog>, Vec<Val>)>) -> bool {
        if self.tidying {
            return false;
        }
        let Some(o) = self.object(owner) else { return false };
        let owner_name = o.name.clone();
        let same_key = |i: &usize| key.is_some() && self.tasks[*i].key == key;
        let old = o.started.iter().filter_map(|id| self.task_index(*id)).find(same_key);
        if self.tasks.len() - old.is_some() as usize >= self.max_tasks {
            return false;
        }
        if let Some(i) = old {
            let gone = self.tasks.remove(i);
            self.over(gone, "it was started again")
        }
        let id = self.next_task;
        self.object_mut(owner).expect("object").started.push(id);
        let wake = self.tick_no + self.in_tasks as u64;
        self.tasks.push(Task {
            id,
            key,
            owner,
            owner_name,
            fun: a.0.clone(),
            wake,
            stepped: None,
            frame: Some(frame(&a.0, a.1.clone(), a.2.clone())),
            dead: false,
            needs: vec![],
            on_stop: vec![],
        });
        self.next_task += 1;
        true
    }
    pub fn stop(&mut self, owner: Handle, key: &Name) {
        let running = |t: &Task| t.owner == owner && t.key.as_ref() == Some(key);
        let Some(o) = self.object(owner) else { return };
        let found = o.started.iter().filter_map(|id| self.task_index(*id)).find(|i| running(&self.tasks[*i]));
        if let Some(i) = found {
            let gone = self.tasks.remove(i);
            self.over(gone, "it was told to")
        }
    }
    /// Tasks stay in the order they were created, so their ids are sorted.
    fn task_index(&self, id: u64) -> Option<usize> {
        self.tasks.binary_search_by_key(&id, |t| t.id).ok()
    }
    fn forget(&mut self, t: &Task) {
        if let Some(o) = self.object_mut(t.owner) {
            o.started.retain(|id| *id != t.id)
        }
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
            let mut f = t.frame.take().expect("frame");
            let mut state = Some((t.stepped, t.wake));
            let name = t.fun.name.clone();
            self.running = Some(id);
            let out = exec(&mut f, Some(self), &mut state, &mut { BUDGET }, 0);
            self.running = None;
            let again = matches!(out, Ok(Out::Suspend));
            if let Err(e) = out {
                self.fault(&name, e)
            }
            if let Some(t) = self.task_index(id).map(|i| &mut self.tasks[i]) {
                (t.stepped, t.wake) = state.unwrap();
                t.dead = !again;
                t.frame = again.then_some(f);
                if !again {
                    let left = std::mem::take(&mut t.on_stop);
                    self.tidy(left)
                }
            }
        }
        self.in_tasks = false;
        for t in self.tasks.extract_if(.., |t| t.dead).collect::<Vec<_>>() {
            self.forget(&t)
        }
        self.each(false, &BTreeMap::new());
        self.move_bodies();
        true
    }
    /// Only for the tests of the cleanup experiment.
    #[cfg(test)]
    pub fn value(&self, h: Handle, n: &str) -> Option<Val> {
        self.object(h)?.field(n).and_then(|s| if let Slot::Val(v) = s { Some(v.clone()) } else { None })
    }
    #[cfg(test)]
    pub fn is_on(&self, h: Handle, n: &str) -> bool {
        matches!(self.value(h, n), Some(Val::Flag(all)) if all.iter().any(|t| self.is_running(*t)))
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
                Val::Flag(all) => {
                    for id in all.iter() {
                        add(&id.to_le_bytes())
                    }
                }
                Val::Boost(all) => {
                    for (name, amount, end) in all.iter() {
                        add(name.as_bytes());
                        add(&amount.to_bits().to_le_bytes());
                        add(&end.to_le_bytes())
                    }
                }
                _ => add(&[0]),
            }
        }
        add(&self.tick_no.to_le_bytes());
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
        }
        h
    }
}
