//! Parts that no object has. A file can have more of them than a game uses, and they are checked all the same.
//!
//! **If there is one, every part becomes a kind of its own as well,** as if it were an object. The code of a part that nobody
//! has is checked there, and wherever it speaks of another part, that means the one that is a kind of its own. So this
//! does not depend on what the objects of a game are like, and a part that nobody uses cannot get in the way of a game.
//!
//! **Nothing of that is left in the program.** Code that belongs to an object can have a link to a part that nobody has, as in
//! `hit(who: Health)`. Such a link leads to nobody, and before the code asks it for something, it has made sure that there is
//! somebody. So whatever comes after that never happens, and it is taken out here.
use super::{Checker, Seat};
use crate::ir::{Act, Expr, Item, Kind, Place, Program, St, Stmt, Store, Who};
use crate::syntax::{Name, Res, Thing};

impl<'a> Checker<'a> {
    /// Whether the code that is being checked belongs to a part that nobody has.
    pub(super) fn is_alone(&self) -> bool {
        self.busy.last().is_some_and(|(seat, _)| seat.kind >= self.objects)
    }
    /// This part, as a kind of its own.
    pub(super) fn alone(&self, n: &Name) -> Seat {
        let kind = self.kinds.iter().skip(self.objects).position(|k| k == n).expect("every part is one") + self.objects;
        Seat { kind, thing: n.clone(), prefix: String::new() }
    }
    pub(super) fn every_part_alone(&mut self, tree: &'a [Thing]) -> Res<()> {
        // who has which part is a question about objects, and this is no answer to it
        let (has, lists) = (self.has.clone(), self.lists.clone());
        tree.iter().filter(|t| t.is_part).try_for_each(|t| self.kind(t))?;
        self.tasks_of_parts(self.objects);
        (self.has, self.lists) = (has, lists);
        Ok(())
    }
}

/// Takes the kinds from `objects` on out of the program again, and the lists of parts from `rows` on, which only they have.
pub(super) fn leave_out(p: &mut Program, objects: usize, rows: usize) {
    let mut number = vec![None; p.funs.len()];
    let stay = p.funs.iter().enumerate().filter(|(_, f)| f.kind.is_none_or(|k| k < objects));
    stay.enumerate().for_each(|(new, (old, _))| number[old] = Some(new));

    let rest = Rest { kinds: &p.kinds, objects, number: &number };
    p.funs.retain(|f| f.kind.is_none_or(|k| k < objects));
    p.funs.iter_mut().for_each(|f| rest.block(&mut f.body));
    p.names_parts = p.names_parts.iter().filter_map(|f| number[*f]).collect();

    p.kinds.truncate(objects);
    p.rows.truncate(rows);
    p.vectors.retain(|v| v.0 < objects);
    let new = |f: usize| number[f].expect("a function of an object");
    for k in &mut p.kinds {
        k.update = k.update.map(new);
        k.touches.retain(|(kinds, _)| kinds.iter().all(|k| *k < objects));
        k.touches.iter_mut().for_each(|t| t.1 = new(t.1));
        k.tasks.iter_mut().for_each(|t| t.fun = new(t.fun))
    }
}
/// What stays. A place, a call or a loop is either about objects, or about a part that nobody has, and never about both.
struct Rest<'p> {
    kinds: &'p [Kind],
    objects: usize,
    /// Every function has another number now, or none.
    number: &'p [Option<usize>],
}
impl Rest<'_> {
    fn are_objects(&self, kinds: impl IntoIterator<Item = usize>) -> bool {
        kinds.into_iter().all(|k| k < self.objects)
    }
    fn block(&self, b: &mut Vec<Stmt>) {
        b.retain_mut(|s| self.stmt(&mut s.kind))
    }
    /// Takes out what never happens in here, and says whether this can happen itself. If not, nobody misses what it would
    /// have put into a local, because whoever asks for that never does so either.
    fn stmt(&self, s: &mut St) -> bool {
        match s {
            St::Let(_, x) | St::Wait(x) => self.exprs([x]),
            St::Set(to, x) | St::SetVec(to, x) => self.exprs([x]) & self.place(to),
            St::If(x, a, b) | St::While(a, x, b) => {
                self.block(a);
                self.block(b);
                self.exprs([x])
            }
            St::Return(x) => self.exprs(x),
            St::Call(_, c) => {
                let can_be = self.exprs(&mut c.args)
                    & self.who(&mut c.who)
                    & self.are_objects(c.funs.iter().filter_map(|f| f.0));
                c.funs.iter_mut().filter(|_| can_be).for_each(|f| f.1 = self.number[f.1].expect("it stays"));
                can_be
            }
            St::Do(a) => self.act(a),
            St::Slide { distance, time, body: _, state: _ } => self.exprs([distance, time]),
            // that nobody is there is what ends the task, so this stays
            St::Needs(x, kinds) => {
                kinds.retain(|k| *k < self.objects);
                self.exprs([x])
            }
            St::Count { from, to, state: _, body } => {
                self.block(body);
                self.exprs([from, to])
            }
            St::Each { item: _, list, kinds: _, body } | St::Items { item: _, list, body } => {
                self.block(body);
                self.place(list)
            }
            St::Find { into: _, list, index } => self.exprs([index]) & self.place(list),
            St::Look(_, item) => self.item(item),
            St::SetItem(item, x) | St::SetItemVec(item, x) => self.exprs([x]) & self.item(item),
            St::PutItem { list, at, values } => {
                self.exprs(at.iter_mut().chain(values.iter_mut().map(|v| &mut v.2))) & self.place(list)
            }
            St::All { item: _, kinds, body } => {
                self.block(body);
                self.are_objects(kinds.iter().copied())
            }
            St::Make { into: _, kind: _, given } => self.exprs(given.iter_mut().map(|g| &mut g.2)),
            St::Break | St::Continue => true,
            St::Sift { .. } => unreachable!("nobody takes a shortcut before everything is checked"),
        }
    }
    fn act(&self, a: &mut Act) -> bool {
        match a {
            Act::Restart(p) | Act::Clear(p) | Act::Hold(p) | Act::Empty(p) => self.place(p),
            Act::Countdown(p, x) | Act::HoldBoost(p, _, x) | Act::Run(p, x) => self.exprs([x]) & self.place(p),
            Act::Add(p, x) | Act::Remove(p, x) | Act::Resize(p, x) => self.exprs([x]) & self.place(p),
            Act::AddBoost(p, _, x, y) => self.exprs([x, y]) & self.place(p),
            Act::Say(x) | Act::Destroy(x) | Act::Cue(x) => self.exprs([x]),
            Act::Start(who, to, args) => self.exprs(args) & self.who(who) & self.are_objects(to.iter().map(|t| t.0)),
            Act::Stop(who, to) => self.who(who) & self.are_objects(to.iter().map(|t| t.0)),
        }
    }
    fn exprs<'x>(&self, all: impl IntoIterator<Item = &'x mut Expr>) -> bool {
        all.into_iter().for_each(|x| self.expr(x));
        true
    }
    /// What is asked of a part that nobody has is never asked, so any value of the same type does.
    fn expr(&self, x: &mut Expr) {
        use Expr::*;
        let can_be_asked = match x {
            Num(_) | Bool(_) | Text(_) | Nobody | Me | Dt | Local(_) => true,
            Get(p) | GetVec(p) | Finished(p) | IsOn(p) | Length(p) | Amount(p) => self.place(p),
            Within(p, x) | Has(p, x) => self.exprs([&mut **x]) & self.place(p),
            HowMany(kinds) => self.are_objects(kinds.iter().copied()),
            // whether this leads to somebody can be asked, and it does not
            Exists(x, kinds) => {
                kinds.retain(|k| *k < self.objects);
                self.exprs([&mut **x])
            }
            Vec(all) | Lerp(all) | LerpVec(all) => self.exprs(&mut **all),
            Axis(x, _) | Not(x) | Neg(x) | NegVec(x) | IsZero(x) | Normalized(x) | Far(x) => self.exprs([&mut **x]),
            Bin(_, x, y) | VecBin(_, x, y) | Scale(_, x, y) | Same(_, x, y) => self.exprs([&mut **x, &mut **y]),
            And(x, y) | Or(x, y) | Min(x, y) | Max(x, y) | Near(_, x, y) => self.exprs([&mut **x, &mut **y]),
        };
        if can_be_asked {
            return;
        }
        *x = match x {
            Get(p) => match self.kinds[p.at[0].0].columns[p.at[0].1].store {
                Store::Bool => Bool(false),
                Store::Link => Nobody,
                _ => Num(0.0),
            },
            GetVec(_) => Vec(Box::new([Num(0.0), Num(0.0), Num(0.0)])),
            Within(..) | Has(..) | Finished(_) | IsOn(_) => Bool(false),
            _ => Num(0.0),
        }
    }
    fn who(&self, who: &mut Who) -> bool {
        match who {
            Who::Me | Who::Row(_) => true,
            Who::Link(x) => self.exprs([&mut **x]),
        }
    }
    fn place(&self, p: &mut Place) -> bool {
        self.who(&mut p.who) & self.are_objects(p.at.iter().map(|a| a.0))
    }
    fn item(&self, Item { list, at, field: _ }: &mut Item) -> bool {
        self.exprs([at]) & self.place(list)
    }
}
