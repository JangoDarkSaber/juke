//! Who is certain to be there: what a condition says about it, what a call, a loop or time takes away, and what a function
//! can change.
use super::expressions::text;
use super::types::Ty;
use super::{Body, Checker, Got, Loop, Names, Pre};
use crate::ir;
use crate::syntax::{At, Ex, Expr, Fun, FunKind, Name, Over, Res, St, Stmt, Thing, fail};
use std::collections::{BTreeMap, BTreeSet};

/// Only a call back into a function still being checked needs to look ahead in the syntax tree.
fn look<'a>(all: &'a [Stmt], calls: &mut Vec<&'a Expr>, sets: &mut Names) {
    for s in all {
        let mut x = |x: &'a Expr| look_expr(x, calls);
        match &s.kind {
            St::Let(_, a) | St::Wait(a) | St::Start(a) | St::Stop(a) | St::Needs(a) | St::Destroy(a) | St::Do(a) => {
                x(a)
            }
            St::Return(a) => a.iter().for_each(x),
            St::Set(to, _, a) => {
                x(to);
                x(a);
                if let Ex::Name(n) | Ex::Dot(_, n) = &to.kind {
                    sets.insert(n.clone());
                }
            }
            St::If(a, yes, no) => {
                x(a);
                look(yes, calls, sets);
                look(no, calls, sets)
            }
            St::While(a, b) => {
                x(a);
                look(b, calls, sets)
            }
            St::Each(_, over, b) => {
                match over {
                    Over::Count(a, c) => {
                        x(a);
                        x(c)
                    }
                    Over::List(a) => x(a),
                    Over::All(_) => {}
                }
                look(b, calls, sets)
            }
            St::Break | St::Continue => {}
        }
    }
}
fn look_expr<'a>(x: &'a Expr, calls: &mut Vec<&'a Expr>) {
    match &x.kind {
        Ex::Num(..) | Ex::Text(_) | Ex::Name(_) => {}
        Ex::Dot(a, _) | Ex::Neg(a) | Ex::Not(a) => look_expr(a, calls),
        Ex::Bin(_, a, c) => {
            look_expr(a, calls);
            look_expr(c, calls)
        }
        Ex::Call(f, args) => {
            calls.push(f);
            look_expr(f, calls);
            args.iter().for_each(|a| look_expr(a, calls))
        }
        Ex::Make(_, given, at) => {
            given.iter().for_each(|g| look_expr(&g.1, calls));
            at.iter().for_each(|a| look_expr(a, calls))
        }
        Ex::At(a, c) => {
            look_expr(a, calls);
            look_expr(c, calls)
        }
        Ex::New(_, given) => given.iter().for_each(|g| look_expr(&g.1, calls)),
    }
}
/// Even before checking a body, we know the declared types of its fields and parameters.
fn receiver<'a>(things: &BTreeMap<Name, &'a Thing>, t: &'a Thing, f: &'a Fun, on: &Expr) -> Option<&'a Name> {
    let (owner, field) = match &on.kind {
        Ex::Name(n) if &**n == "self" => return Some(&t.name),
        Ex::Name(n) => {
            if let Some((_, ty)) = f.params.iter().find(|p| p.0 == *n) {
                return Some(&ty.name);
            }
            (t, n)
        }
        Ex::Dot(base, n) => (*things.get(receiver(things, t, f, base)?)?, n),
        _ => return None,
    };
    owner.fields.iter().find(|p| p.name == *field)?.ty.as_ref().map(|ty| &ty.name)
}
/// A recursive call can reach a write further down. Look ahead from the actual declaration, following each
/// object or part's own functions. Only an as yet untyped receiver needs every possible target.
pub(super) fn all_sets<'a>(things: &BTreeMap<Name, &'a Thing>, owner: &'a Thing, first: &'a Fun, back: &Expr) -> Names {
    let mut sets = Names::new();
    let mut seen = BTreeSet::new();
    let mut todo = vec![(owner, first)];
    while let Some((t, f)) = todo.pop() {
        if !seen.insert((&t.name, &f.name)) {
            continue;
        }
        let mut calls = vec![];
        look(&f.body, &mut calls, &mut sets);
        for call in calls {
            // We know this exact call goes back to first, even through a local. Its arguments are in calls too.
            if std::ptr::eq(call, back) {
                continue;
            }
            let (owner, name) = match &call.kind {
                Ex::Name(n) => (Some(&t.name), n),
                Ex::Dot(on, n) => (receiver(things, t, f, on), n),
                _ => continue,
            };
            let mut follow = |target: &'a Thing| {
                if let Some(g) = target.funs.iter().find(|g| g.kind == FunKind::Function && g.name == *name) {
                    todo.push((target, g))
                }
            };
            if let Some(owner) = owner {
                if let Some(&target) = things.get(owner) {
                    follow(target)
                }
            } else {
                things.values().copied().for_each(follow)
            }
        }
    }
    sets
}

impl<'a> Checker<'a> {
    /// Checks a loop. What is certain at its beginning has to be certain in every turn, so whatever a turn takes away
    /// is taken away, and the loop is checked again. Also gives back whether something leaves the loop early.
    pub(super) fn again<T>(
        &mut self,
        b: &mut Body<'a>,
        at: At,
        mut one: impl FnMut(&mut Self, &mut Body<'a>) -> Res<T>,
    ) -> Res<(T, bool)> {
        // An outer loop can only take certainties away. Start without what this loop has already lost,
        // but check the body again: it may lose more now. A break affects only the way out.
        let key = (at.line, at.col);
        #[cfg(test)]
        if loop_tests::FROM_SCRATCH.get() {
            b.lost.clear();
        }
        if let Some((here, needed)) = b.lost.get(&key) {
            b.here.retain(|h| !here.contains(h));
            b.needed.retain(|h| !needed.contains(h));
        }
        loop {
            // The notes for inner loops survive a retry. Keep them out of the copy we roll back to.
            let lost = std::mem::take(&mut b.lost);
            let mut start = b.clone();
            b.lost = lost;
            b.loops.push(Loop::default());
            #[cfg(test)]
            loop_tests::PASSES.set(loop_tests::PASSES.get() + 1);
            let done = one(self, b)?;
            let mut l = b.loops.pop().expect("loop");
            if !b.returned {
                l.again.push((b.here.clone(), b.needed.clone()))
            }
            let was = (start.here.clone(), start.needed.clone());
            for (here, needed) in &l.again {
                start.here.retain(|h| here.contains(h));
                start.needed.retain(|h| needed.contains(h))
            }
            if (&was.0, &was.1) != (&start.here, &start.needed) {
                if !b.loops.is_empty() {
                    let (here, needed) = b.lost.entry(key).or_default();
                    here.extend(was.0.difference(&start.here).cloned());
                    needed.extend(was.1.difference(&start.needed).cloned());
                }
                start.lost = std::mem::take(&mut b.lost);
                *b = start;
                continue;
            }
            (b.here, b.needed) = was;
            for (here, needed) in &l.left {
                b.here.retain(|h| here.contains(h));
                b.needed.retain(|h| needed.contains(h))
            }
            if b.loops.is_empty() {
                b.lost.clear();
            }
            b.returned = false;
            return Ok((done, !l.left.is_empty()));
        }
    }
    /// A condition, and who is certain to be there if it holds, or if it does not.
    #[allow(clippy::type_complexity)]
    pub(super) fn condition(
        &mut self,
        b: &mut Body<'a>,
        x: &Expr,
        out: &mut Pre,
    ) -> Res<(ir::Expr, (Vec<String>, Vec<String>))> {
        use ir::Expr as I;
        match &x.kind {
            Ex::Not(y) => {
                let (c, (is, is_not)) = self.condition(b, y, out)?;
                Ok((I::Not(Box::new(c)), (is_not, is)))
            }
            Ex::Bin(op @ ("and" | "or"), l, r) => {
                let and = *op == "and";
                let (mut a, (is, is_not)) = self.condition(b, l, out)?;
                let before = b.here.clone();
                let mut left = if and { is } else { is_not };
                b.here.extend(left.iter().cloned());
                let mut inner = vec![];
                let (c, (is2, is_not2)) = self.condition(b, r, &mut inner)?;
                // The right side has already forgotten what its resolved calls can change. Keep only the
                // surviving checks from the left, and remove the temporary assumptions outside the condition.
                left.retain(|h| b.here.contains(h));
                b.here.retain(|h| before.contains(h));
                left.extend(if and { is2 } else { is_not2 });
                let facts = if and { (left, vec![]) } else { (vec![], left) };
                if !inner.is_empty() {
                    // the right side calls something, and may only do so if the left side leaves it open
                    let i = b.local("both", ir::Ty::Bool);
                    let line = x.at.line;
                    out.push(ir::Stmt { line, kind: ir::St::Let(i, a) });
                    inner.push(ir::Stmt { line, kind: ir::St::Let(i, c) });
                    let ask = if and { I::Local(i) } else { I::Not(Box::new(I::Local(i))) };
                    out.push(ir::Stmt { line, kind: ir::St::If(ask, inner, vec![]) });
                    a = I::Local(i);
                    return Ok((a, facts));
                }
                Ok((if and { I::And(Box::new(a), Box::new(c)) } else { I::Or(Box::new(a), Box::new(c)) }, facts))
            }
            _ => {
                let mut g = self.expr(b, x, out)?;
                b.settle(&mut g, out, x.at.line);
                match g.ty {
                    Ty::Bool => Ok((g.x, (vec![], vec![]))),
                    Ty::Link(_) | Ty::Maybe(_) => {
                        self.asks(&g.ty, x.at)?;
                        let kinds = self.kinds_of(&g.ty);
                        Ok((I::Exists(Box::new(g.x), kinds), (g.path.into_iter().collect(), vec![])))
                    }
                    _ => {
                        let g = self.value(b, x, out)?;
                        fail(format!("a yes or no is needed here, but this is {}", g.ty.show()), x.at)
                    }
                }
            }
        }
    }
    pub(super) fn must_be_here(&self, b: &Body, on: &Expr, g: &Got, at: At) -> Res<()> {
        let name = text(on);
        if matches!(g.ty, Ty::Link(_)) && g.path.is_none() || g.path.as_ref().is_some_and(|p| b.here.contains(p)) {
            return Ok(());
        }
        let is_local = b.vars.iter().any(|v| *v.0 == *name);
        fail(
            if matches!(on.kind, Ex::Call(..)) {
                format!("{name} may find nobody. Keep what it gives back with \"let\", and check that first")
            } else if g.path.is_none() {
                format!("{name} may be missing. Keep it with \"let\", and check that first")
            } else if is_local && matches!(g.ty, Ty::Link(_)) && b.fun.kind == FunKind::Task {
                format!(
                    "{name} may be gone by now, because time has passed. Write \"needs {name}\" to end with it, or check \"if {name}\""
                )
            } else {
                format!("{name} may be missing. Check it first with \"if {name}\"")
            },
            at,
        )
    }
}

impl<'a> Body<'a> {
    /// Fields with these names may have changed, whoever has them.
    pub(super) fn forget(&mut self, names: &Names) {
        if names.is_empty() {
            return;
        }
        self.sets.extend(names.iter().cloned());
        self.here.retain(|h| !leads_through(h, names))
    }
}
/// Whether a path such as `self.foe.hero` goes through a field with one of these names.
fn leads_through(path: &str, names: &Names) -> bool {
    path.split('.').skip(1).any(|p| names.contains(p))
}

#[cfg(test)]
mod loop_tests {
    use super::Res;
    use crate::check::look_at;
    use std::cell::Cell;

    thread_local! {
        pub(super) static FROM_SCRATCH: Cell<bool> = const { Cell::new(false) };
        pub(super) static PASSES: Cell<usize> = const { Cell::new(0) };
    }

    fn run(src: &str, fresh: bool) -> (Res<String>, usize) {
        PASSES.set(0);
        FROM_SCRATCH.set(fresh);
        // on this thread, because that is where the two above are
        let result = look_at(&src.into(), true).map(|p| crate::c::write(&p, "loops.jk"));
        FROM_SCRATCH.set(false);
        (result, PASSES.get())
    }

    #[test]
    fn losing_a_link_at_each_depth_does_not_double_the_work() {
        // Start small so even a regression fails promptly. Count checks instead of timing the machine.
        for n in [5, 10, 21, 49] {
            let enter = "if peer { while peer {\n".repeat(n);
            let leave = "peer = none\n} }\n".repeat(n);
            let src = format!("object A {{\n peer: A?\n on update {{\n{enter}{leave} }}\n}}");
            let (got, passes) = run(&src, false);
            assert!(got.is_ok(), "{n}: {got:?}");
            assert!((n..=n * (n + 3) / 2).contains(&passes), "{n} loops took {passes} passes");
            if n <= 10 {
                let (old, before) = run(&src, true);
                assert_eq!(before, (2 << n) - 2);
                assert_eq!(got, old);
            }
        }
    }

    #[test]
    fn retrying_an_outer_loop_gives_the_same_code_or_the_same_error() {
        let game = "part P { x = 0 }
object A {
    a: A?
    b: A?
    n = 0
    xs: list of A
    ps: list of P
    on update {
        if a and b {
            for each i in 1 to 2 {
                if a { LOOP { BODY } }
                b = none
            }
        }
    }
}";
        let heads = ["while a", "for each j in 1 to 2", "for each j in all(A)", "for each j in xs", "for each j in ps"];
        for head in heads {
            for (body, ok) in [
                ("a = none", true),
                ("a = none\n continue", true),
                ("a.n += 1\n a = none\n break", true),
                ("b.n += 1\n a = none", false),
            ] {
                let src = game.replace("LOOP", head).replace("BODY", body);
                let (got, _) = run(&src, false);
                assert_eq!(got.is_ok(), ok, "{src}: {got:?}");
                assert_eq!(got, run(&src, true).0, "{src}");
            }
        }
    }

    #[test]
    fn replacing_a_needed_link_loses_the_guarantee_after_a_wait() {
        let game = "object A {
    a: A?
    n = 0
    task watch() {
        let peer = a
        needs a
        for each i in 1 to 2 {
            needs peer
            for each j in 1 to 2 { peer = make A }
            CHECK
            wait 1s
            peer.n += 1
        }
    }
}";
        for instruction in ["", "needs peer"] {
            let src = game.replace("CHECK", instruction);
            let (got, _) = run(&src, false);
            assert_eq!(got.is_ok(), !instruction.is_empty(), "{src}: {got:?}");
            assert_eq!(got, run(&src, true).0);
        }
    }
}
