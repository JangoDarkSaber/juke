//! One statement after the other to the form.
use super::expressions::text;
use super::library::{how_to_use, use_list};
use super::types::{Ty, one};
use super::{Body, Checker, Got, Pre, Sure, key_name};
use crate::ir::{self, Act, Op, Place, Role, Who};
use crate::syntax::{Ex, Expr, FunKind, Name, Over, Res, St, Stmt, fail};

impl<'a> Checker<'a> {
    pub(super) fn block(&mut self, b: &mut Body<'a>, all: &[Stmt]) -> Res<Vec<ir::Stmt>> {
        let vars = b.vars.len();
        let mut out = vec![];
        b.returned = false;
        let Some(first) = all.first() else { return Ok(out) };
        self.deeper(first.at)?;
        for s in all {
            if b.returned {
                return fail("this line can never run", s.at);
            }
            self.stmt(b, s, &mut out)?
        }
        b.vars.truncate(vars);
        self.deep -= 1;
        Ok(out)
    }
    fn stmt(&mut self, b: &mut Body<'a>, s: &Stmt, out: &mut Pre) -> Res<()> {
        let line = s.at.line;
        let put = |out: &mut Pre, kind| out.push(ir::Stmt { line, kind });
        match &s.kind {
            St::Let(n, x) => {
                let g = self.value(b, x, out)?;
                if let Ty::New(t) = &g.ty {
                    let how = format!("{t}(...) is for a list. Write it into add(...), or behind sprites[3] =");
                    return fail(how, x.at);
                }
                if let Some(item) = g.item {
                    // a name for a place in the list, and not a copy of what is there
                    let i = b.declare(self, n, g.ty, s.at)?;
                    b.lent.insert(i, (item.list, g.names));
                    put(out, ir::St::Let(i, item.at));
                    return Ok(());
                }
                let is_here = matches!(g.ty, Ty::Link(_));
                let i = b.declare(self, n, g.ty, s.at)?;
                // the name may have stood for somebody else further up
                b.here.remove(&**n);
                b.needed.remove(&**n);
                if is_here {
                    b.here.insert(n.to_string());
                }
                put(out, ir::St::Let(i, g.x))
            }
            St::Set(to, op, x) => {
                let t = self.expr(b, to, out)?;
                let name = text(to);
                if t.item.is_some() {
                    return self.set_item(b, (to, t), op, x, out);
                }
                if t.tuning {
                    return fail(format!("{name} is a tuning value. Code can read it, but not change it"), s.at);
                }
                let role = |p: &Place| self.out.kinds[p.at[0].0].columns[p.at[0].1].role;
                let from_world =
                    |p: &Place| matches!(role(p), Role::Ground | Role::Direction | Role::Jump | Role::Dash);
                if !matches!(t.ty, Ty::Part(_)) && t.place.as_ref().is_some_and(from_world) {
                    return fail(
                        format!("{name} comes from the world outside. Code can read it, but not change it"),
                        s.at,
                    );
                }
                if let Ty::Lib(l) = t.ty {
                    return fail(format!("{name} is {}. Use it with {}", one(l), how_to_use(l)), s.at);
                }
                if matches!(t.ty, Ty::Part(_)) {
                    return fail(format!("{name} belongs to its object, so it cannot be replaced"), s.at);
                }
                if let Ty::List(_) = t.ty {
                    return fail(format!("{name} is a list. {}", use_list(&t.ty)), s.at);
                }
                // what a call gives back is in a local as well, but it has no name, so nobody could see the change
                let named = |x: &ir::Expr| matches!(x, ir::Expr::Local(i) if b.vars.iter().any(|v| v.2 == *i));
                let local = if let ir::Expr::Local(i) = t.x { Some(i).filter(|_| named(&t.x)) } else { None };
                let axis =
                    if let ir::Expr::Axis(v, i) = &t.x { Some((v.clone(), *i)).filter(|_| named(v)) } else { None };
                if t.place.is_none() && local.is_none() && axis.is_none() {
                    return fail("this cannot be changed", s.at);
                }
                let mut t = t;
                let n = out.len();
                let mut v = self.value(b, x, out)?;
                if out.len() > n {
                    // the right side calls something. What stands on the left was meant before that
                    if let Some(Place { who: Who::Link(l), .. }) = &mut t.place
                        && !matches!(**l, ir::Expr::Local(_))
                    {
                        let i = b.local("who", ir::Ty::Link);
                        let link = std::mem::replace(&mut **l, ir::Expr::Local(i));
                        out.insert(n, ir::Stmt { line, kind: ir::St::Let(i, link) })
                    }
                    if *op != "=" && t.place.is_some() {
                        b.keep_order(&mut t, out, n, line)
                    }
                }
                let op = match *op {
                    "+=" => Some(Op::Add),
                    "-=" => Some(Op::Sub),
                    "*=" => Some(Op::Mul),
                    "/=" => Some(Op::Div),
                    _ => None,
                };
                if let Some(op) = op {
                    v = self.arithmetic(op, t.clone(), v, s.at)?;
                }
                self.fits(&t.ty, &v.ty, x.at, &name)?;
                // A field of the same object can be known under another name.
                if t.place.is_some() && t.ty.who().is_some() {
                    b.forget(&name.rsplit('.').next().map(Name::from).into_iter().collect())
                }
                if let Some(p) = &t.path {
                    b.here.remove(p);
                    b.needed.remove(p);
                    if matches!(v.ty, Ty::Link(_)) {
                        b.here.insert(p.clone());
                    }
                }
                if let Some(i) = local {
                    put(out, ir::St::Let(i, v.x));
                    return Ok(());
                }
                if let Some((l, i)) = axis.filter(|_| t.place.is_none()) {
                    let ir::Expr::Local(l) = *l else { unreachable!() };
                    let new = std::array::from_fn(|j| {
                        if i == j { v.x.clone() } else { ir::Expr::Axis(Box::new(ir::Expr::Local(l)), j) }
                    });
                    put(out, ir::St::Let(l, ir::Expr::Vec(Box::new(new))));
                    return Ok(());
                }
                let place = t.place.expect("place");
                self.moves(&place, out, line);
                put(out, if matches!(t.ty, Ty::Vec(..)) { ir::St::SetVec(place, v.x) } else { ir::St::Set(place, v.x) })
            }
            St::If(c, yes, no) => {
                let (x, (is, is_not)) = self.condition(b, c, out)?;
                let (before, needed) = (b.here.clone(), b.needed.clone());
                b.here.extend(is);
                let yes = self.block(b, yes)?;
                let (yes_here, yes_left) = (std::mem::replace(&mut b.here, before), b.returned);
                let yes_needed = std::mem::replace(&mut b.needed, needed);
                b.here.extend(is_not);
                let no = self.block(b, no)?;
                let no_left = b.returned;
                match (yes_left, no_left) {
                    (true, false) => {}
                    (false, true) => (b.here, b.needed) = (yes_here, yes_needed),
                    _ => {
                        b.here.retain(|h| yes_here.contains(h));
                        b.needed.retain(|h| yes_needed.contains(h))
                    }
                }
                b.returned = yes_left && no_left;
                put(out, ir::St::If(x, yes, no))
            }
            St::Return(x) => {
                let v = x.as_ref().map(|x| self.value(b, x, out)).transpose()?;
                if v.is_some() && b.fun.kind != FunKind::Function {
                    return fail("only a function can give something back", s.at);
                }
                if v.as_ref().is_some_and(|v| matches!(v.ty, Ty::Item(_) | Ty::New(_))) {
                    let how =
                        "a part of a list stays there, so it cannot be given back. Give back what is needed of it";
                    return fail(how, s.at);
                }
                // a link that it gives back may be gone when someone looks at it again, and that is asked there
                let ty = v.as_ref().map(|v| v.ty.clone());
                let show = |t: &Option<Ty>| t.as_ref().map_or("nothing".into(), Ty::show);
                let both = match (&b.gives, &ty) {
                    (None, _) => Some(ty.clone()),
                    (Some(Some(a)), Some(b)) => a.or(b).map(Some),
                    (Some(a), b) => (a == b).then(|| b.clone()),
                };
                let Some(both) = both else {
                    let other = show(b.gives.as_ref().expect("an earlier return"));
                    return fail(format!("this gives back {}, and another line gives back {other}", show(&ty)), s.at);
                };
                // the function may call itself further down
                self.done.get_mut(&(b.seat.clone(), key_name(b.fun))).expect("started").1 = both.clone();
                b.gives = Some(both);
                b.returned = true;
                put(out, ir::St::Return(v.map(|v| v.x)))
            }
            St::Wait(x) => {
                if b.fun.kind != FunKind::Task {
                    return fail("only a task can wait", s.at);
                }
                if let Ex::Call(f, args) = &x.kind
                    && let Ex::Dot(on, name) = &f.kind
                    && &**name == "slide"
                {
                    let body = self.expr(b, on, out)?;
                    let (Ty::Lib("Body"), Some(place)) = (&body.ty, &body.place) else {
                        return fail("only a Body can slide", x.at);
                    };
                    if !matches!(place.who, Who::Me) {
                        return fail("a task can only slide the body of its own object", x.at);
                    }
                    let first = place.at[0].1;
                    let args = self.args(b, name, args, &[Ty::Vec(1, 0), Ty::Num(0, 1)], x.at, out)?;
                    let [distance, time]: [ir::Expr; 2] = args.try_into().expect("two");
                    let state = [ir::Ty::Count, ir::Ty::Count, ir::Ty::Vec, ir::Ty::Num, ir::Ty::Num]
                        .map(|t| b.local("slide", t));
                    put(out, ir::St::Slide { distance, time, body: first, state })
                } else {
                    let v = self.value(b, x, out)?;
                    self.fits(&Ty::Num(0, 1), &v.ty, x.at, "wait")?;
                    put(out, ir::St::Wait(v.x))
                }
                b.lent.clear();
                let needed = b.needed.clone();
                b.here.retain(|h| needed.contains(h));
            }
            St::Needs(x) => {
                if b.fun.kind != FunKind::Task {
                    return fail("only a task can need someone", s.at);
                }
                let g = self.expr(b, x, out)?;
                let (Ty::Link(_) | Ty::Maybe(_)) = &g.ty else {
                    return fail(format!("needs takes someone, but this is {}", g.ty.show()), x.at);
                };
                let Some(path) = &g.path else {
                    return fail(format!("needs takes a name. Keep {} with \"let\", and need that", text(x)), x.at);
                };
                if b.needed.len() >= 4 && !b.needed.contains(path) {
                    return fail("a task can need four others at most", s.at);
                }
                b.here.insert(path.clone());
                // a field can change its mind, a local cannot
                if let ir::Expr::Local(_) = g.x {
                    b.needed.insert(path.clone());
                }
                let kinds = self.kinds_of(&g.ty);
                put(out, ir::St::Needs(g.x, kinds))
            }
            St::Start(x) | St::Stop(x) => {
                let is_start = matches!(s.kind, St::Start(_));
                let word = if is_start { "start" } else { "stop" };
                let (f, args) = match &x.kind {
                    Ex::Call(f, args) if is_start => (&**f, &args[..]),
                    Ex::Name(_) | Ex::Dot(..) if !is_start => (x, &[][..]),
                    _ if is_start => return fail("start takes a task, as in start attack(player)", x.at),
                    _ => return fail("stop takes the name of a task, as in stop attack", x.at),
                };
                let (who, seats, name, _) = self.target(b, f, None, out)?;
                let mut to = vec![];
                let mut params: Vec<Ty> = vec![];
                for seat in &seats {
                    let Some(g) = self.things[&seat.thing].funs.iter().find(|g| g.name == name) else {
                        return fail(format!("{} has no task called {name}", seat.thing), f.at);
                    };
                    if g.kind != FunKind::Task {
                        return fail(format!("{name} is not a task, so {word} does not work with it"), f.at);
                    }
                    let full = format!("{}{name}", seat.prefix);
                    let i = self.out.kinds[seat.kind].tasks.iter().position(|t| *t.name == *full).expect("task");
                    to.push((seat.kind, i));
                    params = g.params.iter().map(|p| self.ty(&p.1)).collect::<Res<_>>()?
                }
                let args = if is_start { self.args(b, &name, args, &params, x.at, out)? } else { vec![] };
                put(out, ir::St::Do(if is_start { Act::Start(who, to, args) } else { Act::Stop(who, to) }))
            }
            St::Do(x) if matches!(x.kind, Ex::Make(..)) => {
                self.expr(b, x, out)?;
            }
            St::Do(x) => {
                let Ex::Call(..) = &x.kind else { return fail("this does nothing", s.at) };
                self.call(b, x, out, false)?;
            }
            St::Destroy(x) => {
                let g = self.value(b, x, out)?;
                if g.ty.who().is_none() {
                    return fail(format!("destroy takes an object, but this is {}", g.ty.show()), x.at);
                }
                self.must_be_here(b, x, &g, x.at)?;
                put(out, ir::St::Do(Act::Destroy(g.x)))
            }
            St::Break | St::Continue => {
                let sure = (b.here.clone(), b.needed.clone());
                let is_break = matches!(s.kind, St::Break);
                let Some(l) = b.loops.last_mut() else { return fail("there is no loop around this", s.at) };
                if is_break {
                    l.left.push(sure)
                } else {
                    l.again.push(sure)
                }
                b.returned = true;
                put(out, if is_break { ir::St::Break } else { ir::St::Continue })
            }
            St::While(c, body) => {
                let forever = matches!(&c.kind, Ex::Name(n) if &**n == "true");
                if forever && !has(body, &|s| matches!(s, St::Wait(_) | St::Break | St::Return(_))) {
                    return fail("this loop never ends. Give it a wait, a break or a return", s.at);
                }
                if has(body, &|s| matches!(s, St::Wait(_))) {
                    b.lent.clear()
                }
                let (mut is_not, mut after) = (vec![], Sure::default());
                let ((pre, x, body), leaves) = self.again(b, s.at, |c2, b| {
                    let mut pre = vec![];
                    let (x, (is, not)) = c2.condition(b, c, &mut pre)?;
                    is_not = not;
                    after = (b.here.clone(), b.needed.clone());
                    b.here.extend(is);
                    Ok((pre, x, c2.block(b, body)?))
                })?;
                b.here.retain(|h| after.0.contains(h));
                b.needed.retain(|h| after.1.contains(h));
                if !leaves {
                    b.here.extend(is_not)
                }
                b.returned = forever && !leaves;
                put(out, ir::St::While(pre, x, body))
            }
            St::Each(n, Over::Count(from, to), body) => {
                let mut ends =
                    self.args(b, "to", &[from.clone(), to.clone()], &[Ty::Num(0, 0), Ty::Num(0, 0)], s.at, out)?;
                let (to, from) = (ends.pop().expect("two"), ends.pop().expect("two"));
                if has(body, &|s| matches!(s, St::Wait(_))) {
                    b.lent.clear()
                }
                let ((item, body), _) = self.again(b, s.at, |c, b| {
                    let item = b.declare(c, n, Ty::Num(0, 0), s.at)?;
                    let body = c.block(b, body)?;
                    b.vars.pop();
                    Ok((item, body))
                })?;
                let state =
                    [item, b.local("from", ir::Ty::Num), b.local("to", ir::Ty::Num), b.local("n", ir::Ty::Count)];
                put(out, ir::St::Count { from, to, state, body })
            }
            St::Each(n, over, body) => {
                if has(body, &|s| matches!(s, St::Wait(_))) {
                    let how = "this loop goes through everyone at one moment, so it cannot wait. Count with \"1 to 5\", or use while";
                    return fail(how, s.at);
                }
                let (list, ty) = match over {
                    Over::All(t) => (None, self.ty(t)?),
                    Over::List(x) => {
                        let g = self.expr(b, x, out)?;
                        let Ty::List(t) = g.ty.clone() else {
                            return fail(
                                format!(
                                    "for each goes through a list, all(...) or 1 to 5, but this is {}",
                                    g.ty.show()
                                ),
                                x.at,
                            );
                        };
                        if let Ty::Part(t) = *t {
                            let (list, names) = b.lend(g, out, line);
                            let (item, body) = self
                                .again(b, s.at, |c, b| {
                                    let item = b.declare(c, n, Ty::Item(t.clone()), s.at)?;
                                    b.lent.insert(item, (list.clone(), names.clone()));
                                    let body = c.block(b, body)?;
                                    b.vars.pop();
                                    Ok((item, body))
                                })?
                                .0;
                            put(out, ir::St::Items { item, list, body });
                            return Ok(());
                        }
                        (g.place, *t)
                    }
                    Over::Count(..) => unreachable!("above"),
                };
                if let (Over::All(t), false) = (over, matches!(ty, Ty::Link(_))) {
                    return fail("all takes an object or a part, as in all(Gem)", t.at);
                }
                if let Ty::Link(_) = ty {
                    self.asks(&ty, s.at)?
                }
                let kinds = self.kinds_of(&ty);
                let ((item, body), _) = self.again(b, s.at, |c, b| {
                    let item = b.declare(c, n, ty.clone(), s.at)?;
                    if let Ty::Link(_) = ty {
                        b.here.insert(n.to_string());
                    }
                    let body = c.block(b, body)?;
                    b.vars.pop();
                    b.here.remove(&**n);
                    Ok((item, body))
                })?;
                put(
                    out,
                    match list {
                        Some(list) => ir::St::Each { item, list, kinds, body },
                        None => ir::St::All { item, kinds, body },
                    },
                )
            }
        }
        Ok(())
    }
    /// `sprites[3].x = 1m`, `starts[group] += 1` and `sprites[3] = Sprite(image: 2)`.
    fn set_item(&mut self, b: &mut Body<'a>, (to, mut t): (&Expr, Got), op: &str, x: &Expr, out: &mut Pre) -> Res<()> {
        let (name, line) = (text(to), to.at.line);
        let item = t.item.clone().expect("item");
        if let Ty::Item(n) = &t.ty {
            if !matches!(to.kind, Ex::At(..)) {
                let how = format!(
                    "{name} stands for something in a list. Change its fields, or write to its place, as in sprites[3] ="
                );
                return fail(how, to.at);
            }
            if op != "=" {
                return fail(format!("{op} needs numbers, but {name} is {}", t.ty.show()), to.at);
            }
            let values = self.whole(b, n, x, out)?;
            out.push(ir::Stmt { line, kind: ir::St::PutItem { list: item.list, at: Some(item.at), values } });
            return Ok(());
        }
        let op = match op {
            "+=" => Some(Op::Add),
            "-=" => Some(Op::Sub),
            "*=" => Some(Op::Mul),
            "/=" => Some(Op::Div),
            _ => None,
        };
        if op.is_some() {
            b.settle(&mut t, out, line)
        }
        let mut v = self.value(b, x, out)?;
        let ty = t.ty.clone();
        if let Some(op) = op {
            v = self.arithmetic(op, t, v, to.at)?
        }
        self.fits(&ty, &v.ty, x.at, &name)?;
        if ty.who().is_some() {
            b.forget(&name.rsplit('.').next().map(Name::from).into_iter().collect())
        }
        let kind = if matches!(ty, Ty::Vec(..)) { ir::St::SetItemVec(item, v.x) } else { ir::St::SetItem(item, v.x) };
        out.push(ir::Stmt { line, kind });
        Ok(())
    }
}
/// Whether something like this is in here, at any depth.
pub(super) fn has(b: &[Stmt], what: &dyn Fn(&St) -> bool) -> bool {
    b.iter().any(|s| {
        what(&s.kind)
            || match &s.kind {
                St::If(_, a, b) => has(a, what) || has(b, what),
                St::While(_, b) | St::Each(_, _, b) => has(b, what),
                _ => false,
            }
    })
}
