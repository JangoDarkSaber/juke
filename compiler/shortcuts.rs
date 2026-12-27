//! Shortcuts: rewrites of the intermediate form that make a game faster, and that nobody can notice from inside of it.
//!
//! `check` says what a program means, and writes everything down the long way. `c` writes what it is given. What is in
//! between is here, so that each shortcut can be read, tested and left out by itself.
//! They all keep to the same rules, and shortcuts.md says where these come from:
//!
//! 1. A shortcut names what has to be certain, and finds that out from the intermediate form, not from how the text looked.
//! 2. Where something is not certain, the long way stays, and there is a reason that people and tests can read.
//! 3. Whether it is worth it is another question. A wrong answer to that one costs time, but never a result.
//! 4. It is checked by somebody who does not trust it. The model in tests/model runs what comes out of here and looks at
//!    every shortcut whether it leads to the right place, and with `Speed::Check` the compiled code does so too.
use crate::facts;
use crate::ir::*;
use std::collections::BTreeSet;

/// Why a loop over everyone still looks everybody up.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Why {
    /// The name gets another value in the loop, so it can stand for somebody else.
    Renamed,
    /// The loop goes on in a later step. By then somebody can have left, and the others have moved up.
    Waits,
}
/// Why a loop asks everybody one by one.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum OneByOne {
    /// It does not begin with a question, or it also does something for those who do not pass.
    NoQuestion,
    /// The question can fail, or changes something, or asks for what cannot be worked out for many at once.
    Hard,
    /// Something from one turn is still there in the next one, or after the loop.
    Keeps,
    /// What a task remembers is a part of the game's state, also when nobody can see it any more.
    InTask,
    /// Everybody has to be looked up.
    NotByRow,
    /// It is not certain that the list stays as long as it is.
    List,
    /// A turn is there twice then, and this one is too long for that.
    Long,
}
/// What became of one loop over everyone, or over the parts in a list.
#[derive(Clone, PartialEq, Debug)]
pub struct Loop {
    /// As in `Wolf.foe.walk`. A function of a part is there once for each kind of object that has it.
    pub function: String,
    pub line: u32,
    /// In how many places somebody is read by row now, or why nobody is. Nothing for a list.
    pub by_row: Option<Result<usize, Why>>,
    /// Whether many are asked at once, and then whether they are asked again after every turn. Or why not.
    pub at_once: Result<bool, OneByOne>,
    /// Whether these are only asked if they may be near enough, which takes no root.
    pub without_root: bool,
}
impl std::fmt::Display for Loop {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "line {}, {}: this loop over ", self.line, self.function)?;
        match self.by_row {
            None => f.write_str("a list "),
            Some(Ok(n)) => write!(f, "everyone reads by row in {n} place{}, and ", if n == 1 { "" } else { "s" }),
            Some(Err(Why::Renamed)) => {
                f.write_str("everyone looks everybody up, because it gives the name another value, and ")
            }
            Some(Err(Why::Waits)) => {
                f.write_str("everyone looks everybody up, because it goes on in a later step, and ")
            }
        }?;
        f.write_str(match self.at_once {
            Ok(false) => "asks many at once who has a turn",
            Ok(true) => "asks many at once who has a turn, and the rest of them again after every turn",
            Err(OneByOne::NoQuestion) => "gives everybody a turn",
            Err(OneByOne::Hard) => "asks one by one, because the question cannot be worked out for many at once",
            Err(OneByOne::Keeps) => "asks one by one, because something from one turn is needed later",
            Err(OneByOne::InTask) => "asks one by one, because it is in a task",
            Err(OneByOne::NotByRow) => "asks one by one, because everybody has to be looked up",
            Err(OneByOne::List) => "asks one by one, because the list may change its length",
            Err(OneByOne::Long) => "asks one by one, because its turns are too long to be there twice",
        })?;
        f.write_str(if self.without_root { ". Whoever is too far away for certain needs no root" } else { "" })
    }
}
/// Why the objects of a kind have their turns one after the other.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum InTurn {
    /// A turn has to do with somebody else, or with something that shows in which order things happen.
    Others,
    /// It can end in an error, and then only this one turn is put back.
    CanFail,
    /// It does more than working out values and keeping them.
    DoesMore,
}
/// What became of the update of one kind of object.
#[derive(Clone, PartialEq, Debug)]
pub struct Turns {
    pub function: String,
    pub line: u32,
    /// Whether everybody of the kind has this turn at once, or why not.
    pub at_once: Result<(), InTurn>,
}
impl std::fmt::Display for Turns {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let how = match self.at_once {
            Ok(()) => "at once",
            Err(InTurn::Others) => "one after the other, because it has to do with others",
            Err(InTurn::CanFail) => "one after the other, because it can end in an error",
            Err(InTurn::DoesMore) => "one after the other, because it does more than working out values",
        };
        write!(f, "line {}, {}: everybody has this turn {how}", self.line, self.function)
    }
}
/// How many are asked at once, if nobody says otherwise.
pub const MANY: u32 = 32;

/// All of them, one after the other. Asks so many at once, or one by one if that is less than two.
pub fn take(p: &mut Program, many: u32) -> Vec<Loop> {
    take_some(p, many, true)
}
/// The same, to compare: without `guards`, every distance is worked out with its root, also of whoever is too far away for
/// certain.
pub fn take_some(p: &mut Program, many: u32, guards: bool) -> Vec<Loop> {
    p.was = Some(p.id());
    p.at_once = p.kinds.iter().filter_map(|k| k.update).filter(|f| everybody(p, *f).is_ok()).collect();
    let mut all = rows(p);
    if many >= 2 {
        sift(p, many as usize, guards, &mut all)
    }
    all
}

/// **Everybody at once.** An update that only works out values, and keeps them in the object whose turn it is. Then a
/// processor can do several objects with one instruction, and nobody can tell.
///
/// This is the strongest thing that Juke says to a C compiler: no two of these turns touch the same value, so do them in any
/// order. If that were wrong, results would be wrong without a word. So it is said here and nowhere else, and rests on this:
///
/// - The turn has nothing to do with anybody else, and with nothing that shows in which order things happen. The facts say
///   so (`Facts::alone`), and the model holds every single access against that (`InTurn::Others`).
/// - It cannot fail. So no turn ever has to be put back, and nobody has to know which one it was (`InTurn::CanFail`).
/// - It consists of nothing but values that are worked out, chosen and kept. Everything else would need a jump, or a place
///   to come back to (`InTurn::DoesMore`).
/// - No two fields share their memory: each field of a kind has an array of its own. The runtime sees to that, in `make_room`.
fn everybody(p: &Program, f: usize) -> Result<(), InTurn> {
    fn is_simple(b: &[Stmt]) -> bool {
        b.iter().all(|s| match &s.kind {
            St::Let(..) | St::Set(..) | St::SetVec(..) => true,
            St::If(_, yes, no) => is_simple(yes) && is_simple(no),
            St::Return(_) | St::Call(..) | St::Do(_) | St::Wait(_) | St::Slide { .. } | St::Needs(..) => false,
            St::While(..) | St::Count { .. } | St::Each { .. } | St::Items { .. } | St::All { .. } => false,
            St::Find { .. } | St::Look(..) | St::SetItem(..) | St::SetItemVec(..) | St::PutItem { .. } => false,
            St::Sift { .. } | St::Break | St::Continue | St::Make { .. } => false,
        })
    }
    let (does, body) = (&p.funs[f].facts, &p.funs[f].body);
    match () {
        () if !does.alone => Err(InTurn::Others),
        () if does.can_fail => Err(InTurn::CanFail),
        () if !is_simple(body) => Err(InTurn::DoesMore),
        () => Ok(()),
    }
}
/// Which kinds have their turns at once, and why the others do not.
pub fn updates(p: &Program) -> Vec<Turns> {
    let one = |f: usize| Turns { function: p.funs[f].name.clone(), line: p.funs[f].line, at_once: everybody(p, f) };
    p.kinds.iter().filter_map(|k| k.update).map(one).collect()
}

/// **Reading by row.** A loop over `all(Foe)` knows the row that it is at, so `foe.place` does not have to find out where
/// `foe` leads to.
///
/// For that, one thing has to be certain: from the beginning of a turn to its end, the name leads to the object in this
/// row. That is so,
///
/// - because the loop has made the link from this very row,
/// - because the name keeps it: no statement in the loop gives it another value (`Why::Renamed`),
/// - because the row keeps the object for as long as a step lasts. `destroy` only takes a note until the step is over, `make`
///   adds rows at the end, the gaps are closed at the end of the tick, and a live edit comes between two ticks. The
///   runtime sees to that,
/// - and because the turn is over before the step is: nothing in the loop waits (`Why::Waits`).
///
/// Everything else can change during a turn, so nothing else is kept. Where the arrays are is asked every time, because
/// `make` can move them, and so is what is in them, because the same object can have other names.
fn rows(p: &mut Program) -> Vec<Loop> {
    let mut out = vec![];
    for f in &mut p.funs {
        rows_in(&mut f.body, &f.name, &mut out)
    }
    out
}
fn rows_in(b: &mut [Stmt], function: &str, out: &mut Vec<Loop>) {
    for s in b {
        if let St::All { item, kinds, body } = &mut s.kind {
            let by_row = if any(body, &|s| s.sets().contains(item)) {
                Err(Why::Renamed)
            } else if any(body, &St::waits) {
                Err(Why::Waits)
            } else {
                let mut n = 0;
                body.ask(&mut |who, has| {
                    let is_item = matches!(who, Who::Link(l) if matches!(**l, Expr::Local(i) if i == *item));
                    // only if everyone in the loop has what is asked for
                    if is_item && !kinds.is_empty() && kinds.iter().all(|k| has(*k)) {
                        *who = Who::Row(*item);
                        n += 1
                    }
                });
                Ok(n)
            };
            out.push(Loop {
                function: function.into(),
                line: s.line,
                by_row: Some(by_row),
                at_once: Err(OneByOne::NoQuestion),
                without_root: false,
            })
        }
        match &mut s.kind {
            St::If(_, a, b) | St::While(a, _, b) => {
                rows_in(a, function, out);
                rows_in(b, function, out)
            }
            St::Count { body, .. } | St::Each { body, .. } | St::All { body, .. } | St::Items { body, .. } => {
                rows_in(body, function, out)
            }
            s => debug_assert!(s.inner().is_empty()),
        }
    }
}

/// **Asking many at once.** Many loops begin with a question that few pass: is it close, can it be seen? Then the question is
/// worked out for many before anybody has a turn, and only those who pass have one, in the same order as before.
///
/// What has to be certain is that the answer in advance is the answer that everybody would get in their turn, and that
/// nobody can notice that it came early:
///
/// - Nothing that the question looks at has changed since. If a turn can do that, those who come after it are asked again.
/// - The question changes nothing, tells nobody, cannot fail and takes no turns of its own (`OneByOne::Hard`). Nothing that
///   it works out is needed later (`OneByOne::Keeps`, `OneByOne::InTask`).
/// - Everybody who is left out has been a turn all the same. If the turns run out on the way, the compiled code goes
///   one by one from there, so that the step stops at the same one.
/// - The loop knows the rows, or the list stays as long as it is (`OneByOne::NotByRow`, `OneByOne::List`). The answer of
///   somebody who is not there does not count.
///
/// Whether it is worth it is up to the compiled code: how many there are, how many of them pass, and how often it has to
/// ask again. For that, the loop is there twice, one by one and many at once, and so is what happens in a turn
/// (`OneByOne::Long`).
fn sift(p: &mut Program, many: usize, guards: bool, out: &mut Vec<Loop>) {
    let mut all = std::mem::take(out).into_iter().peekable();
    for f in 0..p.funs.len() {
        // what is outside of the function's code is all that anybody needs to know about it
        let mut body = std::mem::take(&mut p.funs[f].body);
        let (_, reads) = facts::of_all(p, f, &body, &[]);
        let mut it = Sifter { p, f, many, guards, reads, found: vec![] };
        it.block(&mut body);
        let found = it.found;
        p.funs[f].body = body;
        // the loops over everyone are in here in the same order
        for (found, over_all) in found {
            let known = all.next_if(|l| l.line == found.line && l.function == found.function && over_all);
            out.push(Loop { by_row: known.and_then(|l| l.by_row), ..found })
        }
    }
}
/// A turn that is longer than this is not worth being there twice.
const MOST: usize = 100;
/// So many statements, where a loop counts as ten, and one that asks many at once as two loops.
fn how_long(b: &[Stmt]) -> usize {
    let one = |s: &Stmt| {
        let inside = s.kind.inner().into_iter().map(how_long).sum::<usize>();
        match s.kind {
            St::Sift { .. } => 2 * inside,
            St::If(..) => 1 + inside,
            _ if s.kind.inner().is_empty() => 1,
            _ => 10 + inside,
        }
    };
    b.iter().map(one).sum()
}
struct Sifter<'a> {
    p: &'a Program,
    f: usize,
    many: usize,
    guards: bool,
    /// How often each local is read in the whole function.
    reads: std::collections::BTreeMap<usize, usize>,
    /// What became of each loop, and whether it goes over everyone.
    found: Vec<(Loop, bool)>,
}
impl Sifter<'_> {
    fn block(&mut self, b: &mut [Stmt]) {
        for s in b {
            let over_all = matches!(s.kind, St::All { .. });
            let how = match &s.kind {
                St::All { .. } | St::Items { .. } => Some(self.loops(s)),
                // only a loop that goes through a list is worth a word
                St::Count { .. } => self.whole_list(&s.kind).map(|_| self.loops(s)),
                _ => None,
            };
            let at = self.found.len();
            if let Some(at_once) = how {
                let function = self.p.funs[self.f].name.clone();
                self.found.push((Loop { function, line: s.line, by_row: None, at_once, without_root: false }, over_all))
            }
            match &mut s.kind {
                St::If(_, a, b) | St::While(a, _, b) => {
                    self.block(a);
                    self.block(b)
                }
                St::Count { body, .. } | St::Each { body, .. } | St::All { body, .. } | St::Items { body, .. } => {
                    self.block(body)
                }
                s => debug_assert!(s.inner().is_empty()),
            }
            if let Some(Ok(again)) = how {
                let (before, question, turn) = s.kind.question().expect("a loop that can ask");
                if how_long(turn) > MOST {
                    self.found[at].0.at_once = Err(OneByOne::Long);
                    continue;
                }
                let near = if self.guards { without_root(self.p, self.f, before, question) } else { None };
                self.found[at].0.without_root = near.is_some();
                let (line, quick) = (s.line, near.or_else(|| first_half(self.p, before, question)));
                let each = std::mem::replace(s, Stmt { line, kind: St::Break });
                s.kind = St::Sift { many: self.many, again, quick, each: Box::new(each) }
            }
        }
    }
    /// For `for each i in 0 to sprites.count - 1`: the list, and the local for the number.
    fn whole_list<'s>(&self, s: &'s St) -> Option<(&'s Place, usize)> {
        let St::Count { from: Expr::Num(from), to: Expr::Bin(Op::Sub, all, one), state, .. } = s else { return None };
        let (Expr::Length(list), Expr::Num(1.0)) = (&**all, &**one) else { return None };
        let whole = *from >= 0.0 && *from < 1e6 && from.fract() == 0.0;
        let is_mine = matches!(list.who, Who::Me)
            && matches!(self.p.kinds[list.at[0].0].columns[list.at[0].1].store, Store::Parts(_) | Store::Nums);
        (whole && is_mine).then_some((list, state[0]))
    }
    /// The locals that are read in here before they get a value in here. `own` are those that have one.
    fn from_outside(&self, b: &[Stmt], and: Option<&Expr>, own: &mut BTreeSet<usize>, outside: &mut BTreeSet<usize>) {
        let reads = |code: &[Stmt], and: &[&Expr]| facts::of_all(self.p, self.f, code, and).1.into_keys();
        for s in b {
            if let St::If(x, yes, no) = &s.kind {
                outside.extend(reads(&[], &[x]).filter(|l| !own.contains(l)));
                // what only one side sets may still have the value that it had before
                self.from_outside(yes, None, &mut own.clone(), outside);
                self.from_outside(no, None, &mut own.clone(), outside)
            } else {
                outside.extend(reads(std::slice::from_ref(s), &[]).filter(|l| !own.contains(l)));
                own.extend(s.kind.sets())
            }
        }
        outside.extend(and.into_iter().flat_map(|x| reads(&[], &[x])).filter(|l| !own.contains(l)))
    }
    /// Whether this loop can ask many at once, and whether it has to ask again after every turn.
    fn loops(&self, s: &Stmt) -> Result<bool, OneByOne> {
        let (p, f) = (self.p, self.f);
        let Some((before, question, turn)) = s.kind.question() else { return Err(OneByOne::NoQuestion) };
        if p.funs[f].is_task {
            return Err(OneByOne::InTask);
        }
        // what the loop is at, by the local for it, and by other names that it gets on the way
        let (item, body) = match &s.kind {
            St::All { item, body, .. } | St::Items { item, body, .. } => (item, body),
            St::Count { state, body, .. } => (&state[0], body),
            _ => return Err(OneByOne::NoQuestion),
        };
        let mut can = Can { p, item: *item, list: None, places: BTreeSet::new() };
        match &s.kind {
            // the loop before this one has made sure of the rows
            St::All { .. } if any(body, &|s| s.sets().contains(item) || s.waits()) => return Err(OneByOne::NotByRow),
            St::Items { list, .. } if matches!(list.who, Who::Me) => {
                can.list = Some(list);
                can.places.insert(*item);
            }
            St::Items { .. } => return Err(OneByOne::Hard),
            St::Count { .. } => {
                let (list, i) = self.whole_list(&s.kind).expect("only those are asked");
                if facts::of(p, f, body).reshapes.contains(&list.at[0]) || any(body, &|s| s.sets().contains(&i)) {
                    return Err(OneByOne::List);
                }
                can.list = Some(list)
            }
            _ => {}
        }
        // what it works out before it asks, and which of the locals in there come from outside
        if !before.iter().all(|s| can.statement(&s.kind)) || !can.expression(question) {
            return Err(OneByOne::Hard);
        }
        let (mut own, mut outside) = (BTreeSet::from([*item]), BTreeSet::new());
        self.from_outside(before, Some(question), &mut own, &mut outside);
        // the question must not fail, change anything or take a turn. The tables above say so already
        let (first, _) = facts::of_all(p, f, before, &[question]);
        debug_assert!(first.changes.is_empty() && first.makes.is_empty() && !first.ends);
        // whatever it works out has to be over with the turn
        let (_, inside) = facts::of_all(p, f, body, &[]);
        let is_kept = |l: &usize| outside.contains(l) || self.reads.get(l) != inside.get(l);
        if set_by(before).iter().any(is_kept) {
            return Err(OneByOne::Keeps);
        }
        let does = facts::of(p, f, turn);
        let other_answers = !does.changes.is_disjoint(&first.reads);
        let other_locals = !set_by(turn).is_disjoint(&outside);
        let other_length = can.list.is_some_and(|l| does.reshapes.contains(&l.at[0]));
        Ok(other_answers || other_locals || other_length)
    }
}
/// What a turn needs of what comes before the question, if it is known already that it passes.
pub fn needed<'a>(p: &Program, function: usize, before: &'a [Stmt], turn: &[Stmt]) -> Vec<&'a Stmt> {
    needed_for(p, function, before, facts::of_all(p, function, turn, &[]).1.into_keys().collect())
}
/// The statements in here that somebody needs who reads these locals.
fn needed_for<'a>(p: &Program, function: usize, code: &'a [Stmt], mut wanted: BTreeSet<usize>) -> Vec<&'a Stmt> {
    let mut out = vec![];
    for s in code.iter().rev() {
        if !set_by(std::slice::from_ref(s)).is_disjoint(&wanted) {
            wanted.extend(facts::of_all(p, function, std::slice::from_ref(s), &[]).1.into_keys());
            out.push(s)
        }
    }
    out.reverse();
    out
}
/// The first half of a question, with what comes before it, if only the second half is much work, as in
/// `on and far() < room`. Whoever does not pass the first half does not pass.
fn first_half(p: &Program, before: &[Stmt], question: &Expr) -> Option<Quick> {
    let (before, half) = match question {
        Expr::And(x, _) if is_work(x) => return first_half(p, before, x),
        Expr::And(x, y) if is_work(y) => (before, &**x),
        // the second half takes steps of its own, and only if the first one holds
        Expr::Local(both) => match before.split_last()? {
            (Stmt { kind: St::If(Expr::Local(i), steps, no), .. }, before)
                if i == both && no.is_empty() && works(p, steps) > 0 =>
            {
                (before, question)
            }
            _ => return None,
        },
        _ => return None,
    };
    // that it is somebody else is true of nearly everybody, so it saves nothing to ask for that first
    let is_other = matches!(half, Expr::Not(x) if matches!(**x, Expr::Same(Ty::Link, ..)));
    (!is_other && works(p, before) == 0).then(|| Quick {
        before: before.to_vec(),
        question: half.clone(),
        nearly: false,
    })
}
/// **Without the root.** Many questions are about a distance, as in `gap.length() < room`, and nearly everybody is too far
/// away. That can be seen from the square of the distance already. The root is only needed for those who may be near.
///
/// So this is the same question with `Expr::Near` wherever a length has to be less than something, or not more, if nothing
/// else in it is much work. Whoever passes the question passes this one, and `v_near` in the runtime sees to that. The other
/// way around it is not certain: a length that is a little less can still be rounded up. So whoever passes this one is asked
/// the question itself, in their turn, and only that counts.
fn without_root(p: &Program, f: usize, before: &[Stmt], question: &Expr) -> Option<Quick> {
    let (near, true) = nearly(p, f, before, question)? else { return None };
    // the length can have been worked out before, and then nobody needs that any more, or it is needed all the same
    let needs = |x: &Expr| -> Vec<Stmt> {
        let wanted = facts::of_all(p, f, &[], &[x]).1.into_keys().collect();
        needed_for(p, f, before, wanted).into_iter().cloned().collect()
    };
    let (all, before) = (needs(question), needs(&near));
    let is_less = works(p, &before) + work(&near) < works(p, &all) + work(question);
    is_less.then_some(Quick { before, question: near, nearly: true })
}
/// The question without these roots, and whether there was one. Nothing if there is other work in it.
fn nearly(p: &Program, f: usize, before: &[Stmt], x: &Expr) -> Option<(Expr, bool)> {
    match x {
        Expr::And(x, y) => {
            let ((x, a), (y, b)) = (nearly(p, f, before, x)?, nearly(p, f, before, y)?);
            Some((Expr::And(Box::new(x), Box::new(y)), a || b))
        }
        Expr::Bin(op @ (Op::Lt | Op::Le), far, than) | Expr::Bin(op @ (Op::Gt | Op::Ge), than, far)
            if let Some(gap) = whose_length(p, f, before, far) =>
        {
            let op = if matches!(op, Op::Lt | Op::Gt) { Op::Lt } else { Op::Le };
            Some((Expr::Near(op, Box::new(gap.clone()), than.clone()), true))
        }
        x => (!is_work(x)).then(|| (x.clone(), false)),
    }
}
/// What this is the length of, if it is one. It can have got a name before, if whatever it was worked out from is still the
/// same.
fn whose_length<'a>(p: &Program, f: usize, before: &'a [Stmt], x: &'a Expr) -> Option<&'a Expr> {
    match x {
        Expr::Far(gap) => Some(gap),
        Expr::Local(i) => {
            let at = before.iter().rposition(|s| set_by(std::slice::from_ref(s)).contains(i))?;
            let St::Let(_, Expr::Far(gap)) = &before[at].kind else { return None };
            let since = set_by(&before[at + 1..]);
            let parts = facts::of_all(p, f, &[], &[gap]).1;
            parts.keys().all(|l| !since.contains(l)).then_some(&**gap)
        }
        _ => None,
    }
}
/// How many roots and divisions this takes. Compared to them, nothing else that can be asked is much work.
fn work(x: &Expr) -> usize {
    use Expr::*;
    let all = |all: &[Expr]| all.iter().map(work).sum();
    match x {
        Far(x) | Normalized(x) => 1 + work(x),
        Bin(Op::Div, x, y) | VecBin(Op::Div, x, y) | Scale(Op::Div, x, y) => 1 + work(x) + work(y),
        Vec(v) | Lerp(v) | LerpVec(v) => all(&v[..]),
        Axis(x, _) | Not(x) | Neg(x) | NegVec(x) | IsZero(x) => work(x),
        Bin(_, x, y) | VecBin(_, x, y) | Scale(_, x, y) | Same(_, x, y) => work(x) + work(y),
        And(x, y) | Or(x, y) | Min(x, y) | Max(x, y) | Near(_, x, y) => work(x) + work(y),
        _ => 0,
    }
}
fn is_work(x: &Expr) -> bool {
    work(x) > 0
}
/// The same for whole statements. A function counts once, however often it is called.
fn works(p: &Program, b: &[Stmt]) -> usize {
    fn go(p: &Program, b: &[Stmt], seen: &mut BTreeSet<usize>) -> usize {
        let mut n = 0;
        for s in b {
            n += match &s.kind {
                St::Let(_, x) | St::Return(Some(x)) | St::If(x, ..) => work(x),
                St::Call(_, c) => {
                    c.funs.iter().map(|f| if seen.insert(f.1) { go(p, &p.funs[f.1].body, seen) } else { 0 }).sum()
                }
                _ => 0,
            };
            n += s.kind.inner().into_iter().map(|b| go(p, b, seen)).sum::<usize>()
        }
        n
    }
    go(p, b, &mut BTreeSet::new())
}
/// What can be worked out for many at once, without anybody noticing.
struct Can<'a> {
    p: &'a Program,
    /// The local for whoever or whatever the loop is at.
    item: usize,
    /// The list that it goes through, and the locals that say where in that list it is.
    list: Option<&'a Place>,
    places: BTreeSet<usize>,
}
impl Can<'_> {
    fn statement(&mut self, s: &St) -> bool {
        let is_list = |l: &Place| self.list.is_some_and(|m| matches!(l.who, Who::Me) && l.at == m.at);
        match s {
            St::Let(to, Expr::Local(from)) if self.places.contains(from) => {
                self.places.insert(*to);
                true
            }
            St::Let(_, x) => self.expression(x),
            // the loop goes from the first to the last one in the list, so it is there
            St::Find { into, list, index: Expr::Local(i) } if is_list(list) && *i == self.item => {
                self.places.insert(*into);
                true
            }
            St::Look(_, Item { list, at, field: _ }) => {
                is_list(list) && matches!(at, Expr::Local(i) if self.places.contains(i))
            }
            // a function that only looks at its own object and works something out
            St::Call(Some(_), Call { who, funs, args }) => {
                self.somebody(who)
                    && args.iter().all(|x| self.expression(x))
                    && funs.iter().all(|f| {
                        let does = &self.p.funs[f.1].facts;
                        !does.can_fail && does.alone && does.changes.is_empty() && does.makes.is_empty() && !does.ends
                    })
            }
            // both sides are worked out, and then one of the two is taken
            St::If(x, yes, no) => {
                self.expression(x)
                    && yes.iter().all(|s| self.statement(&s.kind))
                    && no.iter().all(|s| self.statement(&s.kind))
            }
            St::Call(None, _) | St::Find { .. } | St::Set(..) | St::SetVec(..) | St::Return(_) => false,
            St::Do(_) | St::Wait(_) | St::Slide { .. } | St::Needs(..) | St::While(..) | St::Count { .. } => false,
            St::Each { .. } | St::Items { .. } | St::All { .. } | St::Sift { .. } => false,
            St::SetItem(..) | St::SetItemVec(..) | St::PutItem { .. } | St::Break | St::Continue => false,
            St::Make { .. } => false,
        }
    }
    /// The object itself, and everybody whose row is known.
    fn somebody(&self, who: &Who) -> bool {
        match who {
            Who::Me | Who::Row(_) => true,
            Who::Link(_) => false,
        }
    }
    fn expression(&self, x: &Expr) -> bool {
        use Expr::*;
        let is = |x: &Expr| self.expression(x);
        match x {
            Num(_) | Bool(_) | Dt => true,
            // the link to somebody is not at hand before the turn
            Local(i) => *i != self.item || self.list.is_some(),
            Get(p) | GetVec(p) | Finished(p) => self.somebody(&p.who),
            Vec(all) | Lerp(all) | LerpVec(all) => all.iter().all(is),
            Axis(x, _) | Not(x) | Neg(x) | NegVec(x) | IsZero(x) | Normalized(x) | Far(x) => is(x),
            Bin(_, x, y)
            | VecBin(_, x, y)
            | Scale(_, x, y)
            | And(x, y)
            | Or(x, y)
            | Min(x, y)
            | Max(x, y)
            | Near(_, x, y) => is(x) && is(y),
            // `other != self` is about rows
            Same(Ty::Link, x, y) => self.is_me(x, y),
            Same(Ty::Text, ..) => false,
            Same(_, x, y) => is(x) && is(y),
            // these are texts and links, or the runtime has to be asked
            Text(_) | Nobody | Me | Exists(..) | Within(..) | IsOn(_) | Length(_) | HowMany(_) | Has(..)
            | Amount(_) => false,
        }
    }
    fn is_me(&self, x: &Expr, y: &Expr) -> bool {
        let is_item = |x: &Expr| self.list.is_none() && matches!(x, Expr::Local(i) if *i == self.item);
        matches!(x, Expr::Me) && is_item(y) || matches!(y, Expr::Me) && is_item(x)
    }
}

/// Is shown everybody who is asked for something, and can find out whether an object of a kind has it.
type Asked<'a> = dyn FnMut(&mut Who, &dyn Fn(usize) -> bool) + 'a;
/// Goes through everything in here that is asked of an object, however deep inside.
trait Ask {
    fn ask(&mut self, f: &mut Asked);
}
fn each<const N: usize>(all: [&mut dyn Ask; N], f: &mut Asked) {
    all.into_iter().for_each(|x| x.ask(f))
}
impl<T: Ask> Ask for [T] {
    fn ask(&mut self, f: &mut Asked) {
        self.iter_mut().for_each(|x| x.ask(f))
    }
}
impl<T: Ask> Ask for Vec<T> {
    fn ask(&mut self, f: &mut Asked) {
        self[..].ask(f)
    }
}
impl<T: Ask> Ask for Option<T> {
    fn ask(&mut self, f: &mut Asked) {
        self.iter_mut().for_each(|x| x.ask(f))
    }
}
fn ask_who(who: &mut Who, has: &dyn Fn(usize) -> bool, f: &mut Asked) {
    // to get to somebody, somebody else may have to be asked
    if let Who::Link(l) = who {
        l.ask(f)
    }
    f(who, has)
}
impl Ask for Place {
    fn ask(&mut self, f: &mut Asked) {
        ask_who(&mut self.who, &|k| self.at.iter().any(|a| a.0 == k), f)
    }
}
impl Ask for Item {
    fn ask(&mut self, f: &mut Asked) {
        each([&mut self.list, &mut self.at], f)
    }
}
impl Ask for Stmt {
    fn ask(&mut self, f: &mut Asked) {
        match &mut self.kind {
            St::Let(_, x) | St::Wait(x) | St::Needs(x, _) => x.ask(f),
            St::Set(p, x) | St::SetVec(p, x) => each([p, x], f),
            St::If(x, a, b) | St::While(a, x, b) => each([x, a, b], f),
            St::Return(x) => x.ask(f),
            St::Call(_, c) => {
                ask_who(&mut c.who, &|k| c.funs.iter().any(|f| f.0 == Some(k)), f);
                c.args.ask(f)
            }
            St::Do(a) => a.ask(f),
            St::Sift { quick, each, .. } => {
                if let Some(q) = quick {
                    q.before.ask(f);
                    q.question.ask(f)
                }
                each.ask(f)
            }
            St::Slide { distance, time, .. } => each([distance, time], f),
            St::Count { from, to, body, .. } => each([from, to, body], f),
            St::Each { list, body, .. } | St::Items { list, body, .. } => each([list, body], f),
            St::All { body, .. } => body.ask(f),
            St::Find { list, index, .. } => each([list, index], f),
            St::Look(_, i) => i.ask(f),
            St::SetItem(i, x) | St::SetItemVec(i, x) => each([i, x], f),
            St::PutItem { list, at, values } => {
                each([list, at], f);
                values.iter_mut().for_each(|v| v.2.ask(f))
            }
            St::Make { given, .. } => given.iter_mut().for_each(|g| g.2.ask(f)),
            St::Break | St::Continue => {}
        }
    }
}
impl Ask for Act {
    fn ask(&mut self, f: &mut Asked) {
        match self {
            Act::Restart(p) | Act::Clear(p) | Act::Hold(p) | Act::Empty(p) => p.ask(f),
            Act::Countdown(p, x) | Act::HoldBoost(p, _, x) | Act::Run(p, x) => each([p, x], f),
            Act::Add(p, x) | Act::Remove(p, x) | Act::Resize(p, x) => each([p, x], f),
            Act::AddBoost(p, _, x, y) => each([p, x, y], f),
            Act::Say(x) | Act::Destroy(x) | Act::Cue(x) => x.ask(f),
            Act::Start(who, to, args) => {
                ask_who(who, &|k| to.iter().any(|t| t.0 == k), f);
                args.ask(f)
            }
            Act::Stop(who, to) => ask_who(who, &|k| to.iter().any(|t| t.0 == k), f),
        }
    }
}
impl Ask for Expr {
    fn ask(&mut self, f: &mut Asked) {
        use Expr::*;
        match self {
            Num(_) | Bool(_) | Text(_) | Nobody | Me | Dt | Local(_) | HowMany(_) => {}
            Get(p) | GetVec(p) | Finished(p) | IsOn(p) | Length(p) | Amount(p) => p.ask(f),
            Within(p, x) | Has(p, x) => each([p, &mut **x], f),
            Vec(all) | Lerp(all) | LerpVec(all) => all.ask(f),
            Axis(x, _) | Not(x) | Neg(x) | NegVec(x) | IsZero(x) | Normalized(x) | Far(x) | Exists(x, _) => x.ask(f),
            Bin(_, x, y) | VecBin(_, x, y) | Scale(_, x, y) | Same(_, x, y) => each([&mut **x, &mut **y], f),
            And(x, y) | Or(x, y) | Min(x, y) | Max(x, y) | Near(_, x, y) => each([&mut **x, &mut **y], f),
        }
    }
}
