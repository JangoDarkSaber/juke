//! Type and unit checker, and bytecode compiler, in one pass.
use crate::{syntax::*, vm};
use std::{
    cell::Cell,
    collections::{BTreeMap, BTreeSet, HashMap},
    rc::Rc,
};

pub type Name = Rc<str>;
/// A quantity is a set of powers of metres, seconds, degrees and radians, either single or a vector.
#[derive(Clone, PartialEq, Debug)]
pub enum Ty {
    Q([i8; 4], bool),
    Bool,
    Text,
    Nothing,
    Action,
    Result,
    Tween,
    Sleep,
    Slide,
    Ref(Name),
    Rec(&'static str),
    Handle(Name),
    Opt(Box<Ty>),
    Lib(Lib),
}
/// Things an object can remember that come with their own functions.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Lib {
    Stopwatch,
    Countdown,
    Boost,
    Flag,
}
impl Lib {
    const ALL: [(&'static str, Lib, &'static str); 4] = [
        ("Stopwatch", Lib::Stopwatch, "restart(), clear() and within(...)"),
        ("Countdown", Lib::Countdown, "start(...) and finished()"),
        ("Boost", Lib::Boost, "add(...) and amount()"),
        ("Flag", Lib::Flag, "hold() and is_on()"),
    ];
    fn about(self) -> (&'static str, &'static str) {
        Lib::ALL.iter().find(|l| l.1 == self).map(|l| (l.0, l.2)).unwrap()
    }
    /// What a function takes and returns, and whether it changes the value.
    fn method(self, n: &str) -> Option<(&'static [Ty], Ty, HostFn, bool)> {
        const TIME: &[Ty] = &[SECONDS];
        const BOOST: &[Ty] = &[Ty::Text, F32, SECONDS];
        Some(match (self, n) {
            (Lib::Stopwatch, "restart") => (&[], Ty::Nothing, HostFn::Restart, true),
            (Lib::Stopwatch, "clear") => (&[], Ty::Nothing, HostFn::Clear, true),
            (Lib::Stopwatch, "within") => (TIME, Ty::Bool, HostFn::Within, false),
            (Lib::Countdown, "start") => (TIME, Ty::Nothing, HostFn::Begin, true),
            (Lib::Countdown, "finished") => (&[], Ty::Bool, HostFn::Finished, false),
            (Lib::Boost, "add") => (BOOST, Ty::Nothing, HostFn::AddBoost, true),
            (Lib::Boost, "amount") => (&[], F32, HostFn::Amount, false),
            (Lib::Flag, "hold") => (&[], Ty::Nothing, HostFn::Hold, true),
            (Lib::Flag, "is_on") => (&[], Ty::Bool, HostFn::IsOn, false),
            _ => return None,
        })
    }
}
const fn q(l: i8, t: i8) -> Ty {
    Ty::Q([l, t, 0, 0], false)
}
const F32: Ty = q(0, 0);
const SECONDS: Ty = q(0, 1);
const VEC3: Ty = Ty::Q([0; 4], true);
const VELOCITY3: Ty = Ty::Q([1, -1, 0, 0], true);
const DISPLACEMENT3: Ty = Ty::Q([1, 0, 0, 0], true);
const NAMED: [(&str, Ty); 12] = [
    ("f32", F32),
    ("Seconds", SECONDS),
    ("Distance", q(1, 0)),
    ("Speed", q(1, -1)),
    ("Acceleration", q(1, -2)),
    ("Degrees", Ty::Q([0, 0, 1, 0], false)),
    ("Radians", Ty::Q([0, 0, 0, 1], false)),
    ("Vec3", VEC3),
    ("Displacement3", Ty::Q([1, 0, 0, 0], true)),
    ("Velocity3", Ty::Q([1, -1, 0, 0], true)),
    ("Acceleration3", Ty::Q([1, -2, 0, 0], true)),
    ("bool", Ty::Bool),
];
const UNITS: [(&str, Ty, f64); 7] = [
    ("s", SECONDS, 1.0),
    ("ms", SECONDS, 0.001),
    ("m", q(1, 0), 1.0),
    ("mps", q(1, -1), 1.0),
    ("mps2", q(1, -2), 1.0),
    ("deg", Ty::Q([0, 0, 1, 0], false), 1.0),
    ("rad", Ty::Q([0, 0, 0, 1], false), 1.0),
];
const BODY: &str = "CharacterBody";
const MISSING: &str = "This may be missing. Unwrap it first with \"else { return }\"";
const GONE: &str = "This object may be missing. Unwrap it first with \"else { return }\"";
const TUNING: &str = "Tuning values are read-only in gameplay code. Change the default or set an override";

fn named(n: &str) -> Option<Ty> {
    NAMED.iter().find(|x| x.0 == n).map(|x| x.1.clone())
}
/// Fields of the types that every host provides.
fn host_field(ty: &str, f: &str) -> Option<Ty> {
    Some(match (ty, f) {
        (BODY, "on_ground") | ("Button", "pressed") => Ty::Bool,
        (BODY, "velocity") => VELOCITY3,
        (BODY, "gravity") => q(1, -2),
        ("Input", "direction") => VEC3,
        ("Input", "move") => Ty::Rec("Stick"),
        ("Input", "jump" | "dash") => Ty::Rec("Button"),
        ("Stick", "x" | "y") => F32,
        _ => return None,
    })
}
fn host_type(n: &str) -> Option<&'static str> {
    [BODY, "Input", "Stick", "Button"].into_iter().find(|t| *t == n)
}

impl Ty {
    pub fn is_vec(&self) -> bool {
        matches!(self, Ty::Q(_, true))
    }
    pub fn show(&self) -> String {
        match self {
            Ty::Q(d, v) => NAMED.iter().find(|x| x.1 == *self).map(|x| x.0.to_string()).unwrap_or_else(|| {
                let parts: Vec<_> = ["m", "s", "deg", "rad"]
                    .iter()
                    .zip(d)
                    .filter(|x| *x.1 != 0)
                    .map(|(u, p)| if *p == 1 { u.to_string() } else { format!("{u}^{p}") })
                    .collect();
                format!("{}{}", if *v { "a vector of " } else { "" }, parts.join("·"))
            }),
            Ty::Bool => "bool".into(),
            Ty::Text => "text".into(),
            Ty::Nothing => "nothing".into(),
            Ty::Action => "a task that has not started".into(),
            Ty::Result => "Result".into(),
            Ty::Tween => "a tween".into(),
            Ty::Sleep => "a sleep".into(),
            Ty::Slide => "a slide".into(),
            Ty::Ref(n) => n.to_string(),
            Ty::Rec(n) => n.to_string(),
            Ty::Handle(n) => format!("Handle<{n}>"),
            Ty::Opt(t) => t.show() + "?",
            Ty::Lib(l) => l.about().0.into(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Op {
    Const,
    Load,
    Store,
    Pop,
    Dup,
    GetF,
    SetF,
    GetT,
    Comp,
    SetComp,
    Add,
    Sub,
    Mul,
    Div,
    VAdd,
    VSub,
    VMul,
    MulV,
    VDiv,
    Neg,
    VNeg,
    Not,
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
    Jmp,
    JFalse,
    JTrue,
    JNone,
    Call,
    Action,
    Host,
    Ret,
    Tween,
    Next,
    Sleep,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum HostFn {
    EaseOut,
    EaseIn,
    Vec3,
    Same,
    Lerp,
    Min,
    Max,
    Warn,
    IsZero,
    Normalized,
    Get,
    Spawn,
    Replace,
    Stop,
    IsErr,
    Move,
    Run,
    Slide,
    Restart,
    Clear,
    Within,
    Begin,
    Finished,
    AddBoost,
    Amount,
    Hold,
    IsOn,
    Start,
    OnStop,
}

#[derive(Default)]
pub struct Code {
    pub ops: Vec<(Op, u32)>,
    pub lines: Vec<u32>,
    pub consts: Vec<vm::Val>,
    pub names: Vec<Name>,
    pub calls: Vec<(Name, usize)>,
    pub hosts: Vec<(HostFn, usize)>,
}
impl std::fmt::Debug for Fun {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "fn {}", self.name)
    }
}
pub struct Fun {
    pub name: Name,
    pub code: Rc<Code>,
    pub deps: BTreeSet<Name>,
    uses: BTreeSet<Name>,
    calls: BTreeSet<Name>,
}
pub struct FieldInfo {
    pub name: Name,
    pub ty: Ty,
    pub value: Option<vm::Val>,
    pub from: Option<Name>,
    pub at: At,
}
pub struct StructInfo {
    pub name: Name,
    pub tuning: bool,
    pub fields: Vec<FieldInfo>,
}
impl StructInfo {
    pub fn field(&self, n: &str) -> Option<&FieldInfo> {
        self.fields.iter().find(|f| &*f.name == n)
    }
}
pub struct Handler {
    pub update: bool,
    pub fun: Name,
    pub ty: Name,
}
impl std::fmt::Debug for Prog {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("program")
    }
}
pub struct Prog {
    pub structs: Vec<StructInfo>,
    pub fns: BTreeMap<Name, Rc<Fun>>,
    pub handlers: Vec<Handler>,
}
impl Prog {
    pub fn strukt(&self, n: &str) -> Option<&StructInfo> {
        self.structs.iter().find(|s| &*s.name == n)
    }
}

struct Env<'a> {
    m: &'a Module,
    fields: HashMap<&'a str, Vec<(&'a str, Ty)>>,
    consts: HashMap<&'a str, (Ty, vm::Val)>,
}
impl<'a> Env<'a> {
    fn strukt(&self, n: &str) -> Option<&'a Struct> {
        self.m.structs.iter().find(|s| s.name == n)
    }
    fn is_tuning(&self, n: &str) -> bool {
        self.strukt(n).is_some_and(|s| s.tuning)
    }
    fn field(&self, s: &str, f: &str) -> Option<Ty> {
        self.fields.get(s)?.iter().find(|x| x.0 == f).map(|x| x.1.clone())
    }
    fn ty(&self, t: &TypeName) -> Res<Ty> {
        if t.name == "Handle" {
            let Some(a) = &t.arg else { return fail("Handle needs a type, as in Handle<Player>", t.at) };
            if self.strukt(&a.name).is_none() && a.name != BODY {
                return fail(format!("There is no type called {}", a.name), a.at);
            }
            return Ok(Ty::Handle(a.name.as_str().into()));
        }
        if let Some(q) = named(&t.name) {
            return Ok(q);
        }
        if self.strukt(&t.name).is_some() {
            return Ok(Ty::Ref(t.name.as_str().into()));
        }
        if let Some(h) = host_type(&t.name) {
            return Ok(Ty::Rec(h));
        }
        if let Some(l) = Lib::ALL.iter().find(|l| l.0 == t.name) {
            return Ok(Ty::Lib(l.1));
        }
        fail(format!("There is no type called {}", t.name), t.at)
    }
}

struct Local {
    name: String,
    ty: Ty,
    mutable: bool,
    slot: u32,
    epoch: u32,
}
/// Compiles one function, or one constant expression.
struct Unit<'a, 'b> {
    env: &'b Env<'a>,
    fun: Option<&'a Func>,
    code: Code,
    uses: BTreeSet<Name>,
    calls: BTreeSet<Name>,
    scopes: Vec<Vec<Local>>,
    slots: u32,
    epoch: u32,
    epochs: u32,
}

impl<'a, 'b> Unit<'a, 'b> {
    fn new(env: &'b Env<'a>, fun: Option<&'a Func>) -> Self {
        Unit {
            env,
            fun,
            code: Code::default(),
            uses: BTreeSet::new(),
            calls: BTreeSet::new(),
            scopes: vec![vec![]],
            slots: 0,
            epoch: 0,
            epochs: 0,
        }
    }
    fn is_async(&self) -> bool {
        self.fun.is_some_and(|f| f.is_async)
    }
    fn emit(&mut self, op: Op, a: u32, at: At) -> usize {
        self.code.ops.push((op, a));
        self.code.lines.push(at.line);
        self.code.ops.len() - 1
    }
    fn patch(&mut self, p: usize) {
        self.code.ops[p].1 = self.code.ops.len() as u32
    }
    fn constant(&mut self, v: vm::Val, at: At) {
        self.code.consts.push(v);
        let i = self.code.consts.len() as u32 - 1;
        self.emit(Op::Const, i, at);
    }
    fn named(&mut self, op: Op, n: &str, at: At) {
        self.code.names.push(n.into());
        let i = self.code.names.len() as u32 - 1;
        self.emit(op, i, at);
    }
    fn host(&mut self, f: HostFn, argc: usize, at: At) {
        self.code.hosts.push((f, argc));
        let i = self.code.hosts.len() as u32 - 1;
        self.emit(Op::Host, i, at);
    }
    fn find(&self, n: &str) -> Option<&Local> {
        self.scopes.iter().rev().find_map(|s| s.iter().find(|l| l.name == n))
    }
    fn declare(&mut self, n: &str, ty: Ty, mutable: bool, at: At) -> Res<u32> {
        if self.scopes.last().unwrap().iter().any(|l| l.name == n) {
            return fail(format!("{n} is already defined here"), at);
        }
        let (slot, epoch) = (self.slots, self.epoch);
        self.slots += 1;
        self.scopes.last_mut().unwrap().push(Local { name: n.into(), ty, mutable, slot, epoch });
        Ok(slot)
    }
    fn awaited(&mut self) {
        self.epochs += 1;
        self.epoch = self.epochs
    }
    fn want(&self, t: &Ty, w: &Ty, at: At, what: &str) -> Res<()> {
        if t == w {
            return Ok(());
        }
        if matches!(t, Ty::Opt(_)) {
            return fail(format!("{what} may be missing. Unwrap it first with \"else {{ return }}\""), at);
        }
        fail(format!("{what} needs {}, but this is {}", w.show(), t.show()), at)
    }
    fn numeric(&self, t: &Ty, at: At) -> Res<()> {
        match t {
            Ty::Opt(_) => fail(MISSING, at),
            Ty::Q(..) => Ok(()),
            _ => fail(format!("Expected a number or quantity, but this is {}", t.show()), at),
        }
    }
    fn arith(&mut self, op: char, a: &Ty, b: &Ty, at: At) -> Res<Ty> {
        self.numeric(a, at)?;
        self.numeric(b, at)?;
        let (Ty::Q(da, va), Ty::Q(db, vb)) = (a, b) else { unreachable!() };
        if op == '+' || op == '-' {
            if a != b {
                return fail(
                    if op == '+' {
                        format!("Cannot add {} to {}", b.show(), a.show())
                    } else {
                        format!("Cannot subtract {} from {}", b.show(), a.show())
                    },
                    at,
                );
            }
            self.emit(
                match (op, va) {
                    ('+', true) => Op::VAdd,
                    ('+', _) => Op::Add,
                    (_, true) => Op::VSub,
                    _ => Op::Sub,
                },
                0,
                at,
            );
            return Ok(a.clone());
        }
        if *vb && (op == '/' || *va) {
            return fail(if op == '/' { "Cannot divide by a vector" } else { "Cannot multiply two vectors" }, at);
        }
        self.emit(
            match (op, va, vb) {
                ('*', true, _) => Op::VMul,
                ('*', _, true) => Op::MulV,
                ('*', ..) => Op::Mul,
                (_, true, _) => Op::VDiv,
                _ => Op::Div,
            },
            0,
            at,
        );
        Ok(Ty::Q(
            std::array::from_fn(|i| if op == '*' { da[i].saturating_add(db[i]) } else { da[i].saturating_sub(db[i]) }),
            *va || *vb,
        ))
    }
    fn field(&mut self, t: &Ty, n: &str, at: At) -> Res<Ty> {
        match t {
            Ty::Opt(_) => return fail(GONE, at),
            Ty::Handle(o) => return fail(format!("Use .get() to reach the {o} behind this handle"), at),
            Ty::Q(d, true) => {
                if let Some(i) = ["x", "y", "z"].iter().position(|c| *c == n) {
                    self.emit(Op::Comp, i as u32, at);
                    return Ok(Ty::Q(*d, false));
                }
            }
            _ => {}
        }
        let host = match t {
            Ty::Rec(h) => Some(*h),
            Ty::Ref(r) => host_type(r),
            _ => None,
        };
        if let Some(h) = host {
            let Some(f) = host_field(h, n) else { return fail(format!("{h} has no field called {n}"), at) };
            self.named(Op::GetF, n, at);
            return Ok(f);
        }
        let Ty::Ref(s) = t else { return fail(format!("{} has no field called {n}", t.show()), at) };
        let Some(f) = self.env.field(s, n) else { return fail(format!("{s} has no field called {n}"), at) };
        if let Ty::Lib(l) = f {
            let (kind, use_with) = l.about();
            return fail(format!("{n} is a {kind}. Use it with {use_with}"), at);
        }
        self.uses.insert(format!("{s}.{n}").into());
        self.named(if self.env.is_tuning(s) { Op::GetT } else { Op::GetF }, n, at);
        Ok(f)
    }
    fn call(&mut self, args: &'a [Expr], want: &[Ty], at: At, label: &str) -> Res<()> {
        if args.len() != want.len() {
            return fail(
                format!(
                    "{label} takes {} value{}, not {}",
                    want.len(),
                    if want.len() == 1 { "" } else { "s" },
                    args.len()
                ),
                at,
            );
        }
        for (a, w) in args.iter().zip(want) {
            let t = self.expr(a)?;
            self.want(&t, w, a.at, label)?;
        }
        Ok(())
    }
    fn mutable(&self, a: &Expr) -> bool {
        match &a.k {
            Ex::Name(n) => self.find(n).is_some_and(|l| l.mutable),
            Ex::Dot(a, _) => self.mutable(a),
            _ => false,
        }
    }

    fn expr(&mut self, x: &'a Expr) -> Res<Ty> {
        let at = x.at;
        Ok(match &x.k {
            Ex::Num(v, None) => {
                self.constant(vm::Val::Num(*v as f32), at);
                F32
            }
            Ex::Num(v, Some(u)) => {
                let Some((_, t, k)) = UNITS.into_iter().find(|x| x.0 == u) else {
                    return fail(format!("Unknown unit \"{u}\". Try {}", UNITS.map(|x| x.0).join(", ")), at);
                };
                self.constant(vm::Val::Num((v * k) as f32), at);
                t
            }
            Ex::Str(s) => {
                self.constant(vm::Val::Text(s.clone()), at);
                Ty::Text
            }
            Ex::Name(n) => {
                if n == "true" || n == "false" {
                    self.constant(vm::Val::Bool(n == "true"), at);
                    return Ok(Ty::Bool);
                }
                if let Some(l) = self.find(n) {
                    if matches!(l.ty, Ty::Ref(_)) && l.epoch != self.epoch {
                        return fail(
                            format!("{n} came from .get() before an await, so it may be gone. Call .get() again"),
                            at,
                        );
                    }
                    let (t, s) = (l.ty.clone(), l.slot);
                    self.emit(Op::Load, s, at);
                    return Ok(t);
                }
                let env = self.env;
                let Some((t, v)) = env.consts.get(n.as_str()) else { return fail(format!("{n} is not defined"), at) };
                self.constant(v.clone(), at);
                t.clone()
            }
            Ex::Dot(a, n) => {
                if let (Ex::Name(t), "zero") = (&a.k, n.as_str())
                    && let Some(t) = named(t)
                    && t.is_vec()
                {
                    self.constant(vm::Val::Vec([0.0; 3]), at);
                    return Ok(t);
                }
                let t = self.expr(a)?;
                self.field(&t, n, at)?
            }
            Ex::Un(op, a) => {
                let t = self.expr(a)?;
                if *op == '!' {
                    self.want(&t, &Ty::Bool, at, "\"!\"")?;
                    self.emit(Op::Not, 0, at);
                } else {
                    self.numeric(&t, at)?;
                    self.emit(if t.is_vec() { Op::VNeg } else { Op::Neg }, 0, at);
                }
                t
            }
            Ex::If(c, a, b) => {
                let t = self.expr(c)?;
                self.want(&t, &Ty::Bool, c.at, "\"if\"")?;
                let j = self.emit(Op::JFalse, 0, at);
                let t = self.expr(a)?;
                let o = self.emit(Op::Jmp, 0, at);
                self.patch(j);
                let u = self.expr(b)?;
                self.want(&u, &t, b.at, "The \"else\" value")?;
                self.patch(o);
                t
            }
            Ex::Bin(op, a, b) if op == "&&" || op == "||" => {
                let label = format!("\"{op}\"");
                let t = self.expr(a)?;
                self.want(&t, &Ty::Bool, a.at, &label)?;
                self.emit(Op::Dup, 0, at);
                let j = self.emit(if op == "&&" { Op::JFalse } else { Op::JTrue }, 0, at);
                self.emit(Op::Pop, 0, at);
                let t = self.expr(b)?;
                self.want(&t, &Ty::Bool, b.at, &label)?;
                self.patch(j);
                Ty::Bool
            }
            Ex::Bin(op, a, b) => {
                let (a, b) = (self.expr(a)?, self.expr(b)?);
                let c = op.chars().next().unwrap();
                if "+-*/".contains(c) {
                    return self.arith(c, &a, &b, at);
                }
                if a != b {
                    return fail(format!("Cannot compare {} with {}", a.show(), b.show()), at);
                }
                let o = match op.as_str() {
                    "<" => Op::Lt,
                    "<=" => Op::Le,
                    ">" => Op::Gt,
                    ">=" => Op::Ge,
                    "==" => Op::Eq,
                    _ => Op::Ne,
                };
                if !matches!(o, Op::Eq | Op::Ne) {
                    self.numeric(&a, at)?;
                    if a.is_vec() {
                        return fail("Vectors have no order", at);
                    }
                } else if !matches!(a, Ty::Q(..) | Ty::Bool | Ty::Text) {
                    return fail(format!("Cannot compare {}", a.show()), at);
                }
                self.emit(o, 0, at);
                Ty::Bool
            }
            Ex::Call(f, args) => match &f.k {
                Ex::Name(n) => self.call_named(n, args, at)?,
                Ex::Dot(on, n) => self.call_method(on, n, f.at, args, at)?,
                _ => return fail("This cannot be called", at),
            },
        })
    }
    fn call_named(&mut self, n: &str, args: &'a [Expr], at: At) -> Res<Ty> {
        if let Some(g) = self.env.m.fns.iter().find(|g| g.name == n) {
            if self.fun.is_none() {
                return fail("Only built-in functions can be used here", at);
            }
            if g.on.is_some() {
                return fail(format!("{n} runs on an event and cannot be called directly"), at);
            }
            let want = g.params.iter().map(|p| self.env.ty(&p.ty)).collect::<Res<Vec<_>>>()?;
            self.call(args, &want, at, n)?;
            self.calls.insert(n.into());
            self.code.calls.push((n.into(), args.len()));
            let i = self.code.calls.len() as u32 - 1;
            self.emit(if g.is_async { Op::Action } else { Op::Call }, i, at);
            return if g.is_async {
                Ok(Ty::Action)
            } else if let Some(r) = &g.ret {
                self.env.ty(r)
            } else {
                Ok(Ty::Nothing)
            };
        }
        if let Some(h) = match n {
            "lerp" => Some(HostFn::Lerp),
            "min" => Some(HostFn::Min),
            "max" => Some(HostFn::Max),
            _ => None,
        } {
            let c = if n == "lerp" { 3 } else { 2 };
            if args.len() != c {
                return fail(format!("{n} takes {c} values"), at);
            }
            let a = self.expr(&args[0])?;
            self.numeric(&a, at)?;
            let b = self.expr(&args[1])?;
            self.want(&b, &a, args[1].at, n)?;
            if n == "lerp" {
                let t = self.expr(&args[2])?;
                self.want(&t, &F32, args[2].at, n)?;
            } else if a.is_vec() {
                return fail(format!("{n} works on single values"), at);
            }
            self.host(h, c, at);
            return Ok(a);
        }
        if n == "on_stop" {
            return self.on_stop(args, at);
        }
        let (want, ret, h): (&[Ty], Ty, HostFn) = match n {
            "ease_out_quad" => (&[F32], F32, HostFn::EaseOut),
            "ease_in_quad" => (&[F32], F32, HostFn::EaseIn),
            "Vec3" => (&[F32, F32, F32], VEC3, HostFn::Vec3),
            "tween" => (&[SECONDS], Ty::Tween, HostFn::Same),
            "sleep" => (&[SECONDS], Ty::Sleep, HostFn::Same),
            _ => return fail(format!("There is no function called {n}"), at),
        };
        if (n == "tween" || n == "sleep") && !self.is_async() {
            return fail(format!("{n} only works inside an async fn"), at);
        }
        self.call(args, want, at, n)?;
        self.host(h, args.len(), at);
        Ok(ret)
    }
    /// Experimental. Takes a call of an async fn, which runs when the current one ends. It has to end at once itself.
    fn on_stop(&mut self, args: &'a [Expr], at: At) -> Res<Ty> {
        if !self.is_async() {
            return fail("on_stop only works inside an async fn", at);
        }
        self.call(args, &[Ty::Action], at, "on_stop")?;
        if let Ex::Call(f, _) = &args[0].k
            && let Ex::Name(f) = &f.k
            && self.env.m.fns.iter().any(|g| g.name == *f && waits(&g.body))
        {
            return fail(format!("{f} waits, so it cannot be used to tidy up"), args[0].at);
        }
        self.host(HostFn::OnStop, 1, at);
        Ok(Ty::Nothing)
    }
    fn call_method(&mut self, on: &'a Expr, n: &str, dot: At, args: &'a [Expr], at: At) -> Res<Ty> {
        if matches!(&on.k, Ex::Name(l) if l == "log") && self.find("log").is_none() {
            if n != "warn" {
                return fail(format!("log has no function called {n}"), at);
            }
            self.call(args, &[Ty::Text], at, "log.warn")?;
            self.host(HostFn::Warn, 1, at);
            return Ok(Ty::Nothing);
        }
        let t = match &on.k {
            // a clock or boost stays in its object, and its functions reach it by name
            Ex::Dot(base, f) if !matches!(&base.k, Ex::Name(t) if named(t).is_some()) => {
                let o = self.expr(base)?;
                if let Ty::Ref(s) = &o
                    && let Some(Ty::Lib(l)) = self.env.field(s, f)
                {
                    return self.call_library(l, &format!("{s}.{f}"), on, n, dot, args, at);
                }
                self.field(&o, f, on.at)?
            }
            _ => self.expr(on)?,
        };
        if matches!(t, Ty::Opt(_)) {
            return fail(MISSING, dot);
        }
        const SLIDE: &[Ty] = &[DISPLACEMENT3, SECONDS];
        let (want, ret, h): (&[Ty], Ty, HostFn) = match (n, &t) {
            ("is_zero", Ty::Q(_, true)) => (&[], Ty::Bool, HostFn::IsZero),
            ("normalized", Ty::Q(_, true)) => (&[], VEC3, HostFn::Normalized),
            ("get", Ty::Handle(o)) => (&[], Ty::Opt(Box::new(Ty::Ref(o.clone()))), HostFn::Get),
            ("spawn", Ty::Handle(_)) => (&[Ty::Action], Ty::Result, HostFn::Spawn),
            ("replace", Ty::Handle(_)) => (&[Ty::Text, Ty::Action], Ty::Result, HostFn::Replace),
            ("start", Ty::Handle(_)) => (&[Ty::Text, Ty::Action], Ty::Nothing, HostFn::Start),
            ("stop", Ty::Handle(_)) => (&[Ty::Text], Ty::Nothing, HostFn::Stop),
            ("is_err", Ty::Result) => (&[], Ty::Bool, HostFn::IsErr),
            ("move", Ty::Ref(r)) if &**r == BODY => (&[DISPLACEMENT3], Ty::Nothing, HostFn::Move),
            ("run", Ty::Ref(r)) if &**r == BODY => (&[VELOCITY3], Ty::Nothing, HostFn::Run),
            ("slide", Ty::Ref(r)) if &**r == BODY => (SLIDE, Ty::Slide, HostFn::Same),
            _ => return fail(format!("{} has no function called {n}", t.show()), dot),
        };
        if (matches!(h, HostFn::Move | HostFn::Run) || ret == Ty::Slide) && !self.mutable(on) {
            return fail(format!("{n} changes this object, so declare it with \"var\""), dot);
        }
        self.call(args, want, dot, n)?;
        if ret == Ty::Slide {
            return Ok(ret); // the body, the distance and the time stay on the stack for "await"
        }
        self.host(h, args.len() + 1, dot);
        Ok(ret)
    }

    #[allow(clippy::too_many_arguments)]
    fn call_library(&mut self, l: Lib, path: &str, on: &Expr, n: &str, dot: At, args: &'a [Expr], at: At) -> Res<Ty> {
        let Some((want, ret, h, changes)) = l.method(n) else {
            let (kind, use_with) = l.about();
            return fail(format!("A {kind} has no function called {n}. It has {use_with}"), dot);
        };
        if changes && !self.mutable(on) {
            return fail(format!("{n} changes this object, so declare it with \"var\""), dot);
        }
        if h == HostFn::Hold && !self.is_async() {
            return fail("hold lasts until the function ends, so it only works inside an async fn", dot);
        }
        self.uses.insert(path.into());
        let field = path.rsplit('.').next().unwrap();
        self.constant(vm::Val::Text(field.into()), at);
        self.call(args, want, dot, n)?;
        self.host(h, args.len() + 2, dot);
        Ok(ret)
    }
    /// Slides the body that is on the stack, one step a tick. The first step is in this tick.
    fn slide(&mut self, at: At) {
        let [tween, distance, body, before, t] = std::array::from_fn(|i| self.slots + i as u32);
        self.slots += 5;
        self.emit(Op::Tween, 0, at);
        self.emit(Op::Store, tween, at);
        self.emit(Op::Store, distance, at);
        self.emit(Op::Store, body, at);
        self.constant(vm::Val::Num(0.0), at);
        self.emit(Op::Store, before, at);
        let top = self.code.ops.len() as u32;
        self.emit(Op::Load, tween, at);
        let end = self.emit(Op::Next, 0, at);
        self.emit(Op::Store, t, at);
        for slot in [body, distance, before, t] {
            self.emit(Op::Load, slot, at);
        }
        self.host(HostFn::Slide, 4, at);
        self.emit(Op::Pop, 0, at);
        self.emit(Op::Load, t, at);
        self.emit(Op::Store, before, at);
        self.emit(Op::Jmp, top, at);
        self.patch(end);
    }

    fn scoped(&mut self, b: &'a [Stmt]) -> Res<()> {
        self.scopes.push(vec![]);
        for s in b {
            self.stmt(s)?;
        }
        self.scopes.pop();
        Ok(())
    }
    fn stmt(&mut self, x: &'a Stmt) -> Res<()> {
        let at = x.at;
        match &x.k {
            St::Let { mutable, name, ty, value, other } => {
                let mut t = self.expr(value)?;
                if t == Ty::Nothing {
                    return fail("This does not return a value", at);
                }
                if t == Ty::Slide {
                    return fail("slide takes time. Write \"await\" in front of it", value.at);
                }
                if let Some(other) = other {
                    let Ty::Opt(inner) = t else {
                        return fail("This is always present, so \"else\" is not needed", at);
                    };
                    let j = self.emit(Op::JNone, 0, at);
                    let go = self.emit(Op::Jmp, 0, at);
                    self.patch(j);
                    self.scoped(other)?;
                    if !matches!(other.last(), Some(Stmt { k: St::Return(_), .. })) {
                        return fail("This \"else\" must end with return", at);
                    }
                    self.patch(go);
                    t = *inner;
                }
                if let Some(ty) = ty {
                    let w = self.env.ty(ty)?;
                    self.want(&t, &w, at, name)?;
                }
                let s = self.declare(name, t, *mutable, at)?;
                self.emit(Op::Store, s, at);
            }
            St::Set(to, op, v) => self.set(to, *op, v, at)?,
            St::If(c, a, b) => {
                let t = self.expr(c)?;
                self.want(&t, &Ty::Bool, c.at, "\"if\"")?;
                let j = self.emit(Op::JFalse, 0, at);
                let e0 = self.epoch;
                self.scoped(a)?;
                let e1 = self.epoch;
                if let Some(b) = b {
                    let o = self.emit(Op::Jmp, 0, at);
                    self.patch(j);
                    self.epoch = e0;
                    self.scoped(b)?;
                    self.patch(o);
                } else {
                    self.patch(j);
                    self.epoch = e0;
                }
                if e1 != e0 || self.epoch != e0 {
                    self.awaited()
                }
            }
            St::For(n, v, body) => {
                if !self.is_async() {
                    return fail("\"for await\" only works inside an async fn", at);
                }
                let t = self.expr(v)?;
                if t != Ty::Tween {
                    return fail(format!("\"for await\" needs a tween, but this is {}", t.show()), v.at);
                }
                self.emit(Op::Tween, 0, at);
                let it = self.slots;
                self.slots += 1;
                self.emit(Op::Store, it, at);
                let top = self.code.ops.len() as u32;
                self.awaited();
                self.emit(Op::Load, it, at);
                let j = self.emit(Op::Next, 0, at);
                self.scopes.push(vec![]);
                let s = self.declare(n, F32, false, at)?;
                self.emit(Op::Store, s, at);
                for s in body {
                    self.stmt(s)?;
                }
                self.scopes.pop();
                self.emit(Op::Jmp, top, at);
                self.patch(j);
                self.awaited();
            }
            St::Await(v) => {
                if !self.is_async() {
                    return fail("\"await\" only works inside an async fn", at);
                }
                match self.expr(v)? {
                    Ty::Sleep => {
                        self.emit(Op::Sleep, 0, at);
                    }
                    Ty::Slide => self.slide(at),
                    t => return fail(format!("Only sleep(...) and slide(...) can be awaited, not {}", t.show()), v.at),
                }
                self.awaited();
            }
            St::Return(v) => {
                let (name, ret) = match self.fun {
                    Some(f) => (f.name.as_str(), f.ret.as_ref()),
                    None => ("", None),
                };
                match (v, ret) {
                    (Some(_), None) => return fail(format!("{name} does not return a value"), at),
                    (Some(v), Some(r)) => {
                        let t = self.expr(v)?;
                        let w = self.env.ty(r)?;
                        self.want(&t, &w, v.at, "return")?;
                    }
                    (None, Some(r)) => return fail(format!("{name} must return {}", self.env.ty(r)?.show()), at),
                    (None, None) => self.constant(vm::Val::None, at),
                }
                self.emit(Op::Ret, 0, at);
            }
            St::Do(v) => {
                let t = self.expr(v)?;
                match t {
                    Ty::Result => return fail("This can fail. Check it with .is_err()", v.at),
                    Ty::Action => {
                        return fail("This creates a task but never starts it. Pass it to spawn or replace", v.at);
                    }
                    Ty::Slide => return fail("slide takes time. Write \"await\" in front of it", v.at),
                    Ty::Nothing => {}
                    _ => return fail("This value is never used", v.at),
                }
                self.emit(Op::Pop, 0, at);
            }
        }
        Ok(())
    }
    fn assign(&mut self, op: Option<char>, cur: &Ty, v: &'a Expr, at: At) -> Res<()> {
        let t = self.expr(v)?;
        let (t, at) = if let Some(op) = op { (self.arith(op, cur, &t, at)?, at) } else { (t, v.at) };
        self.want(&t, cur, at, "This")
    }
    fn owner(&mut self, x: &'a Expr, to: At) -> Res<Ty> {
        let t = self.expr(x)?;
        self.writable(t, to)
    }
    fn writable(&self, t: Ty, to: At) -> Res<Ty> {
        match &t {
            Ty::Ref(n) if self.env.is_tuning(n) => fail(TUNING, to),
            Ty::Opt(_) => fail(GONE, to),
            _ => Ok(t),
        }
    }
    fn set(&mut self, to: &'a Expr, op: Option<char>, v: &'a Expr, at: At) -> Res<()> {
        let (a, n) = match &to.k {
            Ex::Name(n) => {
                let Some(l) = self.find(n) else { return fail(format!("{n} is not defined"), to.at) };
                if !l.mutable {
                    return fail(format!("{n} was made with \"let\". Use \"var\" if it should change"), to.at);
                }
                let (t, s) = (l.ty.clone(), l.slot);
                if op.is_some() {
                    self.emit(Op::Load, s, at);
                }
                self.assign(op, &t, v, at)?;
                self.emit(Op::Store, s, at);
                return Ok(());
            }
            Ex::Dot(a, n) => (a, n),
            _ => return fail("This cannot be assigned to", to.at),
        };
        if !self.mutable(to) {
            return fail("This is read-only here. Declare the object with \"var\" to change it", to.at);
        }
        if let Ex::Dot(base, f) = &a.k {
            // object.field.x = value keeps the object under the vector, so the new vector can be stored back
            let o = self.owner(base, to.at)?;
            if let Ty::Ref(s) = &o
                && self.env.field(s, f).or_else(|| host_field(s, f)).is_some_and(|t| t.is_vec())
            {
                self.emit(Op::Dup, 0, at);
                let vt = self.field(&o, f, a.at)?;
                let Some(i) = ["x", "y", "z"].iter().position(|c| c == n) else {
                    return fail(format!("{} has no part called {n}", vt.show()), to.at);
                };
                let Ty::Q(d, _) = vt else { unreachable!() };
                if op.is_some() {
                    self.emit(Op::Dup, 0, at);
                    self.emit(Op::Comp, i as u32, at);
                }
                self.assign(op, &Ty::Q(d, false), v, at)?;
                self.emit(Op::SetComp, i as u32, at);
                self.named(Op::SetF, f, at);
                return Ok(());
            }
            let t = self.field(&o, f, a.at)?;
            self.writable(t, to.at)?;
            return fail("This cannot be assigned to", to.at);
        }
        let o = self.owner(a, to.at)?;
        let Ty::Ref(s) = &o else { return fail(format!("{} cannot be changed here", o.show()), to.at) };
        let own = self.env.strukt(s).is_some();
        if !own && !(&**s == BODY && matches!(n.as_str(), "velocity" | "gravity")) {
            return fail(format!("{s} cannot be changed here"), to.at);
        }
        let Some(t) = (if own { self.env.field(s, n) } else { host_field(s, n) }) else {
            return fail(format!("{s} has no field called {n}"), to.at);
        };
        if let Ty::Lib(l) = t {
            let (kind, use_with) = l.about();
            return fail(format!("{n} is a {kind}. Use it with {use_with}"), to.at);
        }
        if matches!(t, Ty::Ref(_)) {
            return fail(TUNING, to.at);
        }
        self.uses.insert(format!("{s}.{n}").into());
        if op.is_some() {
            self.emit(Op::Dup, 0, at);
            self.named(Op::GetF, n, at);
        }
        self.assign(op, &t, v, at)?;
        self.named(Op::SetF, n, at);
        Ok(())
    }
}

fn waits(body: &[Stmt]) -> bool {
    body.iter().any(|s| match &s.k {
        St::Await(_) | St::For(..) => true,
        St::If(_, a, b) => waits(a) || b.as_ref().is_some_and(|b| waits(b)),
        _ => false,
    })
}

pub fn compile(src: &str) -> Res<Prog> {
    let m = parse(src)?;
    let mut env = Env { m: &m, fields: HashMap::new(), consts: HashMap::new() };
    for s in &m.structs {
        let mut out: Vec<(&str, Ty)> = vec![];
        for f in &s.fields {
            if out.iter().any(|x| x.0 == f.name) {
                return fail(format!("{}.{} is defined twice", s.name, f.name), f.at);
            }
            out.push((&f.name, env.ty(&f.ty)?));
        }
        env.fields.insert(&s.name, out);
    }
    fn constant<'a>(env: &Env<'a>, x: &'a Expr, what: &str) -> Res<(Ty, vm::Val)> {
        let mut u = Unit::new(env, None);
        let t = u.expr(x)?;
        if !matches!(t, Ty::Q(..) | Ty::Bool) {
            return fail(format!("{what} must be a plain value"), x.at);
        }
        u.emit(Op::Ret, 0, x.at);
        Ok((t, vm::constant(Rc::new(u.code))?))
    }
    for c in &m.consts {
        if env.consts.contains_key(c.name.as_str()) {
            return fail(format!("{} is defined twice", c.name), c.at);
        }
        let v = constant(&env, &c.value, &c.name)?;
        env.consts.insert(&c.name, v);
    }
    let mut p = Prog { structs: vec![], fns: BTreeMap::new(), handlers: vec![] };
    for s in &m.structs {
        let mut fields = vec![];
        for f in &s.fields {
            let ty = env.field(&s.name, &f.name).unwrap();
            if let Ty::Ref(n) = &ty
                && !env.is_tuning(n)
            {
                return fail(format!("Store a Handle<{n}>, not the object itself"), f.at);
            }
            if matches!(ty, Ty::Lib(_)) && (s.tuning || f.default.is_some()) {
                return fail(
                    if s.tuning {
                        format!("Tuning holds plain values. Put this {} in the object that uses it", ty.show())
                    } else {
                        format!("A {} starts by itself, so it needs no starting value", ty.show())
                    },
                    f.at,
                );
            }
            let value = match &f.default {
                Some(d) => {
                    let (t, v) = constant(&env, d, &f.name)?;
                    if t != ty {
                        return fail(format!("{} needs {}, but this is {}", f.name, ty.show(), t.show()), d.at);
                    }
                    Some(v)
                }
                None if s.tuning => return fail(format!("{} needs a default value", f.name), f.at),
                None => None,
            };
            fields.push(FieldInfo {
                name: f.name.as_str().into(),
                ty,
                value,
                from: f.from.as_deref().map(Into::into),
                at: f.at,
            });
        }
        p.structs.push(StructInfo { name: s.name.as_str().into(), tuning: s.tuning, fields });
    }
    for g in &m.fns {
        let params = g.params.iter().map(|p| env.ty(&p.ty)).collect::<Res<Vec<_>>>()?;
        if let Some((t, q)) = params.iter().zip(&g.params).find(|(t, _)| matches!(t, Ty::Lib(_))) {
            return fail(format!("A {} belongs to an object. Pass a handle to that object", t.show()), q.at);
        }
        if let Some(on) = &g.on {
            let want: &[&str] = match on.as_str() {
                "Update" => &["Handle<...>", "Input", "Seconds"],
                "Move" => &["Handle<...>", "Seconds"],
                _ => return fail(format!("The host has no event called {on}. It offers Update and Move"), g.at),
            };
            if g.is_async {
                return fail("An event handler cannot be async", g.at);
            }
            let fits = params.len() == want.len()
                && params.iter().zip(want).all(|(t, w)| {
                    if let Ty::Handle(o) = t { *w == "Handle<...>" && env.strukt(o).is_some() } else { t.show() == *w }
                });
            if !fits {
                return fail(format!("{on} handlers take ({})", want.join(", ")), g.at);
            }
        }
        if g.is_async {
            for (t, q) in params.iter().zip(&g.params) {
                if let Ty::Ref(n) = t {
                    return fail(format!("An async fn cannot hold {n} across an await. Pass a Handle<{n}>"), q.at);
                }
            }
        }
        let mut u = Unit::new(&env, Some(g));
        for (q, t) in g.params.iter().zip(&params) {
            u.declare(&q.name, t.clone(), false, q.at)?;
        }
        for s in &g.body {
            u.stmt(s)?;
        }
        if g.ret.is_some() && !matches!(g.body.last(), Some(Stmt { k: St::Return(_), .. })) {
            return fail(format!("{} must end with return", g.name), g.at);
        }
        let end = At { line: u.code.lines.last().copied().unwrap_or(0), col: 0 };
        u.constant(vm::Val::None, end);
        u.emit(Op::Ret, 0, end);
        let name: Name = g.name.as_str().into();
        p.fns.insert(
            name.clone(),
            Rc::new(Fun {
                name: name.clone(),
                code: Rc::new(u.code),
                deps: BTreeSet::new(),
                uses: u.uses,
                calls: u.calls,
            }),
        );
        if let (Some(on), Ty::Handle(t)) = (&g.on, params.first().unwrap_or(&Ty::Nothing)) {
            p.handlers.push(Handler { update: on == "Update", fun: name, ty: t.clone() })
        }
    }
    // everything a function can touch, including through the helpers it calls
    let deps: Vec<(Name, BTreeSet<Name>)> = p
        .fns
        .keys()
        .map(|n| {
            let (mut seen, mut all, mut todo) = (BTreeSet::new(), BTreeSet::new(), vec![n.clone()]);
            while let Some(n) = todo.pop() {
                if seen.insert(n.clone()) {
                    let f = &p.fns[&n];
                    all.extend(f.uses.iter().cloned());
                    todo.extend(f.calls.iter().cloned());
                }
            }
            (n.clone(), all)
        })
        .collect();
    for (n, d) in deps {
        Rc::get_mut(p.fns.get_mut(&n).unwrap()).unwrap().deps = d;
    }
    Ok(p)
}

/// A tween in progress: step k of n.
#[derive(Debug)]
pub struct TweenState {
    pub k: Cell<u64>,
    pub n: u64,
    pub d: f32,
}
