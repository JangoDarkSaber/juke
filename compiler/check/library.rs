//! What Juke brings with it: `Body`, `Input`, `Stopwatch`, `Countdown`, `Boost` and `Flag`, what vectors and lists can do, and
//! functions such as `min` and `say`.
use super::places::constant;
use super::types::{Ty, one};
use super::{Body, Call, Checker, Got, Known, Pre};
use crate::ir::{self, Act, First, Place, Role, Store, Who};
use crate::syntax::{At, Expr, Field, FunKind, Name, Res, fail};

pub(super) const LIB: [&str; 6] = ["Body", "Input", "Stopwatch", "Countdown", "Boost", "Flag"];
/// Functions that everybody can call. They are only taken as functions: a field can be called `max`.
pub(super) const BUILT: [&str; 7] = ["min", "max", "lerp", "vec", "say", "cue", "all"];
const PLAIN: Ty = Ty::Num(0, 0);
const TIME: Ty = Ty::Num(0, 1);

impl<'a> Checker<'a> {
    /// `body: Body(radius: 0.5m)`, for an object or a part.
    pub(super) fn library_field(
        &mut self,
        k: usize,
        f: &Field,
        full: &str,
        l: &'static str,
        tuning: &[(Name, Ty, ir::Expr)],
    ) -> Res<()> {
        let ty = Ty::Lib(l);
        if let Some(v) = &f.value {
            return fail(format!("{} starts by itself, so it needs no value", one(l)), v.at);
        }
        if matches!(l, "Body" | "Input") && self.fields.iter().any(|(k2, f)| k2.0 == k && f.ty == ty) {
            return fail(format!("{} already has {}", self.kinds[k], one(l)), f.at);
        }
        self.library(k, full, l, f.at)?;
        for (n, x) in &f.given {
            let (got, v) = constant(x, tuning)?;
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
        Ok(())
    }
    fn library(&mut self, k: usize, name: &str, l: &'static str, from_at: At) -> Res<()> {
        let zero = First::Num(0.0);
        let no = First::Bool(false);
        let all: &[(&str, Ty, First, Role)] = match l {
            "Body" => &[
                (".velocity", Ty::Vec(1, -1), zero, Role::Velocity),
                (".gravity", Ty::Num(1, -2), zero, Role::Gravity),
                (".on_ground", Ty::Bool, First::Bool(true), Role::Ground),
                (".push", Ty::Vec(1, 0), zero, Role::Push),
                (".moves", Ty::Bool, no, Role::Moves),
                (".place", Ty::Vec(1, 0), zero, Role::Place),
                (".radius", Ty::Num(1, 0), zero, Role::Radius),
            ],
            "Input" => &[
                (".direction", Ty::Vec(0, 0), zero, Role::Direction),
                (".jump", Ty::Lib("Button"), no, Role::Jump),
                (".dash", Ty::Lib("Button"), no, Role::Dash),
            ],
            _ => &[("", Ty::Lib("clock"), zero, Role::Own)],
        };
        let at = self.out.kinds[k].columns.len();
        for (n, ty, first, role) in all.iter().cloned() {
            if n.is_empty() {
                let (store, first) = match l {
                    "Stopwatch" => (Store::Tick, First::Never),
                    "Countdown" => (Store::Tick, First::Num(0.0)),
                    _ => (Store::Effects, First::Empty),
                };
                self.out.kinds[k].columns.push(ir::Column {
                    name: name.into(),
                    store,
                    first,
                    tuning: false,
                    shown: one(l),
                    role,
                    line: from_at.line,
                });
                continue;
            }
            let from = self.out.kinds[k].columns.len();
            let store = if matches!(ty, Ty::Lib(_)) { Ty::Bool } else { ty.clone() };
            self.column(k, format!("{name}{n}"), store, first, false, from_at)?;
            for c in &mut self.out.kinds[k].columns[from..] {
                c.role = role
            }
            self.fields.get_mut(&(k, format!("{name}{n}"))).expect("field").ty = ty
        }
        self.fields.insert((k, name.into()), Known { ty: Ty::Lib(l), at, list: None, tuning: false });
        Ok(())
    }
    /// `min(a, b)`, `say("...")` and the others that everybody can call.
    pub(super) fn built_in(&mut self, b: &mut Body<'a>, call: &Call, out: &mut Pre) -> Res<Option<Got>> {
        use ir::Expr as I;
        let Call { n, args, at, .. } = *call;
        let line = at.line;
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
        Ok(Some(match (&**n, got.len()) {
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
                act(out, line, Act::Say(all[0].clone()));
                return Ok(None);
            }
            ("cue", 1) if got[0].ty == Ty::Text => {
                act(out, line, Act::Cue(all[0].clone()));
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
        }))
    }
    /// `velocity.length()`.
    pub(super) fn on_vector(&mut self, b: &mut Body<'a>, g: Got, call: &Call, out: &mut Pre) -> Res<Option<Got>> {
        use ir::Expr as I;
        let Call { n, args, at, .. } = *call;
        self.args(b, n, args, &[], at, out)?;
        Ok(Some(match &**n {
            "is_zero" => Got::new(Ty::Bool, I::IsZero(Box::new(g.x))),
            "normalized" => Got::new(Ty::Vec(0, 0), I::Normalized(Box::new(g.x))),
            "length" => {
                let Ty::Vec(m, s) = g.ty else { unreachable!() };
                Got::new(Ty::Num(m, s), I::Far(Box::new(g.x)))
            }
            _ => return fail(format!("{} has no function called {n}", g.ty.show()), at),
        }))
    }
    /// `gems.add(gem)`, for a list of what comes behind it.
    pub(super) fn on_list(
        &mut self,
        b: &mut Body<'a>,
        (g, of): (Got, Box<Ty>),
        call: &Call,
        out: &mut Pre,
    ) -> Res<Option<Got>> {
        use ir::Expr as I;
        let Call { n, args, at, wanted } = *call;
        let line = at.line;
        let is_part = matches!(*of, Ty::Part(_));
        // Parts belong to their list. So whoever changes it makes them, copies them or throws them away
        if let Ty::Part(t) = &*of {
            self.may_use(t, "", at)?
        }
        let how = use_list(&g.ty);
        let want: &[Ty] = match &**n {
            "add" if is_part => {
                let (Ty::Part(t), [x]) = (&*of, args) else {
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
            line,
            match &**n {
                "add" => Act::Add(place, args.remove(0)),
                "remove" => Act::Remove(place, args.remove(0)),
                "resize" => Act::Resize(place, args.remove(0)),
                _ => Act::Empty(place),
            },
        );
        Ok(None)
    }
    /// `pause.start(1s)`.
    pub(super) fn on_library(
        &mut self,
        b: &mut Body<'a>,
        (g, l): (Got, &'static str),
        call: &Call,
        out: &mut Pre,
    ) -> Res<Option<Got>> {
        use ir::Expr as I;
        let Call { n, args, at, wanted } = *call;
        let line = at.line;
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
                return fail(format!("{} has no function called {n}. Use it with {}", one(l), how_to_use(l)), at);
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
        act(out, line, a);
        Ok(None)
    }
    /// `wait body.slide(2m * input.direction, 0.3s)`: what the task does until it goes on.
    pub(super) fn slide(&mut self, b: &mut Body<'a>, on: &Expr, call: &Call, out: &mut Pre) -> Res<ir::St> {
        let Call { n, args, at, .. } = *call;
        let body = self.expr(b, on, out)?;
        let (Ty::Lib("Body"), Some(place)) = (&body.ty, &body.place) else {
            return fail("only a Body can slide", at);
        };
        if !matches!(place.who, Who::Me) {
            return fail("a task can only slide the body of its own object", at);
        }
        let first = place.at[0].1;
        let args = self.args(b, n, args, &[Ty::Vec(1, 0), Ty::Num(0, 1)], at, out)?;
        let [distance, time]: [ir::Expr; 2] = args.try_into().expect("two");
        let state = [ir::Ty::Count, ir::Ty::Count, ir::Ty::Vec, ir::Ty::Num, ir::Ty::Num].map(|t| b.local("slide", t));
        Ok(ir::St::Slide { distance, time, body: first, state })
    }
    /// A body that gameplay code moves has to be moved from then on.
    pub(super) fn moves(&self, p: &Place, out: &mut Pre, line: u32) {
        let role = |a: &(usize, usize)| self.out.kinds[a.0].columns[a.1].role;
        if p.at.iter().any(|a| matches!(role(a), Role::Velocity | Role::Gravity)) {
            let at = |k: usize| self.out.kinds[k].columns.iter().position(|c| c.role == Role::Moves).expect("body");
            let to = Place { who: p.who.clone(), at: p.at.iter().map(|a| (a.0, at(a.0))).collect() };
            out.push(ir::Stmt { line, kind: ir::St::Set(to, ir::Expr::Bool(true)) })
        }
    }
}
pub(super) fn use_list(t: &Ty) -> &'static str {
    match t {
        Ty::List(t) if matches!(**t, Ty::Part(_)) => {
            "Go through it with for each, or use [ ], add(...), resize(...), clear() and count"
        }
        Ty::List(t) if !matches!(**t, Ty::Link(_)) => {
            "Go through it with for each, or use [ ], add(...), remove(...), has(...), resize(...), clear() and count"
        }
        _ => "Go through it with for each, or use add(...), remove(...), has(...), clear() and count",
    }
}
pub(super) fn how_to_use(l: &str) -> &'static str {
    match l {
        "Flag" => "hold() and is_on()",
        "Boost" => "add(...), hold(...) and amount()",
        "Stopwatch" => "restart(), clear() and within(...)",
        "Countdown" => "start(...) and finished()",
        "Button" => "pressed",
        "Input" => "direction, jump and dash",
        _ => "run(...), slide(...), place, radius, velocity, gravity and on_ground",
    }
}
/// Something that is done, and gives nothing back.
fn act(out: &mut Pre, line: u32, a: Act) {
    out.push(ir::Stmt { line, kind: ir::St::Do(a) })
}
