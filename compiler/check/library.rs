//! What Juke brings with it: `Body`, `Input`, `Stopwatch`, `Countdown`, `Boost` and `Flag`, and what lists can do.
use super::types::{Ty, one};
use super::{Checker, Known, Pre};
use crate::ir::{self, First, Place, Role, Store};
use crate::syntax::{At, Res};

pub(super) const LIB: [&str; 6] = ["Body", "Input", "Stopwatch", "Countdown", "Boost", "Flag"];

impl<'a> Checker<'a> {
    pub(super) fn library(&mut self, k: usize, name: &str, l: &'static str, from_at: At) -> Res<()> {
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
