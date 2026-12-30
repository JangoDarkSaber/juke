//! Expressions to the form: what they are, where that is kept, and what has to be done before.
use super::here::all_sets;
use super::library::{how_to_use, use_list};
use super::places::once;
use super::types::{Ty, one};
use super::{BUILT, Body, Checker, FIXED, Got, ITEM, Lent, Pre, Seat};
use crate::ir::{self, Act, First, Op, Place, Role, Who};
use crate::syntax::{At, Ex, Expr, FunKind, Name, Res, Type, fail, worth};

impl<'a> Checker<'a> {
    /// All fields of a part, for a list to keep: one that is written down here, or a copy of one that is in a list.
    pub(super) fn whole(
        &mut self,
        b: &mut Body<'a>,
        n: &Name,
        x: &Expr,
        out: &mut Pre,
    ) -> Res<Vec<(usize, bool, ir::Expr)>> {
        let g = self.value(b, x, out)?;
        match (&g.ty, g.item) {
            (Ty::New(m), _) if m == n => Ok(g.values),
            (Ty::Item(m), Some(item)) if m == n => {
                let mut all = vec![];
                for (_, ty, at, _) in self.rows[n].clone() {
                    let mut f = Got::new(ty, ir::Expr::Nobody);
                    f.item = Some(ir::Item { field: Some(at), ..item.clone() });
                    b.settle(&mut f, out, x.at.line);
                    all.push((at, matches!(f.ty, Ty::Vec(..)), f.x))
                }
                Ok(all)
            }
            _ => fail(format!("this needs {}, as in {n}(...), but this is {}", one(n), g.ty.show()), x.at),
        }
    }
    /// `Sprite(image: 3)`. What is not given has its first value.
    fn new_part(&mut self, b: &mut Body<'a>, n: &Name, given: &[(Name, Expr)], at: At, out: &mut Pre) -> Res<Got> {
        let Some(rows) = self.rows.get(n).cloned() else {
            let why = if self.things.get(n).is_some_and(|t| !t.is_part) {
                format!("{n} is an object. Write make {n}(...) for a new one")
            } else if self.things.contains_key(n) {
                format!("no list keeps {}, so there is no place for a new one", one(n))
            } else {
                format!("there is no part called {n}")
            };
            return fail(why, at);
        };
        once(given)?;
        let mut all: Vec<(usize, Got)> = vec![];
        for (f, x) in given {
            let Some((_, want, to, _)) = rows.iter().find(|r| r.0 == *f) else {
                return fail(format!("{n} has no {f}"), x.at);
            };
            let from = out.len();
            let g = self.value(b, x, out)?;
            self.fits(want, &g.ty, x.at, f)?;
            for (_, old) in all.iter_mut() {
                b.keep_order(old, out, from, x.at.line)
            }
            all.push((*to, g))
        }
        let mut new = Got::new(Ty::New(n.clone()), ir::Expr::Nobody);
        for (_, ty, to, first) in rows {
            let is_vec = matches!(ty, Ty::Vec(..));
            let x = match (all.iter().position(|g| g.0 == to), first) {
                (Some(i), _) => all.swap_remove(i).1.x,
                (None, First::Num(v)) if is_vec => ir::Expr::Vec(Box::new(std::array::from_fn(|_| ir::Expr::Num(v)))),
                (None, First::Num(v)) => ir::Expr::Num(v),
                (None, First::Bool(v)) => ir::Expr::Bool(v),
                _ => ir::Expr::Nobody,
            };
            new.values.push((to, is_vec, x))
        }
        Ok(new)
    }
    /// A new object. Its link goes into a local.
    fn make(&mut self, b: &mut Body<'a>, x: &Expr, out: &mut Pre) -> Res<Got> {
        let Ex::Make(name, values, place) = &x.kind else { unreachable!() };
        let Some(kind) = self.kinds.iter().position(|k| k == name) else {
            let is_part = self.things.contains_key(name);
            let why = if is_part { "a part, and belongs to the object that has it" } else { "not known" };
            return fail(format!("{name} is {why}. make takes an object"), x.at);
        };
        once(values)?;
        let mut all = vec![];
        for (n, v) in values {
            let known = self.fields.get(&(kind, n.to_string())).cloned();
            let Some(f) = known.filter(|f| !matches!(f.ty, Ty::Lib(_) | Ty::Part(_) | Ty::List(_))) else {
                return fail(format!("{} has no {n} that could be given a value", one(name)), v.at);
            };
            all.push((n.to_string(), f.at, f.ty, v))
        }
        if let Some(p) = place {
            let Some(at) = self.out.kinds[kind].columns.iter().position(|c| c.role == Role::Place) else {
                return fail(format!("{} has no Body, so it cannot be anywhere", one(name)), p.at);
            };
            all.push(("at".into(), at, Ty::Vec(1, 0), p))
        }
        let mut given: Vec<(usize, Got)> = vec![];
        for (what, at, want, v) in all {
            let n = out.len();
            let g = self.value(b, v, out)?;
            if let (Ty::Link(_), Ty::Maybe(_)) = (&want, &g.ty) {
                self.must_be_here(b, v, &g, v.at)?
            }
            self.fits(&want, &g.ty, v.at, &what)?;
            for (_, old) in given.iter_mut() {
                b.keep_order(old, out, n, v.at.line)
            }
            given.push((at, g))
        }
        let given = given.into_iter().map(|(at, g)| (at, matches!(g.ty, Ty::Vec(..)), g.x)).collect();
        let into = b.local("new", ir::Ty::Link);
        out.push(ir::Stmt { line: x.at.line, kind: ir::St::Make { into, kind, given } });
        Ok(Got::new(Ty::Link(name.clone()), ir::Expr::Local(into)))
    }
    /// An expression whose value is wanted, and not only the place. Parts become links to them.
    pub(super) fn value(&mut self, b: &mut Body<'a>, x: &Expr, out: &mut Pre) -> Res<Got> {
        let mut g = self.expr(b, x, out)?;
        b.settle(&mut g, out, x.at.line);
        match g.ty.clone() {
            Ty::Part(n) => {
                if b.seat.is_item() {
                    return fail(format!("{n} is kept in a list, so there can be no link to it"), x.at);
                }
                self.asks(&g.ty, x.at)?;
                g.x = match g.place.expect("part").who {
                    Who::Me => ir::Expr::Me,
                    Who::Link(l) => *l,
                    Who::Row(_) => unreachable!("nobody takes a shortcut before everything is checked"),
                };
                (g.ty, g.place) = (Ty::Link(n), None)
            }
            Ty::Maybe(n) if g.path.as_ref().is_some_and(|p| b.here.contains(p)) => g.ty = Ty::Link(n),
            Ty::Link(n) if g.path.as_ref().is_some_and(|p| !b.here.contains(p)) => g.ty = Ty::Maybe(n),
            Ty::Lib(l) => {
                return fail(format!("{} is {}. Use it with {}", text(x), one(l), how_to_use(l)), x.at);
            }
            Ty::List(_) => return fail(format!("{} is a list. {}", text(x), use_list(&g.ty)), x.at),
            _ => {}
        }
        Ok(g)
    }
    pub(super) fn expr(&mut self, b: &mut Body<'a>, x: &Expr, out: &mut Pre) -> Res<Got> {
        self.deeper(x.at)?;
        let got = self.got(b, x, out);
        self.deep -= 1;
        got
    }
    fn got(&mut self, b: &mut Body<'a>, x: &Expr, out: &mut Pre) -> Res<Got> {
        use ir::Expr as I;
        Ok(match &x.kind {
            Ex::Num(v, unit) => {
                let (v, m, s) = worth(*v, unit);
                Got::new(Ty::Num(m, s), I::Num(v))
            }
            Ex::Text(t) => Got::new(Ty::Text, I::Text(self.text(t))),
            Ex::Name(n) => self.name(b, n, x.at)?,
            Ex::Make(..) => self.make(b, x, out)?,
            Ex::New(n, given) => self.new_part(b, n, given, x.at, out)?,
            Ex::Call(f, all) if all.is_empty() && matches!(&f.kind, Ex::Name(n) if self.rows.contains_key(n)) => {
                let Ex::Name(n) = &f.kind else { unreachable!() };
                self.new_part(b, n, &[], x.at, out)?
            }
            Ex::At(on, i) => {
                let g = self.expr(b, on, out)?;
                let Ty::List(of) = g.ty.clone() else {
                    return fail(format!("only a list has items, but {} is {}", text(on), g.ty.show()), x.at);
                };
                if let Ty::Link(_) = *of {
                    let why = "loses whoever is gone, so nobody in it has a fixed place. Go through it with for each";
                    return fail(format!("{} {why}", text(on)), x.at);
                }
                let (list, names) = b.lend(g, out, x.at.line);
                let index = self.args(b, "[ ]", std::slice::from_ref(i), &[Ty::Num(0, 0)], x.at, out)?.remove(0);
                let into = b.local("at", ir::Ty::Count);
                out.push(ir::Stmt { line: x.at.line, kind: ir::St::Find { into, list: list.clone(), index } });
                let mut got = Got::new(if let Ty::Part(n) = *of { Ty::Item(n) } else { *of }, I::Nobody);
                got.item = Some(ir::Item { list, at: I::Local(into), field: None });
                got.names = names;
                got
            }
            Ex::Dot(on, f) if matches!(&on.kind, Ex::Call(a, _) if matches!(&a.kind, Ex::Name(n) if &**n == "all")) => {
                let Ex::Call(_, a) = &on.kind else { unreachable!() };
                let (Some(Ex::Name(n)), "count") = (a.first().map(|a| &a.kind), &**f) else {
                    return fail("write all(Gem).count, or go through them with for each", x.at);
                };
                let ty = self.ty(&Type { name: n.clone(), maybe: false, list: false, at: on.at })?;
                let kinds = self.kinds_of(&ty);
                if kinds.is_empty() {
                    return fail(format!("all takes an object or a part, but this is {}", ty.show()), on.at);
                }
                Got::new(Ty::Num(0, 0), I::HowMany(kinds))
            }
            Ex::Dot(on, f) => {
                let mut g = self.expr(b, on, out)?;
                if g.ty.who().is_some() {
                    b.settle(&mut g, out, on.at.line)
                }
                self.member(b, on, g, f, x.at)?
            }
            Ex::Call(..) => match self.call(b, x, out, true)? {
                Some(g) => g,
                None => return fail(format!("{} gives nothing back", text(x)), x.at),
            },
            Ex::Neg(y) => {
                let g = self.value(b, y, out)?;
                match g.ty {
                    Ty::Num(..) => Got::new(g.ty, I::Neg(Box::new(g.x))),
                    Ty::Vec(..) => Got::new(g.ty, I::NegVec(Box::new(g.x))),
                    t => return fail(format!("- needs a number, but this is {}", t.show()), y.at),
                }
            }
            Ex::Not(_) | Ex::Bin("and" | "or", ..) => Got::new(Ty::Bool, self.condition(b, x, out)?.0),
            Ex::Bin(op, l, r) => {
                let mut a = self.value(b, l, out)?;
                let n = out.len();
                let c = self.value(b, r, out)?;
                b.keep_order(&mut a, out, n, l.at.line);
                let op = match *op {
                    "+" => Op::Add,
                    "-" => Op::Sub,
                    "*" => Op::Mul,
                    "/" => Op::Div,
                    "==" => Op::Eq,
                    "!=" => Op::Ne,
                    "<" => Op::Lt,
                    ">" => Op::Gt,
                    "<=" => Op::Le,
                    _ => Op::Ge,
                };
                self.arithmetic(op, a, c, x.at)?
            }
        })
    }
    pub(super) fn arithmetic(&self, op: Op, a: Got, c: Got, at: At) -> Res<Got> {
        use ir::Expr as I;
        let (x, y) = (Box::new(a.x), Box::new(c.x));
        let word = match op {
            Op::Add => "add",
            Op::Sub => "subtract",
            Op::Mul => "multiply",
            Op::Div => "divide",
            _ => "compare",
        };
        let g = |ty, x| Ok(Got::new(ty, x));
        if matches!(op, Op::Mul | Op::Div)
            && [&a.ty, &c.ty].iter().any(|t| matches!(t, Ty::Num(m, s) | Ty::Vec(m, s) if m.abs().max(s.abs()) > 20))
        {
            return fail("the unit of this has got out of hand", at);
        }
        match (op, &a.ty, &c.ty) {
            (Op::Mul, Ty::Num(m, s), Ty::Num(n, t)) => g(Ty::Num(m + n, s + t), I::Bin(op, x, y)),
            (Op::Div, Ty::Num(m, s), Ty::Num(n, t)) => g(Ty::Num(m - n, s - t), I::Bin(op, x, y)),
            (Op::Mul, Ty::Vec(m, s), Ty::Num(n, t)) => g(Ty::Vec(m + n, s + t), I::Scale(op, x, y)),
            (Op::Div, Ty::Vec(m, s), Ty::Num(n, t)) => g(Ty::Vec(m - n, s - t), I::Scale(op, x, y)),
            (Op::Mul, Ty::Num(m, s), Ty::Vec(n, t)) => g(Ty::Vec(m + n, s + t), I::Scale(op, y, x)),
            (Op::Add | Op::Sub, Ty::Num(..), t) if *t == a.ty => g(a.ty, I::Bin(op, x, y)),
            (Op::Add | Op::Sub, Ty::Vec(..), t) if *t == a.ty => g(a.ty, I::VecBin(op, x, y)),
            (Op::Lt | Op::Gt | Op::Le | Op::Ge, Ty::Num(..), t) if *t == a.ty => g(Ty::Bool, I::Bin(op, x, y)),
            (Op::Eq | Op::Ne, Ty::Item(_) | Ty::New(_), _) => {
                fail("a part of a list cannot be compared as a whole. Compare the fields that count", at)
            }
            (Op::Eq | Op::Ne, l, r) => {
                let same = l == r
                    || matches!((l, r), (Ty::Link(a) | Ty::Maybe(a), Ty::Link(b) | Ty::Maybe(b)) if a == b)
                    || matches!((l, r), (Ty::Maybe(_), Ty::Nobody) | (Ty::Nobody, Ty::Maybe(_)));
                if !same {
                    return fail(format!("{} can never equal {}", l.show(), r.show()), at);
                }
                let same = I::Same(l.ir(), x, y);
                g(Ty::Bool, if op == Op::Eq { same } else { I::Not(Box::new(same)) })
            }
            _ => fail(format!("cannot {word} {} and {}", a.ty.show(), c.ty.show()), at),
        }
    }
    fn text(&mut self, t: &Name) -> usize {
        self.out.texts.iter().position(|x| x == t).unwrap_or_else(|| {
            self.out.texts.push(t.clone());
            self.out.texts.len() - 1
        })
    }
    fn name(&mut self, b: &mut Body<'a>, n: &Name, at: At) -> Res<Got> {
        use ir::Expr as I;
        if let Some((_, ty, i)) = b.vars.iter().rev().find(|v| v.0 == *n) {
            let mut g = Got::new(ty.clone(), I::Local(*i));
            if let Ty::Item(_) = ty {
                let Some((list, names)) = b.lent.get(i).cloned() else {
                    return fail(format!("a list has lent {n}, and time has passed. Look it up in the list again"), at);
                };
                g.item = Some(ir::Item { list, at: I::Local(*i), field: None });
                g.names = names;
                return Ok(g);
            }
            g.path = Some(n.to_string());
            return Ok(g);
        }
        Ok(match &**n {
            "true" | "false" => Got::new(Ty::Bool, I::Bool(&**n == "true")),
            "none" => Got::new(Ty::Nobody, I::Nobody),
            "dt" => Got::new(Ty::Num(0, 1), I::Dt),
            "self" => {
                let seat = b.seat.clone();
                let mut g = Got::new(Ty::Part(seat.thing), I::Me);
                g.place = Some(Place { who: Who::Me, at: vec![] });
                g
            }
            _ => {
                let key = (b.seat.kind, format!("{}{n}", b.seat.prefix));
                if !self.fields.contains_key(&key) {
                    let is_fun = self.things[&b.seat.thing].funs.iter().any(|f| f.name == *n);
                    return fail(
                        if is_fun {
                            format!("{n} has to be called, as in {n}()")
                        } else {
                            format!("{n} is not defined")
                        },
                        at,
                    );
                }
                let path = format!("self.{}{n}", b.seat.prefix);
                self.field(Who::Me, &[key], Some(path))
            }
        })
    }
    /// A field of one object, or of each kind of object that it can be.
    fn field(&self, who: Who, keys: &[(usize, String)], path: Option<String>) -> Got {
        use ir::Expr as I;
        let k = self.fields[&keys[0]].clone();
        if let Some(list) = k.list {
            // a field of a part in a list, asked for by the code of that part
            let mut g = Got::new(k.ty, I::Nobody);
            g.item =
                Some(ir::Item { list: Place { who, at: vec![(keys[0].0, list)] }, at: I::Local(0), field: Some(k.at) });
            return g;
        }
        let place = Place { who, at: keys.iter().map(|k| (k.0, self.fields[k].at)).collect() };
        let vec = matches!(k.ty, Ty::Vec(..));
        let x = if vec { I::GetVec(place.clone()) } else { I::Get(place.clone()) };
        Got { place: Some(place), path, names: keys.to_vec(), tuning: k.tuning, ..Got::new(k.ty, x) }
    }
    fn member(&mut self, b: &mut Body<'a>, on: &Expr, g: Got, f: &Name, at: At) -> Res<Got> {
        use ir::Expr as I;
        // what a call gives back has none, because the next call can give back somebody else
        let path = match &on.kind {
            Ex::Name(n) if &**n == "self" => Some(format!("self.{}{f}", b.seat.prefix)),
            _ => g.path.as_ref().map(|p| format!("{p}.{f}")),
        };
        match &g.ty {
            Ty::Vec(m, s) => {
                let Some(i) = ["x", "y", "z"].iter().position(|a| *a == &**f) else {
                    return fail(format!("{} has no {f}", g.ty.show()), at);
                };
                let ty = Ty::Num(*m, *s);
                if let Some(mut item) = g.item {
                    item.field = Some(item.field.unwrap_or(0) + i);
                    return Ok(Got { item: Some(item), ..Got::new(ty, I::Nobody) });
                }
                if let Some(p) = &g.place {
                    let place = Place { who: p.who.clone(), at: p.at.iter().map(|a| (a.0, a.1 + i)).collect() };
                    return Ok(Got { place: Some(place.clone()), tuning: g.tuning, ..Got::new(ty, I::Get(place)) });
                }
                Ok(Got::new(ty, I::Axis(Box::new(g.x), i)))
            }
            Ty::Lib("Button") if &**f == "pressed" => Ok(Got::new(Ty::Bool, g.x)),
            Ty::List(_) if &**f == "count" => Ok(Got::new(Ty::Num(0, 0), I::Length(g.place.expect("place")))),
            Ty::List(_) => fail(format!("a list has no {f}. {}", use_list(&g.ty)), at),
            Ty::Item(n) => {
                let keys: Vec<_> = g.names.iter().map(|(k, p)| (*k, format!("{p}{f}"))).collect();
                let Some(known) = self.fields.get(&keys[0]).cloned() else {
                    return fail(format!("{} has no {f}", one(n)), at);
                };
                let item = ir::Item { field: Some(known.at), ..g.item.expect("item") };
                Ok(Got { item: Some(item), ..Got::new(known.ty, I::Nobody) })
            }
            Ty::Lib(_) | Ty::Part(_) => {
                // a part of someone: the place knows whose it is, and the path which one
                let (who, seats) = self.whose(b, on, &g, at)?;
                let keys: Vec<_> = seats.iter().map(|s| (s.kind, format!("{}{f}", s.prefix))).collect();
                if !keys.iter().all(|k| self.fields.contains_key(k)) || matches!(&**f, "push" | "moves") {
                    return fail(format!("{} has no {f}", g.ty.show()), at);
                }
                Ok(self.field(who, &keys, path))
            }
            Ty::Link(n) | Ty::Maybe(n) => {
                self.must_be_here(b, on, &g, at)?;
                let keys: Vec<_> = self.seats(n).iter().map(|s| (s.kind, format!("{}{f}", s.prefix))).collect();
                if &**f == "owner" && self.things[n].is_part {
                    return fail("owner is not part of this first version", at);
                }
                if !keys.iter().all(|k| self.fields.contains_key(k)) {
                    return fail(format!("{} has no {f}", one(n)), at);
                }
                let got = self.field(Who::Link(Box::new(g.x.clone())), &keys, path);
                b.names_part |= matches!(got.ty, Ty::Part(_));
                Ok(got)
            }
            t => fail(format!("{} has no {f}", t.show()), at),
        }
    }
    /// For something that has fields of its own: whose they are, and the way to them.
    fn whose(&self, b: &Body, on: &Expr, g: &Got, at: At) -> Res<(Who, Vec<Seat>)> {
        if let Ex::Name(n) = &on.kind
            && &**n == "self"
        {
            return Ok((Who::Me, vec![b.seat.clone()]));
        }
        let Some(place) = &g.place else { return fail("this has no fields", at) };
        let thing: Name = g.ty.who().cloned().unwrap_or_else(|| "".into());
        let seats =
            g.names.iter().map(|(k, n)| Seat { kind: *k, thing: thing.clone(), prefix: format!("{n}.") }).collect();
        Ok((place.who.clone(), seats))
    }
    /// For `attack` or `other.attack`: whose it is, where it is written, and its name.
    pub(super) fn target(
        &mut self,
        b: &mut Body<'a>,
        f: &Expr,
        on_got: Option<Got>,
        out: &mut Pre,
    ) -> Res<(Who, Vec<Seat>, Name, Option<ir::Expr>)> {
        let mine = b.seat.is_item().then_some(ir::Expr::Local(0));
        match &f.kind {
            Ex::Name(n) => Ok((Who::Me, vec![b.seat.clone()], n.clone(), mine)),
            Ex::Dot(on, n) => {
                let mut g = if let Some(g) = on_got { g } else { self.expr(b, on, out)? };
                if g.ty.who().is_some() {
                    b.settle(&mut g, out, on.at.line)
                }
                match g.ty.clone() {
                    Ty::Item(t) => {
                        let item = g.item.expect("item");
                        let seat = |(kind, prefix)| Seat { kind, thing: t.clone(), prefix };
                        Ok((item.list.who, g.names.into_iter().map(seat).collect(), n.clone(), Some(item.at)))
                    }
                    Ty::Link(t) | Ty::Maybe(t) => {
                        self.must_be_here(b, on, &g, f.at)?;
                        // it is asked for once, whatever the arguments do
                        if !matches!(g.x, ir::Expr::Local(_)) {
                            let i = b.local("who", ir::Ty::Link);
                            out.push(ir::Stmt { line: f.at.line, kind: ir::St::Let(i, g.x) });
                            g.x = ir::Expr::Local(i)
                        }
                        Ok((Who::Link(Box::new(g.x)), self.seats(&t), n.clone(), None))
                    }
                    Ty::Part(_) => {
                        let (who, seats) = self.whose(b, on, &g, f.at)?;
                        // `self` is in the list, but not a part that somebody else has
                        let at = mine.filter(|_| seats.iter().all(Seat::is_item));
                        Ok((who, seats, n.clone(), at))
                    }
                    t => fail(format!("{} has nothing called {n}", t.show()), f.at),
                }
            }
            _ => fail("this cannot be called", f.at),
        }
    }
    pub(super) fn args(
        &mut self,
        b: &mut Body<'a>,
        name: &str,
        all: &[Expr],
        want: &[Ty],
        at: At,
        out: &mut Pre,
    ) -> Res<Vec<ir::Expr>> {
        if all.len() != want.len() {
            let s = if want.len() == 1 { "" } else { "s" };
            return fail(format!("{name} takes {} value{s}, not {}", want.len(), all.len()), at);
        }
        let mut got: Vec<Got> = vec![];
        for (x, w) in all.iter().zip(want) {
            let n = out.len();
            let g = self.value(b, x, out)?;
            if let (Ty::Link(_), Ty::Maybe(_)) = (w, &g.ty) {
                self.must_be_here(b, x, &g, x.at)?
            }
            self.fits(w, &g.ty, x.at, name)?;
            if out.len() > n {
                for (i, old) in got.iter_mut().enumerate() {
                    b.keep_order(old, out, n, all[i].at.line)
                }
            }
            got.push(g)
        }
        Ok(got.into_iter().map(|g| g.x).collect())
    }
    pub(super) fn call(&mut self, b: &mut Body<'a>, x: &Expr, out: &mut Pre, wanted: bool) -> Res<Option<Got>> {
        use ir::Expr as I;
        let Ex::Call(f, args) = &x.kind else { unreachable!() };
        let (line, at) = (x.at.line, x.at);
        let act = |out: &mut Pre, a| out.push(ir::Stmt { line, kind: ir::St::Do(a) });
        const PLAIN: Ty = Ty::Num(0, 0);
        const TIME: Ty = Ty::Num(0, 1);
        if let Ex::Name(n) = &f.kind
            && BUILT.contains(&&**n)
        {
            let one = |c: &mut Self, b: &mut Body<'a>, out: &mut Pre| -> Res<Vec<Got>> {
                let mut got: Vec<Got> = vec![];
                for x in args {
                    let n = out.len();
                    let g = c.value(b, x, out)?;
                    got.iter_mut().for_each(|o| b.keep_order(o, out, n, line));
                    got.push(g)
                }
                Ok(got)
            };
            let got = one(self, b, out)?;
            let same = |i: usize, j: usize| got[i].ty == got[j].ty;
            let bx = |i: usize| Box::new(got[i].x.clone());
            let num = |t: &Ty| matches!(t, Ty::Num(..));
            let all: Vec<I> = got.iter().map(|g| g.x.clone()).collect();
            return Ok(Some(match (&**n, got.len()) {
                ("min", 2) if num(&got[0].ty) && same(0, 1) => Got::new(got[0].ty.clone(), I::Min(bx(0), bx(1))),
                ("max", 2) if num(&got[0].ty) && same(0, 1) => Got::new(got[0].ty.clone(), I::Max(bx(0), bx(1))),
                ("lerp", 3) if same(0, 1) && got[2].ty == PLAIN && num(&got[0].ty) => {
                    Got::new(got[0].ty.clone(), I::Lerp(Box::new(all.try_into().expect("three"))))
                }
                ("lerp", 3) if same(0, 1) && got[2].ty == PLAIN && matches!(got[0].ty, Ty::Vec(..)) => {
                    Got::new(got[0].ty.clone(), I::LerpVec(Box::new(all.try_into().expect("three"))))
                }
                ("vec", 3) if same(0, 1) && same(1, 2) && num(&got[0].ty) => {
                    let Ty::Num(m, s) = got[0].ty else { unreachable!() };
                    Got::new(Ty::Vec(m, s), I::Vec(Box::new(all.try_into().expect("three"))))
                }
                ("say", 1) if got[0].ty == Ty::Text => {
                    act(out, Act::Say(all[0].clone()));
                    return Ok(None);
                }
                ("cue", 1) if got[0].ty == Ty::Text => {
                    act(out, Act::Cue(all[0].clone()));
                    return Ok(None);
                }
                _ => {
                    let how = match &**n {
                        "min" | "max" => "two numbers of the same kind",
                        "lerp" => "two values of the same kind and a plain number",
                        "vec" => "three numbers of the same kind",
                        "say" | "cue" => "a text",
                        "all" => return fail("write all(Gem).count, or go through them with for each", at),
                        _ => return fail(format!("{n} cannot be called"), at),
                    };
                    return fail(format!("{n} takes {how}"), at);
                }
            }));
        }
        let mut on_got = None;
        if let Ex::Dot(on, n) = &f.kind {
            // what the library can do
            let mut g = self.expr(b, on, out)?;
            if let Ty::Vec(..) = g.ty {
                b.settle(&mut g, out, on.at.line);
                self.args(b, n, args, &[], at, out)?;
                return Ok(Some(match &**n {
                    "is_zero" => Got::new(Ty::Bool, I::IsZero(Box::new(g.x))),
                    "normalized" => Got::new(Ty::Vec(0, 0), I::Normalized(Box::new(g.x))),
                    "length" => {
                        let Ty::Vec(m, s) = g.ty else { unreachable!() };
                        Got::new(Ty::Num(m, s), I::Far(Box::new(g.x)))
                    }
                    _ => return fail(format!("{} has no function called {n}", g.ty.show()), at),
                }));
            }
            if let Ty::List(of) = g.ty.clone() {
                let is_part = matches!(*of, Ty::Part(_));
                let how = use_list(&g.ty);
                let want: &[Ty] = match &**n {
                    "add" if is_part => {
                        let (Ty::Part(t), [x]) = (&*of, &args[..]) else {
                            return fail(format!("add takes 1 value, not {}", args.len()), at);
                        };
                        if wanted {
                            return fail("add gives nothing back", at);
                        }
                        let (list, _) = b.lend(g, out, line);
                        let values = self.whole(b, t, x, out)?;
                        out.push(ir::Stmt { line, kind: ir::St::PutItem { list, at: None, values } });
                        return Ok(None);
                    }
                    "remove" | "has" if is_part => {
                        return fail(format!("a list of parts has no function called {n}. {how}"), at);
                    }
                    "add" | "remove" | "has" => &[*of],
                    "clear" => &[],
                    "resize" if !matches!(*of, Ty::Link(_)) => &[PLAIN],
                    _ => return fail(format!("a list has no function called {n}. {how}"), at),
                };
                let place = g.place.expect("place");
                let mut args = self.args(b, n, args, want, at, out)?;
                if &**n == "has" {
                    return Ok(Some(Got::new(Ty::Bool, I::Has(place, Box::new(args.remove(0))))));
                }
                if wanted {
                    return fail(format!("{n} gives nothing back"), at);
                }
                act(
                    out,
                    match &**n {
                        "add" => Act::Add(place, args.remove(0)),
                        "remove" => Act::Remove(place, args.remove(0)),
                        "resize" => Act::Resize(place, args.remove(0)),
                        _ => Act::Empty(place),
                    },
                );
                return Ok(None);
            }
            if let Ty::Lib(l) = g.ty {
                let place = g.place.expect("place");
                let want: &[Ty] = match (l, &**n) {
                    ("Stopwatch", "restart" | "clear") | ("Countdown", "finished") | ("Flag", "hold" | "is_on") => &[],
                    ("Boost", "amount") => &[],
                    ("Stopwatch", "within") | ("Countdown", "start") => &[TIME],
                    ("Boost", "add") => &[Ty::Text, PLAIN, TIME],
                    ("Boost", "hold") => &[Ty::Text, PLAIN],
                    ("Body", "run") => &[Ty::Vec(1, -1)],
                    ("Body", "slide") => return fail("slide takes time. Write \"wait\" in front of it", at),
                    _ => {
                        return fail(
                            format!("{} has no function called {n}. Use it with {}", one(l), how_to_use(l)),
                            at,
                        );
                    }
                };
                let args = self.args(b, n, args, want, at, out)?;
                if &**n == "hold" && b.fun.kind != FunKind::Task {
                    return fail("hold lasts until the task ends, so it only works in a task", at);
                }
                let mut a = args.into_iter();
                let mut arg = || a.next().expect("argument");
                let read = |x| Ok(Some(Got::new(if &**n == "amount" { PLAIN } else { Ty::Bool }, x)));
                let name = |x: I| match x {
                    I::Text(t) => Ok(t),
                    _ => fail("the name of an effect has to be written here", at),
                };
                let a = match &**n {
                    "within" => return read(I::Within(place, Box::new(arg()))),
                    "finished" => return read(I::Finished(place)),
                    "is_on" => return read(I::IsOn(place)),
                    "amount" => return read(I::Amount(place)),
                    "restart" => Act::Restart(place),
                    "clear" => Act::Clear(place),
                    "start" => Act::Countdown(place, arg()),
                    "add" => Act::AddBoost(place, name(arg())?, arg(), arg()),
                    "hold" if l == "Boost" => Act::HoldBoost(place, name(arg())?, arg()),
                    "hold" => Act::Hold(place),
                    _ => {
                        self.moves(&place, out, line);
                        Act::Run(place, arg())
                    }
                };
                if wanted {
                    return fail(format!("{n} gives nothing back"), at);
                }
                act(out, a);
                return Ok(None);
            }
            on_got = Some(g)
        }
        let (who, seats, n, item) = self.target(b, f, on_got, out)?;
        let (mut funs, mut params, mut gives) = (vec![], vec![], None);
        for (i, seat) in seats.iter().enumerate() {
            let Some(g) = self.things[&seat.thing].funs.iter().find(|g| g.name == n) else {
                return fail(format!("there is no function called {n}"), f.at);
            };
            match g.kind {
                FunKind::Task => {
                    return fail(format!("{n} takes time. Write \"start {n}(...)\" to begin it and go on"), f.at);
                }
                FunKind::On => return fail(format!("{n} is an event, so it cannot be called"), f.at),
                FunKind::Function => {}
            }
            if i == 0 {
                params = g.params.iter().map(|p| self.ty(&p.1)).collect::<Res<_>>()?
            }
            if self.busy.iter().any(|x| x.0 == *seat && x.1 == n) {
                let (id, gives) = &self.done[&(seat.clone(), n.clone())];
                if wanted && gives.is_none() {
                    return fail(
                        format!(
                            "{n} calls itself before a line has said what it gives back. Put the return that ends it first"
                        ),
                        at,
                    );
                }
                self.sets.entry(*id).or_insert_with(|| all_sets(&self.things, self.things[&seat.thing], g, f));
            }
            let (id, ty) = self.function(seat, g, f.at)?;
            funs.push((Some(seat.kind), id));
            gives = ty
        }
        let args = self.args(b, &n, args, &params, at, out)?;
        let args = item.into_iter().chain(args).collect();
        // A link to a part can lead to more than one implementation.
        for (_, id) in &funs {
            b.forget(&self.sets[id])
        }
        let into = gives.as_ref().filter(|_| wanted).map(|t| b.local("got", t.ir()));
        out.push(ir::Stmt { line, kind: ir::St::Call(into, ir::Call { who, funs, args }) });
        Ok(into.map(|i| Got::new(gives.expect("type"), I::Local(i))))
    }
}

impl<'a> Body<'a> {
    pub(super) fn local(&mut self, name: &str, ty: ir::Ty) -> usize {
        self.locals.push((name.into(), ty));
        self.locals.len() - 1
    }
    pub(super) fn declare(&mut self, c: &Checker, n: &Name, ty: Ty, at: At) -> Res<usize> {
        let thing = c.things[&self.seat.thing];
        let taken = FIXED.contains(&&**n)
            || self.vars.iter().any(|v| v.0 == *n)
            || thing.tuning.iter().chain(&thing.fields).any(|f| f.name == *n)
            || thing.funs.iter().any(|f| f.name == *n);
        if taken {
            return fail(format!("{n} already means something here"), at);
        }
        if ty == Ty::Nobody {
            return fail("none is not enough to know what this is", at);
        }
        let i = self.local(n, ty.ir());
        self.vars.push((n.clone(), ty, i));
        Ok(i)
    }
    /// Reads what is in a list, now that its value is wanted. A whole part stays where it is.
    pub(super) fn settle(&mut self, g: &mut Got, out: &mut Pre, line: u32) {
        if matches!(g.ty, Ty::Item(_)) {
            return;
        }
        if let Some(item) = g.item.take() {
            let i = self.local("item", g.ty.ir());
            out.push(ir::Stmt { line, kind: ir::St::Look(i, item) });
            g.x = ir::Expr::Local(i)
        }
    }
    /// A list that is about to be used more than once. Whose it is is asked now, whatever comes in between.
    pub(super) fn lend(&mut self, g: Got, out: &mut Pre, line: u32) -> Lent {
        let mut list = g.place.expect("a list");
        if let Who::Link(l) = &mut list.who
            && !matches!(**l, ir::Expr::Local(_))
        {
            let i = self.local("who", ir::Ty::Link);
            let link = std::mem::replace(&mut **l, ir::Expr::Local(i));
            out.push(ir::Stmt { line, kind: ir::St::Let(i, link) })
        }
        (list, g.names.into_iter().map(|(k, n)| (k, format!("{n}{ITEM}"))).collect())
    }
    /// Something that was worked out first keeps the value that it had, even if what comes later changes it.
    pub(super) fn keep_order(&mut self, g: &mut Got, out: &mut Pre, from: usize, line: u32) {
        if out.len() > from && !g.x.is_fixed() {
            let i = self.local("first", g.ty.ir());
            let x = std::mem::replace(&mut g.x, ir::Expr::Local(i));
            out.insert(from, ir::Stmt { line, kind: ir::St::Let(i, x) })
        }
    }
}
pub(super) fn text(x: &Expr) -> String {
    match &x.kind {
        Ex::Name(n) => n.to_string(),
        Ex::Dot(on, n) => format!("{}.{n}", text(on)),
        Ex::Call(f, _) => text(f),
        Ex::At(on, _) => format!("{}[...]", text(on)),
        _ => "this".into(),
    }
}
