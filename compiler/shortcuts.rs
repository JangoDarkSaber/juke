//! Shortcuts: rewrites of the intermediate form that make a game faster, and that nobody can notice from inside of it.
//!
//! `check` says what a program means, and writes everything down the long way. `c` writes what it is given. What is in
//! between is here, so that each shortcut can be read, tested and left out by itself. (Some older ones are still in `c`.)
//! They all keep to the same rules, and shortcuts.md says where these come from:
//!
//! 1. A shortcut names what has to be certain, and finds that out from the intermediate form, not from how the text looked.
//! 2. Where something is not certain, the long way stays, and there is a reason that people and tests can read.
//! 3. Whether it is worth it is another question. A wrong answer to that one costs time, but never a result.
//! 4. It is checked by somebody who does not trust it. The model in tests/model runs what comes out of here and looks at
//!    every shortcut whether it leads to the right place, and with `Speed::Check` the compiled code does so too.
use crate::ir::*;

/// Why a loop over everyone still looks everybody up.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Why {
    /// The name gets another value in the loop, so it can stand for somebody else.
    Renamed,
    /// The loop goes on in a later step. By then somebody can have left, and the others have moved up.
    Waits,
}
/// What became of one loop over everyone.
#[derive(Clone, PartialEq, Debug)]
pub struct Loop {
    /// As in `Wolf.foe.walk`. A function of a part is there once for each kind of object that has it.
    pub function: String,
    pub line: u32,
    /// In how many places somebody is read by row now, or why nobody is.
    pub by_row: Result<usize, Why>,
}
impl std::fmt::Display for Loop {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "line {}, {}: this loop over everyone ", self.line, self.function)?;
        match self.by_row {
            Ok(n) => write!(f, "reads by row in {n} place{}", if n == 1 { "" } else { "s" }),
            Err(Why::Renamed) => f.write_str("looks everybody up, because it gives the name another value"),
            Err(Why::Waits) => f.write_str("looks everybody up, because it goes on in a later step"),
        }
    }
}

/// All of them, one after the other.
pub fn take(p: &mut Program) -> Vec<Loop> {
    p.was = Some(p.id());
    rows(p)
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
            out.push(Loop { function: function.into(), line: s.line, by_row })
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
            And(x, y) | Or(x, y) | Min(x, y) | Max(x, y) => each([&mut **x, &mut **y], f),
        }
    }
}
