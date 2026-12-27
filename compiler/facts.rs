//! Facts: what the compiler is certain about before it writes any C. What a function reads and changes, whether it can fail,
//! whether it has to do with anybody else. Whoever leaves work out because it cannot be needed goes by these.
//!
//! They are found here and nowhere else, and only from the intermediate form. A fact may say too much, and never too little:
//! `ir::Facts` says why.
//!
//! **What is new in the form cannot be forgotten here.**
//!
//! 1. The tables below name every statement, act and expression that there is, and everything that is in it. What is new
//!    does not compile until it is in there.
//! 2. It has to answer the three questions in `Does`. There is no way to leave one out.
//! 3. If nobody can say what it does, `Finder::anything` is the answer. Then every shortcut stays away from it.
//! 4. The model in tests/model holds all that it does against the facts while it plays, and tests/facts.rs fails if there is
//!    something in the form that no test has played.
use crate::ir::*;
use std::collections::{BTreeMap, BTreeSet};

/// The questions that everything in the form has to answer, next to what it reads and what it changes.
struct Does {
    /// Can it end the step with an error? Or is there something that only happens once the step is over, so that every
    /// object needs a step of its own?
    fail: bool,
    /// Has it to do with anyone but the object whose turn it is? Or with anything that shows in which order objects had
    /// their turns, such as a message?
    others: bool,
    /// Can it end the task that is running?
    end: bool,
}
/// A time that is written down can be seen to be short enough. Every other one is looked at while the game runs.
fn can_be_too_long(time: &Expr) -> bool {
    !matches!(time, Expr::Num(v) if *v < 1e6)
}
impl St {
    fn does(&self) -> Does {
        match self {
            St::Let(..) | St::Set(..) | St::SetVec(..) | St::If(..) | St::Return(_) | St::Break | St::Continue => {
                Does { fail: false, others: false, end: false }
            }
            // that is up to whoever is called, to the act, and to the loop
            St::Call(..) | St::Do(_) | St::Sift { .. } => Does { fail: false, others: false, end: false },
            St::Wait(time) => Does { fail: can_be_too_long(time), others: false, end: false },
            // every loop can run too long. `needs` looks at somebody else, but only a task has it, and tasks have their
            // turns one by one
            St::While(..) | St::Count { .. } | St::Slide { .. } | St::Needs(..) => {
                Does { fail: true, others: false, end: false }
            }
            St::Each { .. } | St::All { .. } | St::Items { .. } => Does { fail: true, others: true, end: false },
            // there may be no such item, or no room for one more
            St::Find { .. } | St::PutItem { at: None, .. } => Does { fail: true, others: true, end: false },
            St::Look(..) | St::SetItem(..) | St::SetItemVec(..) | St::PutItem { at: Some(_), .. } => {
                Does { fail: true, others: false, end: false }
            }
            St::Make { .. } => Does { fail: true, others: true, end: false },
        }
    }
}
impl Act {
    fn does(&self) -> Does {
        match self {
            Act::Restart(_) | Act::Clear(_) | Act::Run(..) => Does { fail: false, others: false, end: false },
            Act::Countdown(_, time) => Does { fail: can_be_too_long(time), others: false, end: false },
            Act::AddBoost(_, _, _, time) => Does { fail: can_be_too_long(time), others: true, end: false },
            Act::HoldBoost(..) | Act::Hold(_) | Act::Say(_) | Act::Cue(_) | Act::Remove(..) | Act::Empty(_) => {
                Does { fail: false, others: true, end: false }
            }
            // there can be too many tasks
            Act::Start(..) | Act::Stop(..) => Does { fail: true, others: true, end: true },
            // whoever is destroyed leaves when the step is over, and no task ends before that
            Act::Destroy(_) => Does { fail: true, others: true, end: false },
            // a list can only be so long
            Act::Add(..) | Act::Resize(..) => Does { fail: true, others: true, end: false },
        }
    }
}
impl Expr {
    fn does(&self) -> Does {
        use Expr::*;
        match self {
            Num(_) | Bool(_) | Text(_) | Nobody | Me | Dt | Local(_) => Does { fail: false, others: false, end: false },
            Get(_) | GetVec(_) | Within(..) | Finished(_) => Does { fail: false, others: false, end: false },
            Vec(_) | Axis(..) | Bin(..) | VecBin(..) | Scale(..) | Same(..) | And(..) | Or(..) | Not(_) | Neg(_)
            | NegVec(_) | Min(..) | Max(..) | Lerp(_) | LerpVec(_) | IsZero(_) | Normalized(_) | Far(_) | Near(..) => {
                Does { fail: false, others: false, end: false }
            }
            // these ask the world, and not only an object
            Exists(..) | IsOn(_) | Amount(_) | Length(_) | HowMany(_) | Has(..) => {
                Does { fail: false, others: true, end: false }
            }
        }
    }
}

/// Goes through some code and writes down what it does.
struct Finder<'a> {
    p: &'a Program,
    /// The kind of the object whose turn it is.
    me: Option<usize>,
    found: Facts,
    /// The functions that it calls, and the tasks that it starts.
    calls: Funs,
    starts: Funs,
    /// How often it reads each local.
    locals: BTreeMap<usize, usize>,
}
type Funs = BTreeSet<usize>;
impl Finder<'_> {
    fn new(p: &Program, f: usize) -> Finder<'_> {
        let (calls, starts, locals) = Default::default();
        Finder { p, me: p.funs[f].kind, found: none(), calls, starts, locals }
    }
    fn note(&mut self, Does { fail, others, end }: Does) {
        self.found.can_fail |= fail;
        self.found.alone &= !others;
        self.found.ends |= end
    }
    /// A place counts as a whole, whichever of its three numbers is meant. And whoever asks for something in a part of the
    /// library, such as a Body, uses that part. It goes by its first column.
    fn uses(&mut self, kind: usize, column: usize) {
        let columns = &self.p.kinds[kind].columns;
        let part = match columns[column].role {
            Role::Own => None,
            Role::Velocity | Role::Gravity | Role::Ground | Role::Push | Role::Moves | Role::Place | Role::Radius => {
                Some(Role::Velocity)
            }
            Role::Direction | Role::Jump | Role::Dash => Some(Role::Direction),
        };
        let part = part.and_then(|r| columns.iter().position(|c| c.role == r));
        let vector = self.p.vectors.range(..=(kind, column)).next_back().filter(|v| v.0 == kind && column < v.1 + 3);
        let whole = vector.map_or(column..column + 1, |v| v.1..v.1 + 3);
        self.found.uses.extend(whole.chain(part).map(|c| (kind, c)))
    }
    /// For something that nobody can say anything about: it can do whatever there is to do, short of calling one of the
    /// game's own functions.
    fn anything(&mut self) {
        // every fact has a name here as well. The last three are not about one operation
        let found = &mut self.found;
        let Facts {
            uses,
            changes,
            can_fail,
            ends,
            alone,
            makes,
            reshapes,
            reads,
            reaches: _,
            undo: _,
            calls_itself: _,
        } = found;
        for (k, kind) in self.p.kinds.iter().enumerate() {
            makes.insert(k);
            uses.insert((k, ANY));
            for (c, column) in kind.columns.iter().enumerate() {
                uses.insert((k, c));
                reads.insert((k, c));
                changes.insert((k, c));
                if let Store::Nums | Store::Vecs | Store::Links | Store::Parts(_) = column.store {
                    reshapes.insert((k, c));
                }
            }
        }
        (*can_fail, *ends, *alone) = (true, true, false)
    }
    fn everyone(&mut self, kinds: &[usize]) {
        self.found.uses.extend(kinds.iter().map(|k| (*k, ANY)))
    }
    fn who(&mut self, who: &Who) {
        match who {
            Who::Me => {}
            Who::Link(x) => {
                self.expr(x);
                // the checker is certain that somebody is there, and the compiled code looks all the same
                self.note(Does { fail: true, others: true, end: false })
            }
            Who::Row(_) => self.note(Does { fail: false, others: true, end: false }),
        }
    }
    /// Reads so many columns from here on: one, or the three of a place.
    fn reads(&mut self, Place { who, at }: &Place, many: usize) {
        self.who(who);
        let all: Columns = at.iter().flat_map(|(k, c)| (*c..c + many).map(|c| (*k, c))).collect();
        all.iter().for_each(|(k, c)| self.uses(*k, *c));
        self.found.reads.extend(all)
    }
    fn changes(&mut self, to: &Place, many: usize) {
        self.reads(to, many);
        self.found.changes.extend(to.at.iter().flat_map(|(k, c)| (*c..c + many).map(|c| (*k, c))))
    }
    /// The list gets longer or shorter.
    fn reshapes(&mut self, list: &Place) {
        self.changes(list, 1);
        self.found.reshapes.extend(&list.at)
    }
    fn block(&mut self, b: &[Stmt]) {
        b.iter().for_each(|s| self.stmt(&s.kind))
    }
    /// Every field of every statement has a name in here. A `..` would hide what is added to one.
    fn stmt(&mut self, s: &St) {
        self.note(s.does());
        match s {
            St::Let(_, x) | St::Wait(x) | St::Needs(x, _) => self.expr(x),
            St::Set(to, x) => {
                self.changes(to, 1);
                self.expr(x)
            }
            St::SetVec(to, x) => {
                self.changes(to, 3);
                self.expr(x)
            }
            St::If(x, yes, no) => {
                self.expr(x);
                self.block(yes);
                self.block(no)
            }
            St::Return(x) => x.iter().for_each(|x| self.expr(x)),
            St::Call(_, Call { who, funs, args }) => {
                self.who(who);
                args.iter().for_each(|x| self.expr(x));
                self.calls.extend(funs.iter().map(|f| f.1))
            }
            St::Do(a) => self.act(a),
            St::Slide { distance, time, body, state: _ } => {
                self.expr(distance);
                self.expr(time);
                let kind = self.me.expect("somebody whose body this is");
                self.found.uses.insert((kind, *body));
                for (c, column) in self.p.kinds[kind].columns.iter().enumerate() {
                    if matches!(column.role, Role::Push | Role::Moves) {
                        self.changes(&Place { who: Who::Me, at: vec![(kind, c)] }, 1)
                    }
                }
            }
            St::While(before, x, body) => {
                self.block(before);
                self.expr(x);
                self.block(body)
            }
            St::Count { from, to, state: _, body } => {
                self.expr(from);
                self.expr(to);
                self.block(body)
            }
            St::Each { item: _, list, kinds, body } => {
                self.reads(list, 1);
                self.everyone(kinds);
                self.block(body)
            }
            St::Items { item: _, list, body } => {
                self.reads(list, 1);
                self.block(body)
            }
            St::Find { into: _, list, index } => {
                self.reads(list, 1);
                self.expr(index)
            }
            St::Look(_, Item { list, at, field: _ }) => {
                self.reads(list, 1);
                self.expr(at)
            }
            St::SetItem(Item { list, at, field: _ }, x) | St::SetItemVec(Item { list, at, field: _ }, x) => {
                self.changes(list, 1);
                self.expr(at);
                self.expr(x)
            }
            St::PutItem { list, at, values } => {
                match at {
                    Some(at) => {
                        self.changes(list, 1);
                        self.expr(at)
                    }
                    None => self.reshapes(list),
                }
                values.iter().for_each(|(_, _, x)| self.expr(x))
            }
            St::All { item: _, kinds, body } => {
                self.everyone(kinds);
                self.block(body)
            }
            // the quick question asks for nothing that the loop does not ask for
            St::Sift { many: _, again: _, quick: _, each } => self.stmt(&each.kind),
            St::Break | St::Continue => {}
            St::Make { into: _, kind, given } => {
                self.everyone(&[*kind]);
                self.found.makes.insert(*kind);
                for (c, is_vec, x) in given {
                    // nobody has seen the new object, so this uses its fields and changes nothing
                    self.found.uses.extend((0..if *is_vec { 3 } else { 1 }).map(|i| (*kind, c + i)));
                    self.expr(x)
                }
            }
        }
    }
    fn act(&mut self, a: &Act) {
        self.note(a.does());
        match a {
            Act::Restart(to) | Act::Clear(to) | Act::Hold(to) => self.changes(to, 1),
            Act::Countdown(to, x) | Act::HoldBoost(to, _, x) => {
                self.changes(to, 1);
                self.expr(x)
            }
            Act::AddBoost(to, _, by, time) => {
                self.changes(to, 1);
                self.expr(by);
                self.expr(time)
            }
            Act::Run(velocity, x) => {
                self.changes(velocity, 3);
                self.expr(x)
            }
            Act::Say(x) | Act::Cue(x) | Act::Destroy(x) => self.expr(x),
            Act::Start(who, to, args) => {
                self.who(who);
                args.iter().for_each(|x| self.expr(x));
                self.starts.extend(to.iter().map(|(kind, task)| self.p.kinds[*kind].tasks[*task].fun))
            }
            Act::Stop(who, _) => self.who(who),
            Act::Add(list, x) | Act::Remove(list, x) | Act::Resize(list, x) => {
                self.reshapes(list);
                self.expr(x)
            }
            Act::Empty(list) => self.reshapes(list),
        }
    }
    fn expr(&mut self, x: &Expr) {
        use Expr::*;
        self.note(x.does());
        match x {
            Num(_) | Bool(_) | Text(_) | Nobody | Me | Dt => {}
            Local(i) => *self.locals.entry(*i).or_default() += 1,
            Get(p) | Finished(p) | IsOn(p) | Length(p) | Amount(p) => self.reads(p, 1),
            GetVec(p) => self.reads(p, 3),
            Within(p, x) | Has(p, x) => {
                self.reads(p, 1);
                self.expr(x)
            }
            HowMany(kinds) => self.everyone(kinds),
            Vec(all) | Lerp(all) | LerpVec(all) => all.iter().for_each(|x| self.expr(x)),
            Axis(x, _) | Not(x) | Neg(x) | NegVec(x) | IsZero(x) | Normalized(x) | Far(x) | Exists(x, _) => {
                self.expr(x)
            }
            Bin(_, x, y)
            | VecBin(_, x, y)
            | Scale(_, x, y)
            | Same(_, x, y)
            | And(x, y)
            | Or(x, y)
            | Min(x, y)
            | Max(x, y)
            | Near(_, x, y) => {
                self.expr(x);
                self.expr(y)
            }
        }
    }
}

/// **What stays where it is in memory** while something runs. Whoever writes that down as C can ask once where it is, instead
/// of at every access, and the C compiler sees that it is the same for every turn of a loop. If one of these were wrong, a
/// game would read and write memory that is not its own any more, so nobody else decides about it.
impl Facts {
    /// The fields of everybody of this kind. The runtime moves them if it needs more room for somebody new, and otherwise
    /// only between two steps.
    pub fn fields_stay(&self, kind: usize) -> bool {
        !self.makes.contains(&kind)
    }
    /// The items of this list, and how many there are, whoever has it. Changing one of them moves nothing.
    pub fn list_stays(&self, list: &(usize, usize)) -> bool {
        !self.reshapes.contains(list)
    }
}
/// What one loop does, to ask what stays where it is as long as it runs. Nothing if it goes on in a later step: by then,
/// everything can be somewhere else.
pub fn during(p: &Program, function: usize, a_loop: &Stmt) -> Option<Facts> {
    let all = std::slice::from_ref(a_loop);
    (!any(all, &St::waits)).then(|| of(p, function, all))
}

/// What code does that does nothing. Everybody begins with this.
pub fn none() -> Facts {
    Facts {
        uses: Columns::new(),
        changes: Columns::new(),
        reaches: Columns::new(),
        can_fail: false,
        undo: false,
        calls_itself: false,
        ends: false,
        alone: true,
        makes: BTreeSet::new(),
        reshapes: Columns::new(),
        reads: Columns::new(),
    }
}
/// Whoever calls somebody does what that one does. Gives back whether any of it is new.
fn join(to: &mut Facts, called: &Facts) -> bool {
    // every fact has a name here, so that a new one cannot be forgotten. The last two are about one function only
    let Facts { uses, changes, reaches, can_fail, ends, alone, makes, reshapes, reads, undo: _, calls_itself: _ } =
        called;
    let size = |f: &Facts| {
        [&f.uses, &f.changes, &f.reaches, &f.reshapes, &f.reads].map(|c| c.len()).iter().sum::<usize>() + f.makes.len()
    };
    let before = (size(to), to.can_fail, to.ends, to.alone);
    to.uses.extend(uses);
    to.changes.extend(changes);
    to.reaches.extend(reaches);
    to.makes.extend(makes);
    to.reshapes.extend(reshapes);
    to.reads.extend(reads);
    to.can_fail |= can_fail;
    to.ends |= ends;
    to.alone &= alone;
    before != (size(to), to.can_fail, to.ends, to.alone)
}
/// Which functions call themselves, over others or not. This goes from one function to all that it calls, in the order of
/// their numbers, as the checker came to them. If somebody calls one that is still on the way here, that one and everybody
/// after it call themselves. So there is at least one in every circle, and none can go on for ever.
///
/// Not everybody in a circle is found: one that leads back over a function that was finished before is not. That is how
/// calls have always been counted, and it must not change by itself.
fn that_call_themselves(calls: &[Funs]) -> Funs {
    fn go(f: usize, calls: &[Funs], way: &mut Vec<usize>, seen: &mut Funs, out: &mut Funs) {
        way.push(f);
        for g in &calls[f] {
            if let Some(i) = way.iter().position(|w| w == g) {
                out.extend(&way[i..])
            } else if seen.insert(*g) {
                go(*g, calls, way, seen, out)
            }
        }
        way.pop();
    }
    let (mut seen, mut out) = (Funs::new(), Funs::new());
    for f in 0..calls.len() {
        if seen.insert(f) {
            go(f, calls, &mut vec![], &mut seen, &mut out)
        }
    }
    out
}
/// Finds the facts of every function. The checker calls this when everything else is there.
pub fn find(p: &mut Program) {
    let (mut all, mut calls, mut starts) = (vec![], vec![], vec![]);
    for (i, f) in p.funs.iter().enumerate() {
        let mut it = Finder::new(p, i);
        it.block(&f.body);
        // code of a part in a list is told where in the list it is, and works on that
        let in_list = f.params > 0 && f.locals[0].1 == Ty::Count;
        let names_part = p.names_parts.contains(&i);
        it.note(Does { fail: names_part, others: names_part || in_list, end: false });
        all.push(it.found);
        calls.push(it.calls);
        starts.push(it.starts)
    }
    for f in that_call_themselves(&calls) {
        // calls can be inside of each other only so often
        (all[f].calls_itself, all[f].can_fail) = (true, true)
    }
    // goes round until nothing new turns up. Most functions have a higher number than whoever calls them
    let mut again = true;
    while std::mem::take(&mut again) {
        for f in (0..all.len()).rev() {
            for g in calls[f].iter().filter(|g| **g != f) {
                let [f, g] = all.get_disjoint_mut([f, *g]).expect("two functions");
                again |= join(f, g)
            }
            let before = all[f].reaches.len();
            for g in starts[f].iter().chain(&[f]) {
                let more: Vec<_> = all[*g].reaches.union(&all[*g].uses).copied().collect();
                all[f].reaches.extend(more)
            }
            again |= all[f].reaches.len() != before
        }
    }
    // a step that can fail is put back, and so is what it changes in the functions that it gets to
    let steps = p
        .kinds
        .iter()
        .flat_map(|k| k.update.into_iter().chain(k.touches.iter().map(|t| t.1)).chain(k.tasks.iter().map(|t| t.fun)));
    let mut todo: Vec<usize> = steps.filter(|f| all[*f].can_fail).collect();
    while let Some(f) = todo.pop() {
        if !std::mem::replace(&mut all[f].undo, true) {
            todo.extend(&calls[f])
        }
    }
    for (f, facts) in p.funs.iter_mut().zip(all) {
        f.facts = facts
    }
}
/// What some code in this function does, such as a loop. The facts of all functions have to be there already.
pub fn of(p: &Program, function: usize, code: &[Stmt]) -> Facts {
    of_all(p, function, code, &[]).0
}
/// The same, with some questions behind it, and how often each local is read.
pub fn of_all(p: &Program, function: usize, code: &[Stmt], and: &[&Expr]) -> (Facts, BTreeMap<usize, usize>) {
    let mut it = Finder::new(p, function);
    it.block(code);
    and.iter().for_each(|x| it.expr(x));
    for g in &it.calls {
        join(&mut it.found, &p.funs[*g].facts);
    }
    for g in &it.starts {
        it.found.reaches.extend(&p.funs[*g].facts.reaches)
    }
    it.found.reaches.extend(&it.found.uses);
    // these two are about the function as a whole
    let Facts { undo, calls_itself, .. } = p.funs[function].facts;
    (Facts { undo, calls_itself, ..it.found }, it.locals)
}
/// The facts about a function that nobody knows anything about.
pub fn anything(p: &Program) -> Facts {
    let (calls, starts, locals) = Default::default();
    let mut it = Finder { p, me: None, found: none(), calls, starts, locals };
    it.anything();
    // an edit has to leave all of it alone, and a step that fails has to put all of it back
    Facts { reaches: it.found.uses.clone(), undo: true, ..it.found }
}
/// Takes every function for one that nobody knows anything about. The game goes the same way, only slower.
pub fn forget(p: &mut Program) {
    p.was = Some(p.id());
    let all = anything(p);
    for f in &mut p.funs {
        f.facts = Facts { calls_itself: f.facts.calls_itself, ..all.clone() }
    }
}
