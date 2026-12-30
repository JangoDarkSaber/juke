//! Where values are kept: a column for every field of an object and of its parts, and the fields of parts in lists. And what
//! is in there first.
use super::types::{Ty, one};
use super::{Checker, ITEM, Known};
use crate::ir::{self, First, Role, Store};
use crate::syntax::{At, Ex, Expr, FunKind, Name, Res, Thing, fail, worth};

impl<'a> Checker<'a> {
    /// Gives every field of an object and its parts a column.
    pub(super) fn lay_out(
        &mut self,
        k: usize,
        t: &'a Thing,
        prefix: &str,
        given: &[(Name, Ty, ir::Expr, At)],
        depth: u32,
    ) -> Res<()> {
        if depth > 8 {
            return fail(format!("{} contains itself", t.name), t.at);
        }
        let mut tuning: Vec<(Name, Ty, ir::Expr)> = vec![];
        for (n, _, _, at) in given {
            if !t.tuning.iter().any(|f| f.name == *n) {
                return fail(format!("{} has no tuning called {n}", t.name), *at);
            }
        }
        for f in &t.tuning {
            let (ty, mut v) = constant(f.value.as_ref().expect("value"), &tuning)?;
            if let Some((_, got, x, at)) = given.iter().find(|g| g.0 == f.name) {
                if *got != ty {
                    return fail(format!("{} is {}, but this is {}", f.name, ty.show(), got.show()), *at);
                }
                v = x.clone()
            }
            let ir::Expr::Num(first) = v else { return fail("tuning values are numbers", f.at) };
            self.column(k, format!("{prefix}{}", f.name), ty.clone(), First::Num(first), true, f.at)?;
            tuning.push((f.name.clone(), ty, v))
        }
        for f in &t.fields {
            once(&f.given)?;
            let full = format!("{prefix}{}", f.name);
            let ty = match &f.ty {
                Some(ty) => self.ty(ty)?,
                None => constant(f.value.as_ref().expect("value"), &tuning)?.0,
            };
            let part = f.ty.as_ref().filter(|t| !t.maybe && !t.list).and_then(|t| self.things.get(&t.name)).copied();
            if !f.given.is_empty() && !part.is_some_and(|p| p.is_part) && ty != Ty::Lib("Body") {
                return fail("only a part takes values here", f.at);
            }
            if let Some(p) = part {
                if !p.is_part {
                    return fail(
                        format!("{} is an object, so this can only be a link to one: {}?", p.name, p.name),
                        f.at,
                    );
                }
                if let Some(v) = &f.value {
                    return fail(format!("write {}(...) to give a part its values", p.name), v.at);
                }
                let known = Known { ty: Ty::Part(p.name.clone()), at: 0, list: None, tuning: false };
                self.fields.insert((k, full.clone()), known);
                self.has.entry(p.name.clone()).or_default().push((k, format!("{full}.")));
                let given = f.given.iter().map(|(n, x)| constant(x, &tuning).map(|(t, v)| (n.clone(), t, v, x.at)));
                self.lay_out(k, p, &format!("{full}."), &given.collect::<Res<Vec<_>>>()?, depth + 1)?;
                continue;
            }
            if let Ty::Lib(l) = ty {
                if let Some(v) = &f.value {
                    return fail(format!("{} starts by itself, so it needs no value", one(l)), v.at);
                }
                if matches!(l, "Body" | "Input") && self.fields.iter().any(|(k2, f)| k2.0 == k && f.ty == ty) {
                    return fail(format!("{} already has {}", self.kinds[k], one(l)), f.at);
                }
                self.library(k, &full, l, f.at)?;
                for (n, x) in &f.given {
                    let (got, v) = constant(x, &tuning)?;
                    let ir::Expr::Num(first) = v else { return fail("a number is needed here", x.at) };
                    let (role, want) = match &**n {
                        "radius" => (Role::Radius, Ty::Num(1, 0)),
                        "gravity" => (Role::Gravity, Ty::Num(1, -2)),
                        _ => return fail(format!("a Body can be given its radius and its gravity, but not {n}"), x.at),
                    };
                    if got != want {
                        return fail(format!("{n} is {}, but this is {}", want.show(), got.show()), x.at);
                    }
                    for c in self.out.kinds[k].columns.iter_mut() {
                        if c.role == role || role == Role::Gravity && c.role == Role::Moves {
                            c.first = if c.role == Role::Moves { First::Bool(true) } else { First::Num(first) }
                        }
                    }
                }
                continue;
            }
            let first = match &f.value {
                None => match ty {
                    Ty::Bool => First::Bool(false),
                    Ty::Num(..) | Ty::Vec(..) => First::Num(0.0),
                    _ => First::Empty,
                },
                Some(v) if matches!(ty, Ty::List(_)) => return fail("a list starts empty, so it needs no value", v.at),
                Some(v) => {
                    let (got, x) = constant(v, &tuning)?;
                    match (got == ty, x) {
                        (true, ir::Expr::Num(n)) => First::Num(n),
                        (true, ir::Expr::Bool(b)) => First::Bool(b),
                        (true, _) => return fail("a field starts with a number, or with yes or no", v.at),
                        _ => return fail(format!("{} is {}, but this is {}", f.name, ty.show(), got.show()), v.at),
                    }
                }
            };
            if let Ty::List(of) = &ty
                && let Ty::Part(n) = &**of
            {
                let at = self.out.kinds[k].columns.len();
                self.rows(n, f.at)?;
                for (name, ty, i, _) in self.rows[n].clone() {
                    let known = Known { ty, at: i, list: Some(at), tuning: false };
                    self.fields.insert((k, format!("{full}{ITEM}{name}")), known);
                }
                self.lists.entry(n.clone()).or_default().push((k, format!("{full}{ITEM}")))
            }
            self.column(k, full, ty, first, false, f.at)?
        }
        Ok(())
    }
    /// How a list keeps this part.
    fn rows(&mut self, n: &Name, at: At) -> Res<()> {
        if self.rows.contains_key(n) {
            return Ok(());
        }
        let t = self.things[n];
        if let Some(f) = t.tuning.first() {
            return fail(
                format!(
                    "{n} is kept in a list, so it cannot have tuning. Make {} a field, or give it to the object",
                    f.name
                ),
                f.at,
            );
        }
        if let Some(f) = t.funs.iter().find(|f| f.kind == FunKind::Task) {
            return fail(
                format!("{n} is kept in a list, so it cannot have tasks. Give {} to the object", f.name),
                f.at,
            );
        }
        let (mut all, mut fields) = (vec![], vec![]);
        for f in &t.fields {
            let ty = match &f.ty {
                Some(ty) => self.ty(ty)?,
                None => constant(f.value.as_ref().expect("value"), &[])?.0,
            };
            let store = match ty {
                Ty::Num(..) | Ty::Vec(..) => Store::Num,
                Ty::Bool => Store::Bool,
                Ty::Maybe(_) => Store::Link,
                _ => {
                    let why =
                        "is kept in a list, so it can only hold numbers, places, yes or no, and links such as Bird?";
                    return fail(format!("{n} {why}"), f.at);
                }
            };
            let first = match &f.value {
                None if store == Store::Link => First::Empty,
                None if store == Store::Bool => First::Bool(false),
                None => First::Num(0.0),
                Some(v) => match (constant(v, &[])?, &ty) {
                    ((got, ir::Expr::Num(n)), ty @ Ty::Num(..)) if got == *ty => First::Num(n),
                    ((_, ir::Expr::Bool(b)), Ty::Bool) => First::Bool(b),
                    ((got, _), ty) => {
                        return fail(format!("{} is {}, but this is {}", f.name, ty.show(), got.show()), v.at);
                    }
                },
            };
            let axes: &[&str] = if matches!(ty, Ty::Vec(..)) { &[".x", ".y", ".z"] } else { &[""] };
            for a in axes {
                fields.push(ir::Field { name: format!("{}{a}", f.name), store, first, shown: ty.show() })
            }
            all.push((f.name.clone(), ty, first))
        }
        if fields.is_empty() {
            return fail(format!("{n} is kept in a list, so it needs a field"), at);
        }
        // links are the widest, and have to begin where a processor wants them to
        fields.sort_by_key(|f| std::cmp::Reverse(f.store.width()));
        let place = |n: &Name| {
            let first = format!("{n}.x");
            fields.iter().position(|f| *f.name == **n || f.name == first).expect("field")
        };
        let all = all.into_iter().map(|(n, ty, first)| (n.clone(), ty, place(&n), first)).collect();
        self.rows.insert(n.clone(), all);
        self.out.rows.push(ir::Rows { name: n.clone(), fields });
        Ok(())
    }
    pub(super) fn column(&mut self, k: usize, name: String, ty: Ty, first: First, tuning: bool, from: At) -> Res<()> {
        if name.len() > 80 {
            return fail("this name has become too long", from);
        }
        let all = &mut self.out.kinds[k].columns;
        let at = all.len();
        let (store, shown, first) = match ty {
            Ty::Bool => (Store::Bool, ty.show(), first),
            Ty::Link(_) | Ty::Maybe(_) => (Store::Link, ty.show(), First::Empty),
            Ty::List(ref t) => match **t {
                Ty::Num(..) => (Store::Nums, ty.show(), First::Empty),
                Ty::Vec(..) => (Store::Vecs, ty.show(), First::Empty),
                Ty::Part(ref n) => {
                    let i = self.out.rows.iter().position(|r| r.name == *n).expect("laid out");
                    (Store::Parts(i), ty.show(), First::Empty)
                }
                _ => (Store::Links, ty.show(), First::Empty),
            },
            _ => (Store::Num, ty.show(), first),
        };
        let axes: &[&str] = if matches!(ty, Ty::Vec(..)) { &[".x", ".y", ".z"] } else { &[""] };
        for a in axes {
            all.push(ir::Column {
                name: format!("{name}{a}"),
                store,
                first,
                tuning,
                shown: shown.clone(),
                role: Role::Own,
                line: from.line,
            })
        }
        if axes.len() > 1 {
            self.out.vectors.insert((k, at));
        }
        self.fields.insert((k, name), Known { ty, at, list: None, tuning });
        Ok(())
    }
}
/// `Coin(worth: 1, worth: 2)` does not say which of the two is meant.
pub(super) fn once(given: &[(Name, Expr)]) -> Res<()> {
    for (i, (n, x)) in given.iter().enumerate() {
        if given[..i].iter().any(|g| g.0 == *n) {
            return fail(format!("{n} is given twice"), x.at);
        }
    }
    Ok(())
}
/// A value that is known while compiling. Tuning values further up may be used.
fn constant(x: &Expr, tuning: &[(Name, Ty, ir::Expr)]) -> Res<(Ty, ir::Expr)> {
    use ir::Expr as I;
    let num = |x: &Expr| match constant(x, tuning)? {
        (Ty::Num(m, s), I::Num(v)) => Ok((m, s, v)),
        (t, _) => fail(format!("a number is needed here, but this is {}", t.show()), x.at),
    };
    let r = match &x.kind {
        Ex::Num(v, unit) => {
            let (v, m, s) = worth(*v, unit);
            (Ty::Num(m, s), I::Num(v))
        }
        Ex::Name(n) if matches!(&**n, "true" | "false") => (Ty::Bool, I::Bool(&**n == "true")),
        Ex::Name(n) => match tuning.iter().find(|t| t.0 == *n) {
            Some(t) => (t.1.clone(), t.2.clone()),
            None => return fail(format!("{n} is not known here. A first value can only use tuning from above"), x.at),
        },
        Ex::Neg(y) => {
            let (m, s, v) = num(y)?;
            (Ty::Num(m, s), I::Num(-v))
        }
        Ex::Bin(op @ ("+" | "-" | "*" | "/"), a, b) => {
            let ((m, s, a), (n, t, c)) = (num(a)?, num(b)?);
            if [m, s, n, t].iter().any(|p| p.abs() > 20) {
                return fail("the unit of this has got out of hand", x.at);
            }
            match *op {
                "*" => (Ty::Num(m + n, s + t), I::Num(a * c)),
                "/" => (Ty::Num(m - n, s - t), I::Num(a / c)),
                _ if (m, s) != (n, t) => {
                    return fail(format!("cannot add {} and {}", Ty::Num(m, s).show(), Ty::Num(n, t).show()), x.at);
                }
                "+" => (Ty::Num(m, s), I::Num(a + c)),
                _ => (Ty::Num(m, s), I::Num(a - c)),
            }
        }
        _ => return fail("a first value has to be known before the game runs", x.at),
    };
    if let I::Num(v) = r.1
        && !v.is_finite()
    {
        return fail("this is not a number", x.at);
    }
    Ok(r)
}
