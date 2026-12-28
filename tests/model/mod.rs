//! Juke a second time, as simple as it can be: it walks through the checked program, and copies the whole world
//! before every step, so that undoing is nothing but going back to the copy. It shares the checker with the compiler,
//! and nothing else. The reference in history/runtime does not know loops, lists, making, destroying and touching, so for
//! those this is what the compiled code is held against.
//!
//! It counts turns as the specification says, and knows nothing about how a list is kept in memory. So the compiled code
//! has to stop at the same turn, whatever its lists have been through.
//!
//! It does not believe the compiler's facts either. Whatever a function does here is held against what the facts say about
//! it, and about everybody who has called it: see `did`. The same goes for what the compiler says about a single loop, and
//! about an update that everybody of a kind has at once.
pub mod pair;
pub mod ways;
use juke::facts;
use juke::ir::{self, Act, Expr, Item, Op, Place, Program, Quick, Role, St, Stmt, Store, Who};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::mem::{Discriminant, discriminant};
use std::rc::Rc;

/// What one step may do, and all steps of a tick together.
pub const TURNS: i64 = 1_000_000;
const ALL_TURNS: i64 = 4_000_000;
const DEPTH: u32 = 64;

pub type Id = u64;
#[derive(Clone, Debug)]
pub enum Cell {
    Num(f32),
    Bool(bool),
    Link(Id),
    Tick(i64),
    Effects(Vec<Effect>),
    Nums(Vec<f32>),
    Vecs(Vec<[f32; 3]>),
    Links(Vec<Id>),
    /// Each part, with its fields in the order of the program.
    Parts(Vec<Vec<Cell>>),
}
#[derive(Clone, Debug)]
pub struct Effect {
    name: Option<usize>,
    amount: f32,
    /// A tick, or a task.
    until: Result<i64, u64>,
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum V {
    Num(f32),
    Vec([f32; 3]),
    Bool(bool),
    Text(usize),
    Link(Id),
    Count(i64),
}
#[derive(Clone, Debug)]
pub struct Obj {
    pub id: Id,
    pub kind: usize,
    pub name: String,
    pub cells: Vec<Cell>,
    pub own: Vec<bool>,
    since: i64,
}
#[derive(Clone)]
struct Task {
    id: u64,
    owner: Id,
    /// The place of the task in its kind.
    which: usize,
    frame: Frame,
    wake: i64,
    stepped: i64,
    needs: Vec<Id>,
    stands_in_for: Option<u64>,
    done: bool,
    /// The functions that led to it: those that were running when it was started, and those that led to them.
    from: Rc<BTreeSet<usize>>,
}
#[derive(Clone, PartialEq, Debug)]
pub enum Event {
    Made(Id),
    Gone(Id),
    Cue(Id, String),
}
#[derive(Clone)]
struct State {
    objects: Vec<Obj>,
    /// Everyone who was there at some time in this tick, and of which kind. A loop over all of them passes by.
    seats: Vec<(Id, usize)>,
    tasks: Vec<Task>,
    touching: Vec<(Id, Id)>,
    events: Vec<Event>,
    endings: Vec<String>,
    /// What the step that is running wants to destroy.
    doomed: Vec<Id>,
    next: u64,
    made: BTreeMap<usize, u32>,
}
#[derive(Clone)]
struct Frame {
    fun: usize,
    me: Id,
    code: Rc<Vec<Do>>,
    at: usize,
    locals: Vec<V>,
    loops: Vec<(Vec<V>, usize)>,
    /// For every loop over everyone, by the local for the link: the kind and the row that it is at in this step.
    rows: BTreeMap<usize, (usize, usize)>,
    /// For every loop that asks many at once: what is known about those that come next.
    asked: BTreeMap<usize, Asked>,
}
/// Who passes, from this place of this kind on, and which of them has a turn now.
#[derive(Clone)]
struct Asked {
    kind: usize,
    first: usize,
    passes: Vec<Option<bool>>,
    now: usize,
}
/// One thing to do. Loops and branches have become jumps.
enum Do {
    One(Stmt2),
    /// A loop begins here, and here it is over, however it came to that.
    Into(Stmt2),
    OutOf(Stmt2),
    Unless(Expr, usize),
    Jump(usize),
    /// One more turn of the loop in this line.
    Turn(u32),
    /// So many turns at once, of a loop that does nothing.
    Spend(u32, Expr, Expr),
    /// The number of the loop, whether it changes its own list and needs a copy of it, and whether it calls somebody.
    Begin(usize, Place, bool, bool),
    Next(usize, usize, usize),
    /// The same for everyone of some kinds.
    BeginAll(usize),
    NextOf(u32, usize, usize, Vec<usize>, usize),
    /// The same for a list of parts, which can become shorter: the local that counts, and the loop's own count.
    Items(usize, usize, Place),
    More(usize, usize, Place, usize),
    /// A loop begins that asks many at once.
    Asks(usize),
    /// A turn of it begins. If nobody has asked this one yet, so many are asked from here on, and the quick question before.
    Ask(usize, usize, &'static Option<Quick>, &'static Stmt),
    /// The turn asks by itself, and has to come to the same answer. If it can change what was asked, the others are asked
    /// again.
    Passes(usize, bool, Expr, usize),
}
type Stmt2 = &'static Stmt;
enum Out {
    Done(Option<V>),
    Later,
    /// The task that was running has ended itself.
    Over,
}
/// Something that a function has just done, itself or through somebody that it has called.
#[derive(Clone, Copy)]
enum Did {
    Read(usize, usize),
    /// Gives this field of a new object its first value.
    Give(usize, usize),
    Change(usize, usize),
    /// Counts everyone of this kind, or goes through them.
    AskForAll(usize),
    Make(usize),
    /// Makes this list longer or shorter.
    Reshape(usize, usize),
    /// Has to do with another object, or with something that shows in which order things happen.
    HaveToDoWithOthers,
    /// Starts or stops a task, and that may be the one that is running.
    StartOrStop,
    /// Ends the step with an error, or does something that waits until the step is over.
    NeedItsOwnStep,
}
/// Everything of the intermediate form that has been played while the facts were looked at, by its name there.
#[derive(Default)]
pub struct Played {
    statements: HashSet<Discriminant<St>>,
    acts: HashSet<Discriminant<Act>>,
    expressions: HashSet<Discriminant<Expr>>,
    pub names: BTreeSet<String>,
}
pub struct Model {
    p: &'static Program,
    /// The functions that are running now, each of them called by the one before. Nobody, between two steps.
    on: Vec<usize>,
    /// The loops that are running now, in all of these functions.
    inside: Vec<Stmt2>,
    /// For each loop in the program, by where it is in memory: what the compiler says about it. Nothing about a loop that
    /// goes on in a later step.
    loops: BTreeMap<*const Stmt, ir::Facts>,
    /// The functions that led to the task that is running.
    from: Rc<BTreeSet<usize>>,
    /// How many calls of functions that call themselves are inside of each other.
    deep: u32,
    /// Whether the world next to it runs without facts (`Options::facts`). Then a loop makes a copy of its list whenever it
    /// calls somebody.
    pub careful: bool,
    pub played: RefCell<Played>,
    /// How often something was held against a fact.
    pub claims: std::cell::Cell<u64>,
    /// A question is worked out before its turn.
    asking: bool,
    /// How many have been asked before their turn, and came to the same answer in it.
    pub sifted: std::cell::Cell<u64>,
    code: Vec<Rc<Vec<Do>>>,
    s: State,
    pub tick: i64,
    hz: f64,
    dt: f32,
    in_tasks: bool,
    running: Option<u64>,
    /// What this step has left, what it got, and what the whole tick has left.
    turns: std::cell::Cell<i64>,
    given: i64,
    all_turns: i64,
    pub moves: Vec<(Id, [f32; 3])>,
    pub messages: Vec<String>,
}
type Res<T> = Result<T, (u32, &'static str)>;

/// Whether code in here can change one of these lists, whoever has it. That counts, because the loop makes a copy then. So
/// this finds it out without the compiler's facts.
fn changes(p: &Program, b: &[Stmt], list: &Place, known: &mut BTreeSet<usize>) -> bool {
    b.iter().any(|s| {
        let its = |p: &Place| p.at.iter().any(|a| list.at.contains(a));
        let here = match &s.kind {
            St::Do(Act::Add(p, _) | Act::Remove(p, _) | Act::Empty(p) | Act::Resize(p, _)) => its(p),
            St::SetItem(i, _) | St::SetItemVec(i, _) => its(&i.list),
            St::PutItem { list, .. } => its(list),
            St::Call(_, c) => c.funs.iter().any(|f| known.insert(f.1) && changes(p, &p.funs[f.1].body, list, known)),
            _ => false,
        };
        here || s.kind.inner().into_iter().any(|b| changes(p, b, list, known))
    })
}
/// Whether a loop makes a copy of its list is counted, also if nobody ever changes that list. So nobody would notice while
/// playing if the compiler took a wrong decision here. It has to come to the same one as this model.
fn takes_the_same_copies(p: &Program, function: usize, b: &[Stmt]) {
    for s in b {
        if let St::Each { list, body, .. } = &s.kind {
            let known = facts::of(p, function, body).changes;
            let (theirs, ours) =
                (list.at.iter().any(|l| known.contains(l)), changes(p, body, list, &mut BTreeSet::new()));
            let name = &p.funs[function].name;
            assert!(theirs == ours, "wrong facts: whether the loop in line {} of {name} can change its list", s.line)
        }
        s.kind.inner().into_iter().for_each(|b| takes_the_same_copies(p, function, b))
    }
}
/// Every call of a function that calls itself is counted, so this has to be exact as well. Here it is worked out in another
/// way: whom everybody gets to, over whomever they get to, until there is nobody new.
fn the_same_call_themselves(p: &Program) {
    fn calls(b: &[Stmt], out: &mut BTreeSet<usize>) {
        for s in b {
            if let St::Call(_, c) = &s.kind {
                out.extend(c.funs.iter().map(|f| f.1))
            }
            s.kind.inner().into_iter().for_each(|b| calls(b, out))
        }
    }
    let mut gets_to = vec![BTreeSet::new(); p.funs.len()];
    p.funs.iter().zip(&mut gets_to).for_each(|(f, to)| calls(&f.body, to));
    loop {
        let before = gets_to.clone();
        for to in &mut gets_to {
            let more: Vec<usize> = to.iter().flat_map(|f| &before[*f]).copied().collect();
            to.extend(more)
        }
        if gets_to == before {
            break;
        }
    }
    for (i, f) in p.funs.iter().enumerate() {
        assert!(f.facts.calls_itself == gets_to[i].contains(&i), "wrong facts: whether {} calls itself", f.name)
    }
}
fn flatten(
    p: &'static Program,
    b: &'static [Stmt],
    out: &mut Vec<Do>,
    loops: &mut usize,
    around: Option<usize>,
    leave: &mut Vec<(usize, usize)>,
) {
    flatten_sifted(p, b, out, loops, around, leave, None)
}
/// For a loop that asks many at once: its number, how many, whether it asks again, and the quick question.
type Sift = (usize, usize, bool, &'static Option<Quick>);
/// The turns of a loop. Somebody watches those that ask many at once.
#[allow(clippy::too_many_arguments)]
fn turns(
    p: &'static Program,
    s: &'static Stmt,
    body: &'static [Stmt],
    out: &mut Vec<Do>,
    loops: &mut usize,
    top: usize,
    leave: &mut Vec<(usize, usize)>,
    sift: Option<Sift>,
) {
    let (Some((id, many, again, quick)), Some((before, question, turn))) = (sift, s.kind.question()) else {
        return flatten(p, body, out, loops, Some(top), leave);
    };
    out.push(Do::Ask(id, many, quick, s));
    flatten(p, before, out, loops, Some(top), leave);
    let test = out.len();
    out.push(Do::Jump(0));
    flatten(p, turn, out, loops, Some(top), leave);
    out[test] = Do::Passes(id, again, question.clone(), out.len())
}
fn flatten_sifted(
    p: &'static Program,
    b: &'static [Stmt],
    out: &mut Vec<Do>,
    loops: &mut usize,
    around: Option<usize>,
    leave: &mut Vec<(usize, usize)>,
    sift: Option<Sift>,
) {
    for s in b {
        if !s.kind.inner().is_empty() || matches!(s.kind, St::Break | St::Continue) {
            // it becomes jumps, and this only says that it has been here
            out.push(Do::One(s))
        }
        if is_loop(&s.kind) {
            out.push(Do::Into(s))
        }
        match &s.kind {
            St::Sift { many, again, quick, each } => {
                *loops += 1;
                let id = *loops - 1;
                out.push(Do::Asks(id));
                let each = std::slice::from_ref(&**each);
                flatten_sifted(p, each, out, loops, around, leave, Some((id, *many, *again, quick)))
            }
            St::If(c, yes, no) => {
                let test = out.len();
                out.push(Do::Jump(0));
                flatten(p, yes, out, loops, around, leave);
                let skip = out.len();
                out.push(Do::Jump(0));
                out[test] = Do::Unless(c.clone(), out.len());
                flatten(p, no, out, loops, around, leave);
                out[skip] = Do::Jump(out.len())
            }
            St::While(before, c, body) => {
                let top = out.len();
                flatten(p, before, out, loops, None, leave);
                let test = out.len();
                out.push(Do::Jump(0));
                let mut mine = vec![];
                out.push(Do::Turn(s.line));
                flatten(p, body, out, loops, Some(top), &mut mine);
                out.push(Do::Jump(top));
                out[test] = Do::Unless(c.clone(), out.len());
                close(out, mine)
            }
            St::Count { from, to, body, .. } if body.is_empty() => {
                out.push(Do::Spend(s.line, from.clone(), to.clone()))
            }
            St::Count { from, to, state: [i, first, last, n], body } => {
                let line = s.line;
                let one = |k: St| -> Do { Do::One(Box::leak(Box::new(Stmt { line, kind: k }))) };
                out.push(one(St::Let(*first, from.clone())));
                out.push(one(St::Let(*last, to.clone())));
                out.push(one(St::Let(*n, Expr::Num(0.0))));
                // the number is worked out from how many there were, and not by adding one again and again
                let top = out.len();
                let count = Expr::Local(*n);
                let sum = Expr::Bin(Op::Add, Box::new(Expr::Local(*first)), Box::new(count.clone()));
                out.push(one(St::Let(*i, sum)));
                let test = out.len();
                out.push(Do::Jump(0));
                let enter = out.len();
                out.push(Do::Jump(0));
                let more = out.len();
                out.push(one(St::Let(*n, Expr::Bin(Op::Add, Box::new(count), Box::new(Expr::Num(1.0))))));
                out.push(Do::Jump(top));
                out[enter] = Do::Jump(out.len());
                let mut mine = vec![];
                out.push(Do::Turn(s.line));
                turns(p, s, body, out, loops, more, &mut mine, sift);
                out.push(Do::Jump(more));
                let fine = Expr::Bin(Op::Le, Box::new(Expr::Local(*i)), Box::new(Expr::Local(*last)));
                out[test] = Do::Unless(fine, out.len());
                close(out, mine)
            }
            St::Each { item, body, .. } | St::All { item, body, .. } => {
                let id = *loops;
                *loops += 1;
                out.push(match &s.kind {
                    St::Each { list, .. } => {
                        let calls = ir::any(body, &|s| matches!(s, St::Call(..)));
                        Do::Begin(id, list.clone(), changes(p, body, list, &mut BTreeSet::new()), calls)
                    }
                    _ => Do::BeginAll(id),
                });
                let top = out.len();
                out.push(Do::Jump(0));
                if let St::Each { .. } = &s.kind {
                    out.push(Do::Turn(s.line))
                }
                let mut mine = vec![];
                turns(p, s, body, out, loops, top, &mut mine, sift);
                out.push(Do::Jump(top));
                out[top] = match &s.kind {
                    St::All { kinds, .. } => Do::NextOf(s.line, id, *item, kinds.clone(), out.len()),
                    _ => Do::Next(id, *item, out.len()),
                };
                close(out, mine)
            }
            St::Items { item, list, body } => {
                let id = *loops;
                *loops += 1;
                out.push(Do::Items(id, *item, list.clone()));
                let top = out.len();
                out.push(Do::Jump(0));
                out.push(Do::Turn(s.line));
                let mut mine = vec![];
                turns(p, s, body, out, loops, top, &mut mine, sift);
                out.push(Do::Jump(top));
                out[top] = Do::More(id, *item, list.clone(), out.len());
                close(out, mine)
            }
            St::Break => {
                leave.push((out.len(), 0));
                out.push(Do::Jump(0))
            }
            St::Continue => out.push(Do::Jump(around.expect("a loop"))),
            _ => out.push(Do::One(s)),
        }
        // whoever leaves the loop early gets here as well
        if is_loop(&s.kind) {
            out.push(Do::OutOf(s))
        }
    }
}
fn is_loop(s: &St) -> bool {
    matches!(s, St::While(..) | St::Count { .. } | St::Each { .. } | St::All { .. } | St::Items { .. })
}
/// What the compiler says about every loop in here.
fn said_about(p: &Program, function: usize, b: &[Stmt], out: &mut BTreeMap<*const Stmt, ir::Facts>) {
    for s in b {
        if is_loop(&s.kind) {
            out.extend(facts::during(p, function, s).map(|f| (std::ptr::from_ref(s), f)))
        }
        s.kind.inner().into_iter().for_each(|b| said_about(p, function, b, out))
    }
}
fn close(out: &mut [Do], breaks: Vec<(usize, usize)>) {
    let end = out.len();
    for (at, _) in breaks {
        out[at] = Do::Jump(end)
    }
}
fn eased(t: f32) -> f32 {
    t * (2.0 - t)
}

impl Model {
    pub fn new(p: Program, hz: u32) -> Model {
        let p: &'static Program = Box::leak(Box::new(p));
        p.funs.iter().enumerate().for_each(|(i, f)| takes_the_same_copies(p, i, &f.body));
        the_same_call_themselves(p);
        let mut loops = BTreeMap::new();
        p.funs.iter().enumerate().for_each(|(i, f)| said_about(p, i, &f.body, &mut loops));
        let code = p
            .funs
            .iter()
            .map(|f| {
                let mut out = vec![];
                flatten(p, &f.body, &mut out, &mut 0, None, &mut vec![]);
                Rc::new(out)
            })
            .collect();
        let s = State {
            objects: vec![],
            seats: vec![],
            tasks: vec![],
            touching: vec![],
            events: vec![],
            endings: vec![],
            doomed: vec![],
            next: 0,
            made: BTreeMap::new(),
        };
        let dt = (1.0 / hz as f64) as f32;
        Model {
            p,
            on: vec![],
            inside: vec![],
            loops,
            from: Default::default(),
            deep: 0,
            careful: false,
            played: Default::default(),
            claims: 0.into(),
            asking: false,
            sifted: 0.into(),
            code,
            s,
            tick: 0,
            hz: hz as f64,
            dt,
            in_tasks: false,
            running: None,
            turns: 0.into(),
            given: 0,
            all_turns: 0,
            moves: vec![],
            messages: vec![],
        }
    }
    /// Changes what is said about every loop, for a test of this model.
    pub fn believe(&mut self, change: &dyn Fn(&mut ir::Facts)) {
        self.loops.values_mut().for_each(change)
    }
    pub fn kinds(&self) -> Vec<&'static str> {
        self.p.kinds.iter().map(|k| &*k.name).collect()
    }
    pub fn kind(&self, name: &str) -> usize {
        self.p.kinds.iter().position(|k| &*k.name == name).expect("kind")
    }
    fn new_object(&mut self, kind: usize, name: String) -> Id {
        self.s.next += 1;
        let first = |c: &ir::Column| match (c.store, c.first) {
            (Store::Num, ir::First::Num(v)) => Cell::Num(v),
            (Store::Bool, ir::First::Bool(b)) => Cell::Bool(b),
            (Store::Link, _) => Cell::Link(0),
            (Store::Tick, ir::First::Never) => Cell::Tick(-1),
            (Store::Tick, _) => Cell::Tick(0),
            (Store::Effects, _) => Cell::Effects(vec![]),
            (Store::Nums, _) => Cell::Nums(vec![]),
            (Store::Vecs, _) => Cell::Vecs(vec![]),
            (Store::Links, _) => Cell::Links(vec![]),
            (Store::Parts(_), _) => Cell::Parts(vec![]),
            x => panic!("{x:?}"),
        };
        let columns = &self.p.kinds[kind].columns;
        let cells = columns.iter().map(first).collect();
        let n = self.s.made.entry(kind).or_default();
        *n += 1;
        let name = if name.is_empty() { format!("{} {n}", self.p.kinds[kind].name) } else { name };
        let (id, own) = (self.s.next, vec![false; columns.len()]);
        self.s.objects.push(Obj { id, kind, name, cells, own, since: self.tick });
        self.s.seats.push((id, kind));
        id
    }
    pub fn spawn(&mut self, kind: &str, name: &str) -> Id {
        self.new_object(self.kind(kind), name.into())
    }
    /// As if somebody had started this task of that object between two ticks.
    pub fn begin_task(&mut self, owner: Id, name: &str) {
        let kind = self.obj(owner).kind;
        let which = self.p.kinds[kind].tasks.iter().position(|t| &*t.name == name).expect("task");
        let start = Act::Start(Who::Me, vec![(kind, which)], vec![]);
        let f = Frame { me: owner, ..self.frame(self.p.kinds[kind].tasks[which].fun, owner, vec![]) };
        self.act(&f, &start).expect("room for a task")
    }
    pub fn despawn(&mut self, id: Id) {
        self.leave(id);
        self.s.seats.retain(|s| s.0 != id);
        self.s.events.clear()
    }
    /// One more turn of a loop.
    fn turn(&self) -> Result<(), &'static str> {
        self.one_of_many(true, || "go on for longer than allowed".into());
        self.turns.set(self.turns.get() - 1);
        match self.turns.get() {
            0.. => Ok(()),
            _ if self.given < TURNS => Err("All loops of this tick together ran too long"),
            _ => Err("This ran too long and was stopped"),
        }
    }
    /// Work that takes longer the more there is. It can only end a step at the next turn.
    fn work(&self, turns: usize) {
        self.turns.set(self.turns.get() - turns as i64)
    }
    fn new_turns(&mut self) {
        self.all_turns -= self.given - self.turns.get();
        self.given = self.all_turns.min(TURNS);
        self.turns.set(self.given)
    }
    pub fn objects(&self) -> &[Obj] {
        &self.s.objects
    }
    pub fn events(&self) -> &[Event] {
        &self.s.events
    }
    pub fn take_endings(&mut self) -> Vec<String> {
        std::mem::take(&mut self.s.endings)
    }
    pub fn live_tasks(&self) -> usize {
        self.s.tasks.len()
    }
    pub fn exists(&self, id: Id) -> bool {
        self.s.objects.iter().any(|o| o.id == id)
    }
    fn obj(&self, id: Id) -> &Obj {
        self.s.objects.iter().find(|o| o.id == id).expect("in the level")
    }
    pub fn obj_mut(&mut self, id: Id) -> &mut Obj {
        self.s.objects.iter_mut().find(|o| o.id == id).expect("in the level")
    }
    pub fn columns(&self, kind: usize) -> &'static [ir::Column] {
        &self.p.kinds[kind].columns
    }
    pub fn fields(&self, rows: usize) -> &'static [ir::Field] {
        &self.p.rows[rows].fields
    }
    pub fn column(&self, kind: usize, name: &str) -> usize {
        self.p.kinds[kind].columns.iter().position(|c| c.name == name).expect("column")
    }
    fn role(&self, kind: usize, role: Role) -> Option<usize> {
        self.p.kinds[kind].columns.iter().position(|c| c.role == role)
    }
    fn leave(&mut self, id: Id) {
        if !self.exists(id) {
            return;
        }
        let why = format!("{} is gone", self.obj(id).name);
        let (gone, stay): (Vec<_>, Vec<_>) =
            std::mem::take(&mut self.s.tasks).into_iter().partition(|t| t.owner == id || t.needs.contains(&id));
        self.s.tasks = stay;
        for t in gone {
            if !t.done && Some(t.id) != self.running {
                self.explain(&t, &why)
            }
        }
        self.s.events.push(Event::Gone(id));
        self.s.objects.retain(|o| o.id != id)
    }
    fn shown(&self, t: &Task) -> String {
        self.p.funs[self.p.kinds[self.obj(t.owner).kind].tasks[t.which].fun].shown.to_string()
    }
    fn explain(&mut self, t: &Task, why: &str) {
        let text = format!("{} on {} stopped: {why}", self.shown(t), self.obj(t.owner).name);
        self.s.endings.push(text)
    }

    // --- facts
    fn plays<T: std::fmt::Debug>(&self, x: &T, of: &str, known: fn(&mut Played) -> &mut HashSet<Discriminant<T>>) {
        let mut played = self.played.borrow_mut();
        if known(&mut played).insert(discriminant(x)) {
            // it prints as its name, and then what is in it
            let all = format!("{x:?}");
            let name = all.split(|c: char| !c.is_alphanumeric()).next().expect("a name");
            played.names.insert(format!("{of}::{name}"));
        }
    }
    /// The compiler has said beforehand what every function can do. Here somebody has just done something, so the facts of
    /// everybody who is running have to allow it, and of everybody who led to this task what it `reaches`.
    fn did(&self, what: Did) {
        if self.asking && !matches!(what, Did::Read(..) | Did::HaveToDoWithOthers) {
            panic!("wrong shortcut: this question can {}", self.words(what))
        }
        let has = |facts: &ir::Facts| match what {
            Did::Read(k, c) => facts.reads.contains(&(k, c)) && facts.uses.contains(&(k, c)),
            Did::Give(k, c) => facts.uses.contains(&(k, c)),
            Did::Change(k, c) => facts.changes.contains(&(k, c)) && facts.uses.contains(&(k, c)),
            Did::Reshape(k, c) => facts.reshapes.contains(&(k, c)) && facts.changes.contains(&(k, c)),
            Did::AskForAll(k) => facts.uses.contains(&(k, ir::ANY)),
            Did::Make(k) => facts.makes.contains(&k) && facts.uses.contains(&(k, ir::ANY)),
            Did::HaveToDoWithOthers => !facts.alone,
            Did::StartOrStop => facts.ends,
            Did::NeedItsOwnStep => facts.can_fail,
        };
        let reaches = |facts: &ir::Facts| match what {
            Did::Read(k, c) | Did::Give(k, c) | Did::Change(k, c) | Did::Reshape(k, c) => {
                facts.reaches.contains(&(k, c))
            }
            Did::AskForAll(k) | Did::Make(k) => facts.reaches.contains(&(k, ir::ANY)),
            // these are over before an edit can come
            Did::HaveToDoWithOthers | Did::StartOrStop | Did::NeedItsOwnStep => true,
        };
        let wrong = |f: usize, how: &str| -> ! {
            panic!("wrong facts: {} {how} {}, and they do not say so", self.p.funs[f].name, self.words(what))
        };
        for f in &self.on {
            let facts = &self.p.funs[*f].facts;
            if !has(facts) {
                wrong(*f, "can")
            }
            if !reaches(facts) {
                wrong(*f, "reaches what it can")
            }
        }
        for f in self.from.iter().filter(|f| !reaches(&self.p.funs[**f].facts)) {
            wrong(*f, "starts a task that can")
        }
        // whoever is in a loop goes by where things are in memory. If something may move now, nobody may have said that it
        // stays
        for s in &self.inside {
            let stays = self.loops.get(&std::ptr::from_ref(*s)).is_some_and(|f| match what {
                Did::Make(k) => f.fields_stay(k),
                Did::Reshape(k, c) => f.list_stays(&(k, c)),
                _ => false,
            });
            assert!(!stays, "wrong facts: the loop in line {} can {}, and they do not say so", s.line, self.words(what))
        }
        self.one_of_many(!matches!(what, Did::Read(..) | Did::Change(..)), || self.words(what));
        self.claims.set(self.claims.get() + 1)
    }
    fn words(&self, what: Did) -> String {
        let kind = |k: usize| &self.p.kinds[k].name;
        let field = |k: usize, c: usize| format!("{}.{}", kind(k), self.p.kinds[k].columns[c].name);
        match what {
            Did::Read(k, c) => format!("read {}", field(k, c)),
            Did::Give(k, c) => format!("give a new one {}", field(k, c)),
            Did::Change(k, c) => format!("change {}", field(k, c)),
            Did::Reshape(k, c) => format!("make {} longer or shorter", field(k, c)),
            Did::AskForAll(k) => format!("ask for every {}", kind(k)),
            Did::Make(k) => format!("make a new {}", kind(k)),
            Did::HaveToDoWithOthers => "have to do with others".into(),
            Did::StartOrStop => "start or stop a task".into(),
            Did::NeedItsOwnStep => "fail or destroy somebody".into(),
        }
    }
    /// In a turn that everybody of the kind has at once, nobody may do anything that somebody else can notice. Whatever is
    /// read and changed there has to belong to the object itself, and `who` says when it does not.
    fn one_of_many(&self, is_wrong: bool, what: impl Fn() -> String) {
        if let Some(f) = self.on.first().filter(|f| is_wrong && self.p.at_once.contains(f)) {
            panic!("wrong shortcut: everybody has the turn of {} at once, and it can {}", self.p.funs[*f].name, what())
        }
    }
    /// A function begins. What it is called for a step that can fail has to be written down. And if it has begun before and is
    /// not over, then everybody who has begun since then calls itself, and that has to be known.
    fn begins(&mut self, fun: usize) {
        let facts = |f: usize| &self.p.funs[f].facts;
        self.on.push(fun);
        self.one_of_many(self.on.len() > 1, || format!("call {}", self.p.funs[fun].name));
        let step = self.on[0];
        let undo = !facts(step).can_fail || facts(fun).undo;
        assert!(undo, "wrong facts: {} is part of a step that can fail, and they do not say so", self.p.funs[fun].name);
        let (_, before) = self.on.split_last().expect("one at least");
        if let Some(i) = before.iter().rposition(|f| *f == fun) {
            let unknown = before[i..].iter().find(|f| !facts(**f).calls_itself);
            if let Some(f) = unknown {
                panic!("wrong facts: {} calls itself, and they do not say so", self.p.funs[*f].name)
            }
        }
    }

    // --- values
    fn who(&self, f: &Frame, w: &Who) -> Id {
        let id = self.whom(f, w);
        if id != f.me {
            self.did(Did::HaveToDoWithOthers)
        }
        id
    }
    fn whom(&self, f: &Frame, w: &Who) -> Id {
        match w {
            Who::Me => f.me,
            Who::Link(l) => {
                let V::Link(id) = self.eval(f, l) else { panic!("a link") };
                assert!(self.exists(id), "the checker has promised that somebody is here");
                id
            }
            // somebody has taken a shortcut. It is only right if the link leads to the very row that the loop is at
            Who::Row(i) => {
                let V::Link(id) = f.locals[*i] else { panic!("a link") };
                let (kind, row) = *f.rows.get(i).expect("the loop is at somebody in this step");
                let there = self.s.seats.iter().filter(|s| s.1 == kind).nth(row);
                assert!(there == Some(&(id, kind)) && self.exists(id), "the link leads to another row");
                id
            }
        }
    }
    fn seat(&self, f: &Frame, p: &Place) -> (Id, usize) {
        let id = self.who(f, &p.who);
        let kind = self.obj(id).kind;
        (id, p.at.iter().find(|a| a.0 == kind).expect("one of the kinds").1)
    }
    fn cell(&self, f: &Frame, p: &Place) -> &Cell {
        let (id, c) = self.seat(f, p);
        self.did(Did::Read(self.obj(id).kind, c));
        &self.obj(id).cells[c]
    }
    fn cell_mut(&mut self, f: &Frame, p: &Place) -> &mut Cell {
        let (id, c) = self.seat(f, p);
        self.did(Did::Change(self.obj(id).kind, c));
        &mut self.obj_mut(id).cells[c]
    }
    /// A list that gets longer or shorter.
    fn other_length(&mut self, f: &Frame, p: &Place) -> &mut Cell {
        let (id, c) = self.seat(f, p);
        self.did(Did::Reshape(self.obj(id).kind, c));
        self.did(Did::HaveToDoWithOthers);
        self.cell_mut(f, p)
    }
    fn num(&self, f: &Frame, x: &Expr) -> f32 {
        match self.eval(f, x) {
            V::Num(v) => v,
            V::Count(n) => n as f32,
            v => panic!("{v:?} is no number"),
        }
    }
    fn vec(&self, f: &Frame, x: &Expr) -> [f32; 3] {
        let V::Vec(v) = self.eval(f, x) else { panic!("a vector") };
        v
    }
    fn truth(&self, f: &Frame, x: &Expr) -> bool {
        let V::Bool(v) = self.eval(f, x) else { panic!("yes or no") };
        v
    }
    fn holds(&self, id: u64) -> bool {
        self.s.tasks.iter().any(|t| t.id == id && !t.done || t.stands_in_for == Some(id))
    }
    fn active(&self, e: &Effect) -> bool {
        match e.until {
            Ok(tick) => self.tick < tick,
            Err(task) => self.holds(task),
        }
    }
    fn eval(&self, f: &Frame, x: &Expr) -> V {
        let bin = |op: Op, a: f32, b: f32| match op {
            Op::Add => V::Num(a + b),
            Op::Sub => V::Num(a - b),
            Op::Mul => V::Num(a * b),
            Op::Div => V::Num(a / b),
            Op::Eq => V::Bool(a == b),
            Op::Ne => V::Bool(a != b),
            Op::Lt => V::Bool(a < b),
            Op::Gt => V::Bool(a > b),
            Op::Le => V::Bool(a <= b),
            Op::Ge => V::Bool(a >= b),
        };
        let part = |v: V| if let V::Num(v) = v { v } else { panic!("a number") };
        let there = |id: Id, kinds: &[usize]| self.s.objects.iter().any(|o| o.id == id && kinds.contains(&o.kind));
        self.plays(x, "Expr", |p| &mut p.expressions);
        // the runtime tidies these up when somebody asks for them, so not many objects can do so at once
        if let Expr::IsOn(_) | Expr::Amount(_) | Expr::Length(_) | Expr::Has(..) = x {
            self.did(Did::HaveToDoWithOthers)
        }
        match x {
            Expr::Num(v) => V::Num(*v),
            Expr::Bool(b) => V::Bool(*b),
            Expr::Text(t) => V::Text(*t),
            Expr::Nobody => V::Link(0),
            Expr::Me => V::Link(f.me),
            Expr::Dt => V::Num(self.dt),
            Expr::Local(i) => f.locals[*i],
            Expr::Get(p) => match self.cell(f, p) {
                Cell::Num(v) => V::Num(*v),
                Cell::Bool(v) => V::Bool(*v),
                Cell::Link(v) => V::Link(*v),
                c => panic!("{c:?}"),
            },
            Expr::GetVec(p) => {
                let (id, c) = self.seat(f, p);
                let o = self.obj(id);
                (c..c + 3).for_each(|c| self.did(Did::Read(o.kind, c)));
                V::Vec(std::array::from_fn(|i| if let Cell::Num(v) = o.cells[c + i] { v } else { panic!("a number") }))
            }
            Expr::Vec(v) => V::Vec([self.num(f, &v[0]), self.num(f, &v[1]), self.num(f, &v[2])]),
            Expr::Axis(v, i) => V::Num(self.vec(f, v)[*i]),
            Expr::Bin(op, a, b) => bin(*op, self.num(f, a), self.num(f, b)),
            Expr::VecBin(op, a, b) => {
                let (a, b) = (self.vec(f, a), self.vec(f, b));
                V::Vec(std::array::from_fn(|i| part(bin(*op, a[i], b[i]))))
            }
            Expr::Scale(op, a, b) => {
                let (a, b) = (self.vec(f, a), self.num(f, b));
                V::Vec(a.map(|a| part(bin(*op, a, b))))
            }
            Expr::Same(_, a, b) => V::Bool(match (self.eval(f, a), self.eval(f, b)) {
                (V::Link(a), V::Link(b)) => {
                    let known = |x: Id| if self.exists(x) { x } else { 0 };
                    known(a) == known(b)
                }
                (a, b) => a == b,
            }),
            Expr::And(a, b) => V::Bool(self.truth(f, a) && self.truth(f, b)),
            Expr::Or(a, b) => V::Bool(self.truth(f, a) || self.truth(f, b)),
            Expr::Not(a) => V::Bool(!self.truth(f, a)),
            Expr::Neg(a) => V::Num(-self.num(f, a)),
            Expr::NegVec(a) => V::Vec(self.vec(f, a).map(|v| -v)),
            Expr::Min(a, b) | Expr::Max(a, b) => {
                let (a, b, is_min) = (self.num(f, a), self.num(f, b), matches!(x, Expr::Min(..)));
                V::Num(if a.is_nan() || b.is_nan() {
                    f32::NAN
                } else if (is_min && a < b) || (!is_min && a > b) {
                    a
                } else {
                    b
                })
            }
            Expr::Lerp(v) => {
                let [a, b, t] = [0, 1, 2].map(|i| self.num(f, &v[i]));
                V::Num(a + (b - a) * t)
            }
            Expr::LerpVec(v) => {
                let (a, b, t) = (self.vec(f, &v[0]), self.vec(f, &v[1]), self.num(f, &v[2]));
                V::Vec(std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t))
            }
            Expr::IsZero(a) => V::Bool(self.vec(f, a) == [0.0; 3]),
            Expr::Normalized(a) => {
                let v = self.vec(f, a).map(|v| v as f64);
                let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
                V::Vec(if n == 0.0 || n.is_nan() { [0.0; 3] } else { v.map(|v| (v / n) as f32) })
            }
            Expr::Far(a) => {
                let v = self.vec(f, a).map(|v| v as f64);
                V::Num((v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt() as f32)
            }
            // as strict as it may be, so that everything counts that the compiler has got wrong about it
            Expr::Near(op, a, than) => {
                let (far, than) = (self.num(f, &Expr::Far(a.clone())), self.num(f, than));
                V::Bool(if *op == Op::Lt { far < than } else { *op == Op::Le && far <= than })
            }
            Expr::Exists(l, kinds) => {
                let V::Link(id) = self.eval(f, l) else { panic!("a link") };
                V::Bool(there(id, kinds))
            }
            Expr::Within(p, d) => {
                let Cell::Tick(at) = *self.cell(f, p) else { panic!("a clock") };
                V::Bool(at >= 0 && (self.tick - at) as f64 <= self.num(f, d) as f64 * self.hz + 0.5)
            }
            Expr::Finished(p) => {
                let Cell::Tick(at) = *self.cell(f, p) else { panic!("a clock") };
                V::Bool(self.tick >= at)
            }
            Expr::IsOn(p) => {
                let Cell::Effects(all) = self.cell(f, p) else { panic!("a flag") };
                V::Bool(all.iter().any(|e| self.active(e)))
            }
            Expr::Amount(p) => {
                let Cell::Effects(all) = self.cell(f, p) else { panic!("a boost") };
                let active: Vec<&Effect> = all.iter().filter(|e| self.active(e)).collect();
                self.work(active.len());
                let mut names: Vec<Option<usize>> = vec![];
                let mut product = 1f32;
                for e in &active {
                    if !names.contains(&e.name) {
                        names.push(e.name);
                        let same = active.iter().filter(|o| o.name == e.name);
                        product *= same.max_by(|a, b| strength(a).total_cmp(&strength(b))).expect("one").amount
                    }
                }
                V::Num(product)
            }
            Expr::Length(p) => V::Num(match self.cell(f, p) {
                Cell::Nums(l) => l.len(),
                Cell::Vecs(l) => l.len(),
                Cell::Links(l) => {
                    let n = l.iter().filter(|l| self.exists(**l)).count();
                    self.work(n / 8);
                    n
                }
                Cell::Parts(l) => l.len(),
                c => panic!("{c:?}"),
            } as f32),
            Expr::HowMany(kinds) => {
                self.did(Did::HaveToDoWithOthers);
                kinds.iter().for_each(|k| self.did(Did::AskForAll(*k)));
                V::Num(self.s.objects.iter().filter(|o| kinds.contains(&o.kind)).count() as f32)
            }
            Expr::Has(p, x) => V::Bool({
                let (cell, v) = (self.cell(f, p), self.eval(f, x));
                self.work(self.visible(cell) / 8);
                match (cell, v) {
                    (Cell::Nums(l), V::Num(v)) => l.contains(&v),
                    (Cell::Vecs(l), V::Vec(v)) => l.contains(&v),
                    (Cell::Links(l), V::Link(v)) => l.contains(&v) && self.exists(v),
                    (c, v) => panic!("{c:?} {v:?}"),
                }
            }),
        }
    }
    /// How long a list is for the game: without those who are gone.
    fn visible(&self, list: &Cell) -> usize {
        match list {
            Cell::Nums(l) => l.len(),
            Cell::Vecs(l) => l.len(),
            Cell::Links(l) => l.iter().filter(|l| self.exists(**l)).count(),
            c => panic!("{c:?}"),
        }
    }
    fn ticks(&self, d: f32) -> Result<i64, &'static str> {
        if d.is_nan() || d >= 1e6 {
            return Err("This duration is too long");
        }
        Ok(((d as f64 * self.hz - 1e-3).ceil() as i64).max(1))
    }

    // --- steps
    fn frame(&self, fun: usize, me: Id, args: Vec<V>) -> Frame {
        let zero = |t: &ir::Ty| match t {
            ir::Ty::Num => V::Num(0.0),
            ir::Ty::Vec => V::Vec([0.0; 3]),
            ir::Ty::Bool => V::Bool(false),
            ir::Ty::Text => V::Text(usize::MAX),
            ir::Ty::Link => V::Link(0),
            ir::Ty::Count => V::Count(0),
        };
        let mut locals: Vec<V> = self.p.funs[fun].locals.iter().map(|l| zero(&l.1)).collect();
        locals[..args.len()].copy_from_slice(&args);
        Frame {
            fun,
            me,
            code: self.code[fun].clone(),
            at: 0,
            locals,
            loops: vec![],
            rows: BTreeMap::new(),
            asked: BTreeMap::new(),
        }
    }
    fn over(&self) -> bool {
        self.running.is_some_and(|id| !self.s.tasks.iter().any(|t| t.id == id && !t.done))
    }
    /// Runs a function, or a task until it waits.
    fn exec(&mut self, f: &mut Frame, clock: &mut Option<(i64, i64)>) -> Res<Out> {
        self.begins(f.fun);
        let itself = self.p.funs[f.fun].facts.calls_itself;
        let around = self.inside.len();
        let out = if itself { self.goes_deeper(f.fun).and_then(|_| self.run(f, clock)) } else { self.run(f, clock) };
        if out.is_err() {
            self.did(Did::NeedItsOwnStep)
        }
        self.deep -= itself as u32;
        self.on.pop();
        self.inside.truncate(around);
        out
    }
    /// Calling a function that calls itself is a turn, and only so many calls can be inside of each other.
    fn goes_deeper(&mut self, fun: usize) -> Res<()> {
        let line = self.p.funs[fun].line;
        self.deep += 1;
        if self.deep > DEPTH {
            return Err((line, "Too many nested calls"));
        }
        self.turn().map_err(|why| (line, why))
    }
    fn run(&mut self, f: &mut Frame, clock: &mut Option<(i64, i64)>) -> Res<Out> {
        let code = f.code.clone();
        // this is another step, so nobody has to be where he was in the one before
        f.rows.clear();
        while f.at < code.len() {
            f.at += 1;
            match &code[f.at - 1] {
                Do::Jump(to) => f.at = *to,
                Do::Into(s) => self.inside.push(s),
                // a task can wake up in the middle of a loop, and nothing is said about that one
                Do::OutOf(s) => _ = self.inside.pop_if(|last| std::ptr::eq(*last, *s)),
                Do::Unless(c, to) => {
                    if !self.truth(f, c) {
                        f.at = *to
                    }
                }
                Do::Turn(line) => self.turn().map_err(|why| (*line, why))?,
                Do::Asks(id) => _ = f.asked.remove(id),
                Do::Ask(id, many, quick, each) => self.ask(f, *id, *many, quick, each),
                Do::Passes(id, again, question, to) => {
                    let (passes, asked) = (self.truth(f, question), &f.asked[id]);
                    let known = asked.passes[asked.now - asked.first];
                    assert!(
                        known == Some(passes),
                        "wrong shortcut: asked before, the answer was {known:?} and not {passes}"
                    );
                    self.sifted.set(self.sifted.get() + 1);
                    if passes && *again {
                        f.asked.remove(id);
                    }
                    if !passes {
                        f.at = *to
                    }
                }
                Do::Spend(line, from, to) => {
                    let (from, to) = (self.num(f, from), self.num(f, to));
                    let turns = if to >= from { (to - from) as i64 + 1 } else { 0 };
                    if turns > 0 && turns > self.turns.get() {
                        self.turns.set(self.turns.get().min(0));
                        self.turn().map_err(|why| (*line, why))?
                    }
                    self.work(turns as usize)
                }
                Do::Begin(id, list, changes, calls) => {
                    let cell = self.cell(f, list);
                    let all: Vec<V> = match cell {
                        Cell::Nums(l) => l.iter().map(|v| V::Num(*v)).collect(),
                        Cell::Vecs(l) => l.iter().map(|v| V::Vec(*v)).collect(),
                        Cell::Links(l) => l.iter().filter(|l| self.exists(**l)).map(|l| V::Link(*l)).collect(),
                        c => panic!("{c:?}"),
                    };
                    let copies = *changes || self.careful && *calls;
                    self.work(if copies { all.len() / 8 } else { 0 });
                    f.loops.resize(f.loops.len().max(id + 1), (vec![], 0));
                    f.loops[*id] = (all, 0)
                }
                Do::BeginAll(id) => {
                    f.loops.resize(f.loops.len().max(id + 1), (vec![], 0));
                    // the last one who was made before, and which of the kinds it is at
                    f.loops[*id] = (vec![V::Link(self.s.next), V::Count(0)], 0)
                }
                Do::NextOf(line, id, item, kinds, end) => loop {
                    self.did(Did::HaveToDoWithOthers);
                    kinds.iter().for_each(|k| self.did(Did::AskForAll(*k)));
                    let (V::Link(last), V::Count(k)) = (f.loops[*id].0[0], f.loops[*id].0[1]) else { panic!("a loop") };
                    let Some(kind) = kinds.get(k as usize) else {
                        f.at = *end;
                        break;
                    };
                    let Some(who) = self.s.seats.iter().filter(|s| s.1 == *kind).nth(f.loops[*id].1).map(|s| s.0)
                    else {
                        f.loops[*id] = (vec![V::Link(last), V::Count(k + 1)], 0);
                        continue;
                    };
                    self.turn().map_err(|why| (*line, why))?;
                    f.rows.insert(*item, (*kind, f.loops[*id].1));
                    f.loops[*id].1 += 1;
                    if who <= last && self.exists(who) {
                        f.locals[*item] = V::Link(who);
                        break;
                    }
                },
                Do::Items(id, item, list) => {
                    let n = self.length(f, list);
                    f.loops.resize(f.loops.len().max(id + 1), (vec![], 0));
                    f.loops[*id] = (vec![], n);
                    f.locals[*item] = V::Count(-1)
                }
                Do::More(id, item, list, end) => {
                    let V::Count(n) = f.locals[*item] else { panic!("a count") };
                    if ((n + 1) as usize) < f.loops[*id].1.min(self.length(f, list)) {
                        f.locals[*item] = V::Count(n + 1)
                    } else {
                        f.at = *end
                    }
                }
                Do::Next(id, item, end) => {
                    let (all, n) = &mut f.loops[*id];
                    if *n == all.len() {
                        f.at = *end
                    } else {
                        f.locals[*item] = all[*n];
                        *n += 1
                    }
                }
                Do::One(s) => {
                    if let Some(out) = self.one(f, s, clock).map_err(|e| self.at_line((s.line, e)))? {
                        return Ok(out);
                    }
                }
            }
        }
        Ok(Out::Done(None))
    }
    /// What comes before a question. In here, an `if` is no jump.
    fn work_out(&mut self, f: &mut Frame, b: &[Stmt]) {
        for s in b {
            if let St::If(x, yes, no) = &s.kind {
                let side = if self.truth(f, x) { yes } else { no };
                self.work_out(f, side)
            } else {
                let done = self.one(f, s, &mut None);
                assert!(matches!(done, Ok(None)), "wrong shortcut: this question can fail")
            }
        }
    }
    /// Works out a question for this one and for those that come next, before any of them has a turn. Nothing may come of
    /// that but the answers.
    fn ask(&mut self, f: &mut Frame, id: usize, many: usize, quick: &Option<Quick>, each: &'static Stmt) {
        let (before, question, _) = each.kind.question().expect("a question");
        let count = |l: usize| if let V::Count(n) = f.locals[l] { n as usize } else { panic!("a count") };
        let (kind, now) = match &each.kind {
            St::All { item, .. } => f.rows[item],
            St::Items { item, .. } => (0, count(*item)),
            St::Count { state, .. } => (0, count(state[3])),
            s => panic!("{s:?}"),
        };
        if let Some(asked) = f.asked.get_mut(&id)
            && asked.kind == kind
            && (asked.first..asked.first + many).contains(&now)
        {
            asked.now = now;
            return;
        }
        let same = |m: &Model| {
            (m.turns.get(), m.s.events.len(), m.s.next, m.messages.len(), m.s.tasks.len(), m.s.doomed.len())
        };
        let as_before = same(self);
        self.asking = true;
        let mut passes = vec![];
        for n in now..now + many {
            let mut g = f.clone();
            let is_there = match &each.kind {
                St::All { item, .. } => {
                    let who =
                        self.s.seats.iter().filter(|s| s.1 == kind).nth(n).map(|s| s.0).filter(|id| self.exists(*id));
                    g.rows.insert(*item, (kind, n));
                    who.map(|id| g.locals[*item] = V::Link(id)).is_some()
                }
                St::Items { item, list, .. } => {
                    g.locals[*item] = V::Count(n as i64);
                    n < self.length(&g, list)
                }
                St::Count { state: [i, first, last, count], .. } => {
                    let (V::Num(from), V::Num(to)) = (g.locals[*first], g.locals[*last]) else { panic!("numbers") };
                    (g.locals[*count], g.locals[*i]) = (V::Count(n as i64), V::Num(from + n as f32));
                    from + n as f32 <= to
                }
                s => panic!("{s:?}"),
            };
            passes.push(is_there.then(|| {
                let mut h = g.clone();
                self.work_out(&mut g, before);
                let passes = self.truth(&g, question);
                if let Some(quick) = quick {
                    self.work_out(&mut h, &quick.before);
                    let may = self.truth(&h, &quick.question);
                    assert!(may || !passes, "wrong shortcut: a quick question leaves out somebody who passes");
                    // `Near` is exact in here, so nothing is left that could make a difference
                    assert!(may == passes || !quick.nearly, "wrong shortcut: this is not nearly the same question")
                }
                passes
            }))
        }
        self.asking = false;
        assert!(same(self) == as_before, "wrong shortcut: somebody could notice this question");
        f.asked.insert(id, Asked { kind, first: now, passes, now });
    }
    fn length(&self, f: &Frame, list: &Place) -> usize {
        match self.cell(f, list) {
            Cell::Nums(l) => l.len(),
            Cell::Vecs(l) => l.len(),
            Cell::Parts(l) => l.len(),
            c => panic!("{c:?}"),
        }
    }
    /// Where in the list this is, if there is something.
    fn item(&self, f: &Frame, list: &Place, at: &Expr) -> Result<usize, Why> {
        let V::Count(i) = self.eval(f, at) else { panic!("a place in a list") };
        self.there(f, list, i)
    }
    fn there(&self, f: &Frame, list: &Place, i: i64) -> Result<usize, Why> {
        let n = self.length(f, list);
        if (0..n as i64).contains(&i) {
            return Ok(i as usize);
        }
        let has = if n == 0 { "It is empty".into() } else { format!("It has {n}, and the first one is 0") };
        Err(Why::Here(format!("There is no item {i} in this list. {has}").leak()))
    }
    fn set_item(&mut self, f: &Frame, item: &Item, v: V) -> Result<(), Why> {
        let (i, field) = (self.item(f, &item.list, &item.at)?, item.field.unwrap_or(0));
        match (self.cell_mut(f, &item.list), v) {
            (Cell::Nums(l), V::Num(v)) => l[i] = v,
            (Cell::Vecs(l), V::Num(v)) => l[i][field] = v,
            (Cell::Vecs(l), V::Vec(v)) => l[i] = v,
            (Cell::Parts(l), v) => put(&mut l[i], field, v),
            (c, v) => panic!("{c:?} {v:?}"),
        }
        Ok(())
    }
    /// What a new item of this list begins with.
    fn first_part(&self, f: &Frame, list: &Place) -> Vec<Cell> {
        let (id, c) = self.seat(f, list);
        let Store::Parts(r) = self.p.kinds[self.obj(id).kind].columns[c].store else { panic!("parts") };
        let one = |x: &ir::Field| match (x.store, x.first) {
            (Store::Num, ir::First::Num(v)) => Cell::Num(v),
            (Store::Bool, ir::First::Bool(v)) => Cell::Bool(v),
            _ => Cell::Link(0),
        };
        self.p.rows[r].fields.iter().map(one).collect()
    }
    /// An error in a function that was called names the line in there.
    fn at_line(&mut self, (line, why): (u32, Why)) -> (u32, &'static str) {
        match why {
            Why::Here(why) => (line, why),
            Why::Deeper(line, why) => (line, why),
        }
    }
    fn one(&mut self, f: &mut Frame, s: &Stmt, clock: &mut Option<(i64, i64)>) -> Result<Option<Out>, Why> {
        self.plays(&s.kind, "St", |p| &mut p.statements);
        match &s.kind {
            // these are jumps, and they come next
            St::If(..) | St::While(..) | St::Count { .. } | St::Each { .. } | St::All { .. } | St::Items { .. } => {}
            St::Break | St::Continue | St::Sift { .. } => {}
            St::Let(i, x) => {
                let v = match (f.locals[*i], self.eval(f, x)) {
                    (V::Count(_), V::Num(v)) => V::Count(v as i64),
                    (_, v) => v,
                };
                f.locals[*i] = v
            }
            St::Set(p, x) => {
                let v = self.eval(f, x);
                *self.cell_mut(f, p) = match v {
                    V::Num(v) => Cell::Num(v),
                    V::Bool(v) => Cell::Bool(v),
                    V::Link(v) => Cell::Link(v),
                    v => panic!("{v:?}"),
                }
            }
            St::SetVec(p, x) => {
                let v = self.vec(f, x);
                self.set_vec(f, p, v)
            }
            St::Find { into, list, index } => {
                let at = self.num(f, index);
                if !(at >= 0.0 && at < 16777216.0 && at.fract() == 0.0) {
                    return Err(Why::Here("An item is found by a whole number from 0 on"));
                }
                f.locals[*into] = V::Count(self.there(f, list, at as i64)? as i64)
            }
            St::Look(into, item) => {
                let (i, field) = (self.item(f, &item.list, &item.at)?, item.field.unwrap_or(0));
                let is_vec = matches!(f.locals[*into], V::Vec(_));
                f.locals[*into] = match self.cell(f, &item.list) {
                    Cell::Nums(l) => V::Num(l[i]),
                    Cell::Vecs(l) if is_vec => V::Vec(l[i]),
                    Cell::Vecs(l) => V::Num(l[i][field]),
                    Cell::Parts(l) if is_vec => V::Vec(std::array::from_fn(|a| match l[i][field + a] {
                        Cell::Num(v) => v,
                        ref c => panic!("{c:?}"),
                    })),
                    Cell::Parts(l) => match l[i][field] {
                        Cell::Num(v) => V::Num(v),
                        Cell::Bool(v) => V::Bool(v),
                        Cell::Link(v) => V::Link(v),
                        ref c => panic!("{c:?}"),
                    },
                    c => panic!("{c:?}"),
                }
            }
            St::SetItem(item, x) | St::SetItemVec(item, x) => {
                let v = self.eval(f, x);
                self.set_item(f, item, v)?
            }
            St::PutItem { list, at, values } => {
                let mut new = self.first_part(f, list);
                for (field, _, x) in values {
                    put(&mut new, *field, self.eval(f, x))
                }
                let at = at.as_ref().map(|at| self.item(f, list, at)).transpose()?;
                let cell = if at.is_some() { self.cell_mut(f, list) } else { self.other_length(f, list) };
                let Cell::Parts(l) = cell else { panic!("parts") };
                match at {
                    Some(i) => l[i] = new,
                    None => l.push(new),
                }
            }
            St::Return(x) => return Ok(Some(Out::Done(x.as_ref().map(|x| self.eval(f, x))))),
            St::Call(into, c) => {
                let me = self.who(f, &c.who);
                let kind = self.obj(me).kind;
                let fun = c.funs.iter().find(|x| x.0 == Some(kind)).expect("one of the kinds").1;
                let args = c.args.iter().map(|a| self.eval(f, a)).collect();
                let mut inner = self.frame(fun, me, args);
                match self.exec(&mut inner, &mut None).map_err(|(line, why)| Why::Deeper(line, why))? {
                    Out::Done(v) => {
                        if let (Some(i), Some(v)) = (into, v) {
                            f.locals[*i] = v
                        }
                    }
                    _ => return Ok(Some(Out::Over)),
                }
                if self.over() {
                    return Ok(Some(Out::Over));
                }
            }
            St::Wait(d) => {
                let n = self.ticks(self.num(f, d)).map_err(Why::Here)?;
                clock.as_mut().expect("a task").0 = self.tick + n;
                return Ok(Some(Out::Later));
            }
            St::Slide { distance, time, body: _, state: [k, count, by, long, was] } => {
                // this statement is come back to until the way is done. The counter says whether it has begun
                let begun = matches!(f.locals[*count], V::Count(n) if n > 0);
                if !begun {
                    let (d, t) = (self.vec(f, distance), self.num(f, time));
                    let n = self.ticks(t).map_err(Why::Here)?;
                    f.locals[*by] = V::Vec(d);
                    f.locals[*long] = V::Num(t);
                    f.locals[*count] = V::Count(n);
                    f.locals[*k] = V::Count(0);
                    f.locals[*was] = V::Num(0.0)
                }
                let (V::Count(done), V::Count(n), V::Vec(by), V::Num(long), V::Num(old)) =
                    (f.locals[*k], f.locals[*count], f.locals[*by], f.locals[*long], f.locals[*was])
                else {
                    panic!("a slide")
                };
                if done == n {
                    f.locals[*count] = V::Count(0);
                    return Ok(None);
                }
                f.at -= 1;
                let c = clock.as_mut().expect("a task");
                if c.1 == self.tick {
                    c.0 = self.tick + 1;
                    return Ok(Some(Out::Later));
                }
                c.1 = self.tick;
                f.locals[*k] = V::Count(done + 1);
                let to = if done + 1 == n { 1.0 } else { ((done + 1) as f64 * self.dt as f64) as f32 / long };
                f.locals[*was] = V::Num(to);
                let kind = self.obj(f.me).kind;
                let (push, moves) = (self.role(kind, Role::Push).unwrap(), self.role(kind, Role::Moves).unwrap());
                (push..push + 3).chain([moves]).for_each(|c| self.did(Did::Change(kind, c)));
                let o = self.obj_mut(f.me);
                o.cells[moves] = Cell::Bool(true);
                for i in 0..3 {
                    let Cell::Num(v) = &mut o.cells[push + i] else { panic!("a number") };
                    *v += by[i] * eased(to) - by[i] * eased(old)
                }
            }
            St::Needs(x, kinds) => {
                let V::Link(id) = self.eval(f, x) else { panic!("a link") };
                let me = self.running.expect("a task");
                let t = self.s.tasks.iter().position(|t| t.id == me).expect("the task");
                if !self.s.objects.iter().any(|o| o.id == id && kinds.contains(&o.kind)) {
                    let t = self.s.tasks.remove(t);
                    self.explain(&t, "what it needs is gone");
                    return Ok(Some(Out::Over));
                }
                let needs = &mut self.s.tasks[t].needs;
                if !needs.contains(&id) {
                    if needs.len() == 4 {
                        return Err(Why::Here("A task can need four others at most"));
                    }
                    needs.push(id)
                }
            }
            St::Make { into, kind, given } => {
                let all: Vec<_> = given.iter().map(|(c, _, x)| (*c, self.eval(f, x))).collect();
                self.did(Did::HaveToDoWithOthers);
                self.did(Did::Make(*kind));
                let id = self.new_object(*kind, String::new());
                let tuning: Vec<bool> = self.p.kinds[*kind].columns.iter().map(|c| c.tuning).collect();
                let o = self.obj_mut(id);
                for (c, v) in &all {
                    let (c, v) = (*c, *v);
                    o.own[c] = tuning[c];
                    match v {
                        V::Num(v) => o.cells[c] = Cell::Num(v),
                        V::Bool(v) => o.cells[c] = Cell::Bool(v),
                        V::Link(v) => o.cells[c] = Cell::Link(v),
                        V::Vec(v) => (0..3).for_each(|i| o.cells[c + i] = Cell::Num(v[i])),
                        v => panic!("{v:?}"),
                    }
                }
                // an edit must not take these fields away from code that still runs
                for (c, v) in all {
                    let three = matches!(v, V::Vec(_));
                    (c..if three { c + 3 } else { c + 1 }).for_each(|c| self.did(Did::Give(*kind, c)))
                }
                self.s.events.push(Event::Made(id));
                f.locals[*into] = V::Link(id)
            }
            St::Do(a) => {
                self.act(f, a).map_err(Why::Here)?;
                if self.over() {
                    return Ok(Some(Out::Over));
                }
            }
        }
        Ok(None)
    }
    fn set_vec(&mut self, f: &Frame, p: &Place, v: [f32; 3]) {
        let (id, c) = self.seat(f, p);
        let kind = self.obj(id).kind;
        (c..c + 3).for_each(|c| self.did(Did::Change(kind, c)));
        let o = self.obj_mut(id);
        (0..3).for_each(|i| o.cells[c + i] = Cell::Num(v[i]))
    }
    fn add_effect(&mut self, f: &Frame, p: &Place, new: Effect) {
        self.did(Did::HaveToDoWithOthers);
        let Cell::Effects(all) = self.cell(f, p).clone() else { panic!("effects") };
        let replaced = |e: &Effect| {
            e.name == new.name
                && match (e.until, new.until) {
                    (Ok(a), Ok(b)) => a <= b && strength(e).total_cmp(&strength(&new)).is_le(),
                    (a, b) => a == b,
                }
        };
        let mut all: Vec<Effect> = all.into_iter().filter(|e| self.active(e)).collect();
        self.work(all.len());
        all.retain(|e| !replaced(e));
        all.push(new);
        *self.cell_mut(f, p) = Cell::Effects(all)
    }
    fn act(&mut self, f: &Frame, a: &Act) -> Result<(), &'static str> {
        let text = |x: &Expr, m: &Self| {
            let V::Text(t) = m.eval(f, x) else { panic!("a text") };
            m.p.texts[t].to_string()
        };
        self.plays(a, "Act", |p| &mut p.acts);
        if let Act::Say(_) | Act::Cue(_) | Act::Destroy(_) | Act::Start(..) | Act::Stop(..) = a {
            self.did(Did::HaveToDoWithOthers)
        }
        match a {
            Act::Restart(p) => *self.cell_mut(f, p) = Cell::Tick(self.tick),
            Act::Clear(p) => *self.cell_mut(f, p) = Cell::Tick(-1),
            Act::Countdown(p, d) => {
                let end = self.tick + self.ticks(self.num(f, d))?;
                *self.cell_mut(f, p) = Cell::Tick(end)
            }
            Act::AddBoost(p, name, by, d) => {
                let (amount, d) = (self.num(f, by), self.ticks(self.num(f, d))?);
                self.add_effect(f, p, Effect { name: Some(*name), amount, until: Ok(self.tick + d) })
            }
            Act::HoldBoost(p, name, by) => {
                let amount = self.num(f, by);
                self.add_effect(f, p, Effect { name: Some(*name), amount, until: Err(self.running.expect("a task")) })
            }
            Act::Hold(p) => {
                self.add_effect(f, p, Effect { name: None, amount: 1.0, until: Err(self.running.expect("a task")) })
            }
            Act::Run(p, v) => {
                let v = self.vec(f, v);
                let (id, c) = self.seat(f, p);
                let kind = self.obj(id).kind;
                [c, c + 2].into_iter().for_each(|c| self.did(Did::Change(kind, c)));
                let o = self.obj_mut(id);
                (o.cells[c], o.cells[c + 2]) = (Cell::Num(v[0]), Cell::Num(v[2]))
            }
            Act::Say(t) => {
                let t = text(t, self);
                self.messages.push(t)
            }
            Act::Cue(t) => {
                let t = text(t, self);
                self.s.events.push(Event::Cue(f.me, t))
            }
            Act::Destroy(x) => {
                let V::Link(id) = self.eval(f, x) else { panic!("a link") };
                // whoever it is leaves when the step is over, and has no turn after that
                self.did(Did::NeedItsOwnStep);
                self.s.doomed.push(id)
            }
            Act::Add(p, x) => {
                let v = self.eval(f, x);
                match (self.other_length(f, p), v) {
                    (Cell::Nums(l), V::Num(v)) => l.push(v),
                    (Cell::Vecs(l), V::Vec(v)) => l.push(v),
                    (Cell::Links(l), V::Link(v)) => l.push(v),
                    (c, v) => panic!("{c:?} {v:?}"),
                }
            }
            Act::Remove(p, x) => {
                let v = self.eval(f, x);
                self.work(self.visible(self.cell(f, p)) / 8);
                fn first<T: PartialEq>(l: &mut Vec<T>, v: T) {
                    if let Some(i) = l.iter().position(|x| *x == v) {
                        l.remove(i);
                    }
                }
                match (self.other_length(f, p), v) {
                    (Cell::Nums(l), V::Num(v)) => first(l, v),
                    (Cell::Vecs(l), V::Vec(v)) => first(l, v),
                    (Cell::Links(l), V::Link(v)) => first(l, v),
                    (c, v) => panic!("{c:?} {v:?}"),
                }
            }
            Act::Empty(p) => {
                let c = self.other_length(f, p);
                *c = match c {
                    Cell::Nums(_) => Cell::Nums(vec![]),
                    Cell::Vecs(_) => Cell::Vecs(vec![]),
                    Cell::Parts(_) => Cell::Parts(vec![]),
                    _ => Cell::Links(vec![]),
                }
            }
            Act::Resize(p, n) => {
                let n = self.num(f, n);
                if !(0.0..=16777216.0).contains(&n) || n.fract() != 0.0 {
                    return Err("A list cannot be this long");
                }
                self.work(n as usize / 8);
                let new = if let Cell::Parts(_) = self.cell(f, p) { self.first_part(f, p) } else { vec![] };
                match self.other_length(f, p) {
                    Cell::Nums(l) => l.resize(n as usize, 0.0),
                    Cell::Vecs(l) => l.resize(n as usize, [0.0; 3]),
                    Cell::Parts(l) => l.resize(n as usize, new),
                    c => panic!("{c:?}"),
                }
            }
            Act::Start(who, to, args) => {
                self.did(Did::StartOrStop);
                let owner = self.who(f, who);
                let kind = self.obj(owner).kind;
                let which = to.iter().find(|t| t.0 == kind).expect("one of the kinds").1;
                let args = args.iter().map(|a| self.eval(f, a)).collect();
                let mut stands_in_for = None;
                if let Some(i) = self.s.tasks.iter().position(|t| (t.owner, t.which) == (owner, which)) {
                    let old = self.s.tasks.remove(i);
                    if !old.done {
                        stands_in_for = Some(old.stands_in_for.unwrap_or(old.id));
                        if Some(old.id) != self.running {
                            self.explain(&old, "it was started again")
                        }
                    }
                }
                let frame = self.frame(self.p.kinds[kind].tasks[which].fun, owner, args);
                self.s.next += 1;
                let soon = self.in_tasks || self.obj(owner).since == self.tick;
                self.s.tasks.push(Task {
                    id: self.s.next,
                    owner,
                    which,
                    frame,
                    wake: self.tick + soon as i64,
                    stepped: -1,
                    needs: vec![],
                    stands_in_for,
                    done: false,
                    from: Rc::new(self.on.iter().chain(self.from.iter()).copied().collect()),
                })
            }
            Act::Stop(who, to) => {
                self.did(Did::StartOrStop);
                let owner = self.who(f, who);
                let kind = self.obj(owner).kind;
                let which = to.iter().find(|t| t.0 == kind).expect("one of the kinds").1;
                if let Some(i) = self.s.tasks.iter().position(|t| (t.owner, t.which) == (owner, which)) {
                    let old = self.s.tasks.remove(i);
                    if !old.done && Some(old.id) != self.running {
                        self.explain(&old, "it was told to")
                    }
                }
            }
        }
        Ok(())
    }
    /// The step is over and stays. Whoever it wanted to destroy is gone from here on.
    fn commit(&mut self) {
        for id in std::mem::take(&mut self.s.doomed) {
            self.leave(id)
        }
    }
    /// Something that the world starts: an update, or a touch.
    fn step(&mut self, name: &str, fun: usize, me: Id, args: Vec<V>) {
        let before = self.s.clone();
        self.new_turns();
        self.deep = 0;
        let mut f = self.frame(fun, me, args);
        match self.exec(&mut f, &mut None) {
            Ok(_) => self.commit(),
            Err((line, why)) => {
                self.s = before;
                self.messages.push(format!("{name} stopped at line {line}: {why}"))
            }
        }
    }
    fn acting(&self, kind: usize) -> Vec<Id> {
        self.s.objects.iter().filter(|o| o.kind == kind && o.since < self.tick).map(|o| o.id).collect()
    }
    pub fn tick(&mut self) {
        self.s.events.clear();
        self.tick += 1;
        (self.all_turns, self.given) = (ALL_TURNS, 0);
        self.turns.set(0);
        let p = self.p;
        for (k, kind) in p.kinds.iter().enumerate() {
            let Some(fun) = kind.update else { continue };
            for id in self.acting(k) {
                if self.exists(id) {
                    self.step(&format!("{}.update", kind.name), fun, id, vec![])
                }
            }
        }
        self.in_tasks = true;
        for id in self.s.tasks.iter().map(|t| t.id).collect::<Vec<_>>() {
            let Some(i) = self.s.tasks.iter().position(|t| t.id == id && !t.done && t.wake <= self.tick) else {
                continue;
            };
            self.s.tasks[i].stands_in_for = None;
            let mut t = self.s.tasks[i].clone();
            let before = self.s.clone();
            self.new_turns();
            self.deep = 0;
            self.running = Some(id);
            self.from = t.from.clone();
            let mut clock = Some((t.wake, t.stepped));
            let out = self.exec(&mut t.frame, &mut clock);
            self.from = Default::default();
            let (wake, stepped) = clock.expect("a clock");
            let done = !matches!(out, Ok(Out::Later));
            if let Err((line, why)) = out {
                self.s = before;
                self.explain(&t, &format!("an error at line {line}: {why}"));
                let shown = self.shown(&t);
                self.messages.push(format!("{shown} stopped at line {line}: {why}"));
            } else {
                self.commit()
            }
            self.running = None;
            if let Some(me) = self.s.tasks.iter_mut().find(|t| t.id == id) {
                (me.frame, me.wake, me.stepped, me.done) = (t.frame, wake, stepped, done)
            }
        }
        self.in_tasks = false;
        self.s.tasks.retain(|t| !t.done);
        self.move_bodies();
        self.touch();
        let here: Vec<Id> = self.s.objects.iter().map(|o| o.id).collect();
        self.s.seats.retain(|s| here.contains(&s.0))
    }
    fn move_bodies(&mut self) {
        self.moves.clear();
        for k in 0..self.p.kinds.len() {
            let roles = [Role::Moves, Role::Ground, Role::Gravity, Role::Velocity, Role::Push, Role::Place];
            let [Some(moves), Some(ground), Some(gravity), Some(velocity), Some(push), Some(place)] =
                roles.map(|r| self.role(k, r))
            else {
                continue;
            };
            for id in self.acting(k) {
                let dt = self.dt;
                let o = self.obj_mut(id);
                if !matches!(o.cells[moves], Cell::Bool(true)) {
                    continue;
                }
                let get = |o: &Obj, c: usize| if let Cell::Num(v) = o.cells[c] { v } else { panic!("a number") };
                let on_ground = matches!(o.cells[ground], Cell::Bool(true));
                let mut up = get(o, velocity + 1);
                if on_ground && up < 0.0 {
                    up = 0.0
                }
                let fall = get(o, gravity) * dt;
                up -= fall;
                o.cells[velocity + 1] = Cell::Num(up);
                let mut by = [get(o, push), get(o, push + 1), get(o, push + 2)];
                by[1] += fall * dt * 0.5;
                let d: [f32; 3] = std::array::from_fn(|i| get(o, velocity + i) * dt + by[i]);
                (0..3).for_each(|i| o.cells[push + i] = Cell::Num(0.0));
                if d.iter().all(|d| d.is_finite()) {
                    (0..3).for_each(|i| o.cells[place + i] = Cell::Num(get(o, place + i) + d[i]));
                    self.moves.push((id, d))
                } else {
                    (0..3).for_each(|i| o.cells[velocity + i] = Cell::Num(0.0));
                    o.cells[gravity] = Cell::Num(0.0);
                    let text = format!("{} cannot move, because its velocity or gravity is not a number", o.name);
                    self.messages.push(text)
                }
            }
        }
    }
    fn touch(&mut self) {
        let body = |m: &Self, id: Id| {
            let o = m.obj(id);
            let get = |c: usize| if let Cell::Num(v) = o.cells[c] { v } else { panic!("a number") };
            let (place, size) = (m.role(o.kind, Role::Place)?, m.role(o.kind, Role::Radius)?);
            Some(([get(place), get(place + 1), get(place + 2)], get(size)))
        };
        let mut now = vec![];
        for (k, kind) in self.p.kinds.iter().enumerate() {
            for a in self.acting(k) {
                for (kinds, fun) in &kind.touches {
                    for b in kinds.iter().flat_map(|k| self.acting(*k)) {
                        let (Some((p, r)), Some((q, s))) = (body(self, a), body(self, b)) else { continue };
                        let d = [q[0] - p[0], q[1] - p[1], q[2] - p[2]];
                        let far = s + r;
                        if a != b && r > 0.0 && s > 0.0 && d[0] * d[0] + d[1] * d[1] + d[2] * d[2] <= far * far {
                            now.push((a, b, *fun, k))
                        }
                    }
                }
            }
        }
        let before = std::mem::replace(&mut self.s.touching, now.iter().map(|t| (t.0, t.1)).collect());
        for (a, b, fun, k) in now {
            if !before.contains(&(a, b)) && self.exists(a) && self.exists(b) {
                let name = format!("{}.touch", self.p.kinds[k].name);
                self.step(&name, fun, a, vec![V::Link(b)])
            }
        }
    }
}
/// One field of a part, or three of them.
fn put(part: &mut [Cell], field: usize, v: V) {
    match v {
        V::Num(v) => part[field] = Cell::Num(v),
        V::Bool(v) => part[field] = Cell::Bool(v),
        V::Link(v) => part[field] = Cell::Link(v),
        V::Vec(v) => (0..3).for_each(|i| part[field + i] = Cell::Num(v[i])),
        v => panic!("{v:?}"),
    }
}
enum Why {
    Here(&'static str),
    Deeper(u32, &'static str),
}
fn strength(e: &Effect) -> f32 {
    let a = e.amount.abs();
    if a < 1.0 { 1.0 / a } else { a }
}
