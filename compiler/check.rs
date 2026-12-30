//! The syntax tree to the intermediate form: names, types, units, and who may be gone.
use crate::files::{Files, in_order};
use crate::ir::{self, Act, First, Op, Place, Role, Store, Who};
use crate::room::{DEEPEST, with_room};
use crate::syntax::{At, Ex, Expr, Fun, FunKind, Name, Over, Res, St, Stmt, Thing, Type, fail, worth};
use crate::{facts, identity};
use std::collections::{BTreeMap, BTreeSet};

/// A type as the language knows it. Numbers carry their unit as powers of metres and seconds.
#[derive(Clone, PartialEq, Debug)]
enum Ty {
    Num(i8, i8),
    Vec(i8, i8),
    Bool,
    Text,
    /// To an object or a part, by name.
    Link(Name),
    /// The same, but it can be empty.
    Maybe(Name),
    Nobody,
    /// A part of its own, or something from the library.
    Part(Name),
    Lib(&'static str),
    List(Box<Ty>),
    /// A part that a list keeps. The name stands for its place in the list.
    Item(Name),
    /// A part that has just been written down, for a list to keep.
    New(Name),
}
const LIB: [&str; 6] = ["Body", "Input", "Stopwatch", "Countdown", "Boost", "Flag"];
const NAMED: [(&str, Ty); 9] = [
    ("number", Ty::Num(0, 0)),
    ("time", Ty::Num(0, 1)),
    ("distance", Ty::Num(1, 0)),
    ("speed", Ty::Num(1, -1)),
    ("acceleration", Ty::Num(1, -2)),
    ("bool", Ty::Bool),
    ("Place", Ty::Vec(1, 0)),
    ("Direction", Ty::Vec(0, 0)),
    ("Velocity", Ty::Vec(1, -1)),
];
/// "a Wolf" and "an Archer".
fn one(n: &str) -> String {
    format!("{} {n}", if n.starts_with(['A', 'E', 'I', 'O', 'U', 'a', 'e', 'i', 'o', 'u']) { "an" } else { "a" })
}
impl Ty {
    fn show(&self) -> String {
        let unit = |m: &i8, s: &i8| {
            let one = |u: &str, p: i8| match p {
                0 => String::new(),
                1 => u.into(),
                p => format!("{u}^{p}"),
            };
            [one("m", *m), one("s", *s)].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" ")
        };
        match self {
            Ty::Bool => "yes or no".into(),
            Ty::Text => "text".into(),
            Ty::Num(0, 0) => "a plain number".into(),
            Ty::Vec(0, 0) => "a direction".into(),
            t if NAMED.iter().any(|n| n.1 == *t) => {
                one(&NAMED.iter().find(|n| n.1 == *t).expect("name").0.to_lowercase())
            }
            Ty::Num(m, s) => format!("a number in {}", unit(m, s)),
            Ty::Vec(m, s) => format!("a vector in {}", unit(m, s)),
            Ty::Link(n) => one(n),
            Ty::Maybe(n) => format!("{} that may be missing", one(n)),
            Ty::Nobody => "none".into(),
            Ty::Part(n) | Ty::Item(n) | Ty::New(n) => one(n),
            Ty::Lib(n) => one(n),
            Ty::List(t) => match &**t {
                Ty::Link(n) | Ty::Part(n) => format!("a list of {n}"),
                t => match NAMED.iter().find(|n| n.1 == *t) {
                    Some(n) => format!("a list of {}", n.0),
                    None => format!("a list of {}", t.show()),
                },
            },
        }
    }
    fn ir(&self) -> ir::Ty {
        match self {
            Ty::Num(..) => ir::Ty::Num,
            Ty::Vec(..) => ir::Ty::Vec,
            Ty::Bool => ir::Ty::Bool,
            Ty::Text => ir::Ty::Text,
            Ty::Item(_) => ir::Ty::Count,
            _ => ir::Ty::Link,
        }
    }
    /// What a value is that is this in one place and that in another: someone here and nobody there is someone who may
    /// be missing.
    fn or(&self, other: &Ty) -> Option<Ty> {
        use Ty::*;
        match (self, other) {
            (a, b) if a == b => Some(a.clone()),
            (Link(a) | Maybe(a), Link(b) | Maybe(b)) if a == b => Some(Maybe(a.clone())),
            (Link(a) | Maybe(a), Nobody) | (Nobody, Link(a) | Maybe(a)) => Some(Maybe(a.clone())),
            _ => None,
        }
    }
    fn who(&self) -> Option<&Name> {
        if let Ty::Link(n) | Ty::Maybe(n) | Ty::Part(n) = self { Some(n) } else { None }
    }
}

/// Where the code is: an object, a part that some object has, or a part in a list that some object has.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
struct Seat {
    kind: usize,
    thing: Name,
    /// `health.` for the part of that name, `sprites[].` for each part in the list of that name, and empty for the object
    /// itself.
    prefix: String,
}
impl Seat {
    /// Code for a part in a list is told where in the list it is, before everything else.
    fn is_item(&self) -> bool {
        self.prefix.ends_with(ITEM)
    }
}
const ITEM: &str = "[].";
#[derive(Clone)]
struct Known {
    ty: Ty,
    /// The first column of it, or for a part in a list, the first of its fields and the column of the list.
    at: usize,
    list: Option<usize>,
    tuning: bool,
}
struct Checker<'a> {
    things: BTreeMap<Name, &'a Thing>,
    kinds: Vec<Name>,
    fields: BTreeMap<(usize, String), Known>,
    /// Which objects have a part, and under which name.
    has: BTreeMap<Name, Vec<(usize, String)>>,
    /// Which objects keep a part in a list, and in which.
    lists: BTreeMap<Name, Vec<(usize, String)>>,
    /// The fields of every part that a list keeps, in the order in which they are written: the name, what it is, where
    /// it is among the fields of the list, and its first value.
    rows: BTreeMap<Name, Vec<(Name, Ty, usize, First)>>,
    out: ir::Program,
    done: BTreeMap<(Seat, Name), (usize, Option<Ty>)>,
    busy: Vec<(Seat, Name)>,
    /// How many blocks and brackets we are in, with those of everybody who has called.
    deep: u32,
    /// The most that this has been in the function that we are in, with everything that it calls.
    deepest: u32,
    /// How deep each function goes, by its number. That is known once we have been through it.
    depth_of: Vec<u32>,
    /// Link fields that a call can change, by the function number that goes into the call.
    sets: BTreeMap<usize, Names>,
}
type Names = BTreeSet<Name>;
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
fn all_sets<'a>(things: &BTreeMap<Name, &'a Thing>, owner: &'a Thing, first: &'a Fun, back: &Expr) -> Names {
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
/// A function that is being checked.
#[derive(Clone)]
struct Body<'a> {
    seat: Seat,
    fun: &'a Fun,
    vars: Vec<(Name, Ty, usize)>,
    locals: Vec<(Name, ir::Ty)>,
    /// Names that stand for something in a list, by local: the list, and the fields that it can be. A wait ends them.
    lent: BTreeMap<usize, Lent>,
    /// Links that are certain to lead to someone, and those that a `needs` keeps that way.
    here: BTreeSet<String>,
    needed: BTreeSet<String>,
    /// What this function can change, including calls in either branch.
    sets: Names,
    /// What it gives back, once a `return` has said so.
    gives: Option<Option<Ty>>,
    returned: bool,
    loops: Vec<Loop>,
    /// What each loop in this function already lost on the way to its next turn, by line and column.
    lost: BTreeMap<(u32, u32), Sure>,
    /// It says `goal = foe.health`. See `ir::Program::names_parts`.
    names_part: bool,
}
/// Who is certain to be there wherever a loop goes on with its next turn, and wherever it is left.
#[derive(Clone, Default)]
struct Loop {
    again: Vec<Sure>,
    left: Vec<Sure>,
}
type Sure = (BTreeSet<String>, BTreeSet<String>);
type Lent = (Place, Vec<(usize, String)>);
/// A checked expression.
#[derive(Clone)]
struct Got {
    ty: Ty,
    x: ir::Expr,
    /// Where it is kept, if it is kept somewhere.
    place: Option<Place>,
    /// How the code names it, as in `self.target`.
    path: Option<String>,
    /// The fields that it can be, by kind of object.
    names: Vec<(usize, String)>,
    tuning: bool,
    /// Something in a list, that has not been read yet.
    item: Option<ir::Item>,
    /// What a part starts with that has just been written down.
    values: Vec<(usize, bool, ir::Expr)>,
}
impl Got {
    fn new(ty: Ty, x: ir::Expr) -> Got {
        Got { ty, x, place: None, path: None, names: vec![], tuning: false, item: None, values: vec![] }
    }
}
type Pre = Vec<ir::Stmt>;

/// A game in one file, or in several.
pub fn check(files: impl Into<Files>) -> Res<ir::Program> {
    let files = files.into();
    with_room(|| look_at(&files))
}
fn look_at(files: &Files) -> Res<ir::Program> {
    let (tree, lines) = in_order(files)?;
    match look_through(&tree, if files.0.len() > 1 { "game" } else { "file" }) {
        Ok(p) => Ok(ir::Program { lines, ..p }),
        Err(e) => Err(lines.place(e)),
    }
}
fn look_through(tree: &[Thing], all: &str) -> Res<ir::Program> {
    if tree.iter().all(|t| t.is_part) {
        // half-saved files look like this, and taking one would empty the level
        return fail(format!("there is no object in this {all}"), At { line: 1, col: 1 });
    }
    let mut c = Checker {
        things: BTreeMap::new(),
        kinds: vec![],
        fields: BTreeMap::new(),
        has: BTreeMap::new(),
        lists: BTreeMap::new(),
        rows: BTreeMap::new(),
        out: ir::Program { id: identity::id(tree), ..Default::default() },
        done: BTreeMap::new(),
        busy: vec![],
        deep: 0,
        deepest: 0,
        depth_of: vec![],
        sets: BTreeMap::new(),
    };
    for t in tree {
        if named(&t.name).is_some() || LIB.contains(&&*t.name) || c.things.insert(t.name.clone(), t).is_some() {
            return fail(format!("there is already something called {}", t.name), t.at);
        }
        let mut seen: BTreeSet<&Name> = BTreeSet::new();
        let fields = t.tuning.iter().chain(&t.fields).map(|f| (&f.name, f.at, false));
        for (n, at, is_fun) in fields.chain(t.funs.iter().map(|f| (&f.name, f.at, true))) {
            let is_touch = is_fun && &**n == "touch"; // one for each kind that it can touch
            if FIXED.contains(&&**n) || is_fun && BUILT.contains(&&**n) || !seen.insert(n) && !is_touch {
                return fail(format!("{n} already means something in {}", t.name), at);
            }
        }
        let touches: Vec<_> = t.funs.iter().filter(|f| f.kind == FunKind::On).map(key_name).collect();
        if let Some(i) = (1..touches.len()).find(|i| touches[..*i].contains(&touches[*i])) {
            let f = t.funs.iter().filter(|f| f.kind == FunKind::On).nth(i).expect("event");
            return fail(format!("{} already has an event like this", t.name), f.at);
        }
    }
    for t in tree.iter().filter(|t| !t.is_part) {
        let k = c.kinds.len();
        c.kinds.push(t.name.clone());
        c.out.kinds.push(ir::Kind {
            name: t.name.clone(),
            columns: vec![],
            update: None,
            touches: vec![],
            tasks: vec![],
        });
        c.lay_out(k, t, "", &[], 0)?;
        for f in t.funs.iter().filter(|f| f.kind == FunKind::Task) {
            c.out.kinds[k].tasks.push(ir::Task { name: f.name.clone(), fun: usize::MAX })
        }
    }
    // Tasks of parts belong to the object that has the part
    for (part, all) in c.has.clone() {
        for (k, prefix) in all {
            for f in c.things[&part].funs.iter().filter(|f| f.kind == FunKind::Task) {
                c.out.kinds[k].tasks.push(ir::Task { name: format!("{prefix}{}", f.name).into(), fun: usize::MAX })
            }
        }
    }
    for t in tree {
        let seats: Vec<Seat> = if t.is_part {
            let all = [&c.has, &c.lists].map(|all| all.get(&t.name).cloned().unwrap_or_default());
            all.concat().into_iter().map(|(kind, prefix)| Seat { kind, thing: t.name.clone(), prefix }).collect()
        } else {
            let kind = c.kinds.iter().position(|k| *k == t.name).expect("kind");
            vec![Seat { kind, thing: t.name.clone(), prefix: String::new() }]
        };
        if t.is_part && seats.is_empty() && !t.funs.is_empty() {
            return fail(format!("no object has {}, so nothing can use it yet", one(&t.name)), t.at);
        }
        for seat in seats {
            for f in &t.funs {
                let (id, _) = c.function(&seat, f, f.at)?;
                match f.kind {
                    FunKind::On if t.is_part => return fail("a part has no events of its own yet", f.at),
                    FunKind::On if &*f.name == "touch" => {
                        let ty = c.ty(&f.params[0].1)?;
                        let kinds = c.kinds_of(&ty);
                        if !c.out.kinds[seat.kind].columns.iter().any(|c| c.role == Role::Radius) {
                            return fail(format!("{} has no Body, so it cannot touch anyone", t.name), f.at);
                        }
                        c.out.kinds[seat.kind].touches.push((kinds, id))
                    }
                    FunKind::On => c.out.kinds[seat.kind].update = Some(id),
                    FunKind::Task => {
                        let name = format!("{}{}", seat.prefix, f.name);
                        let tasks = &mut c.out.kinds[seat.kind].tasks;
                        tasks.iter_mut().find(|t| *t.name == *name).expect("task").fun = id
                    }
                    FunKind::Function => {}
                }
            }
        }
    }
    let mut out = c.out;
    facts::find(&mut out);
    Ok(out)
}
/// Names that always mean the same. The functions are only taken as functions: a field can be called `max`.
const FIXED: [&str; 6] = ["self", "owner", "true", "false", "none", "dt"];
const BUILT: [&str; 7] = ["min", "max", "lerp", "vec", "say", "cue", "all"];
fn named(n: &str) -> Option<Ty> {
    NAMED.iter().find(|x| x.0 == n).map(|x| x.1.clone())
}

impl<'a> Checker<'a> {
    fn ty(&self, t: &Type) -> Res<Ty> {
        let ty = named(&t.name)
            .or_else(|| LIB.iter().find(|l| **l == &*t.name).map(|l| Ty::Lib(l)))
            .or_else(|| self.things.contains_key(&t.name).then(|| Ty::Link(t.name.clone())));
        match ty {
            None => fail(format!("there is no type called {}", t.name), t.at),
            Some(_) if t.maybe && t.list => {
                fail(format!("whoever is gone is no longer in a list, so write list of {}", t.name), t.at)
            }
            // a part is kept where it is written, and an object is only ever linked to
            Some(Ty::Link(n)) if t.list && self.things[&n].is_part => Ok(Ty::List(Box::new(Ty::Part(n)))),
            Some(ty @ (Ty::Num(..) | Ty::Vec(..) | Ty::Link(_))) if t.list => Ok(Ty::List(Box::new(ty))),
            Some(ty) if t.list => fail(format!("a list cannot hold {}", ty.show()), t.at),
            Some(Ty::Link(n)) if t.maybe => Ok(Ty::Maybe(n)),
            Some(_) if t.maybe => fail("only a link to an object or a part can be missing", t.at),
            Some(t) => Ok(t),
        }
    }
    /// Gives every field of an object and its parts a column.
    fn lay_out(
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
    fn column(&mut self, k: usize, name: String, ty: Ty, first: First, tuning: bool, from: At) -> Res<()> {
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

    /// Checks a function for one object, the first time that something asks for it.
    fn function(&mut self, seat: &Seat, f: &'a Fun, at: At) -> Res<(usize, Option<Ty>)> {
        let key = (seat.clone(), key_name(f));
        if let Some((id, gives)) = self.done.get(&key).cloned() {
            self.goes_to(self.deep + self.depth_of[id], at)?;
            return Ok((id, gives));
        }
        let id = self.out.funs.len();
        self.depth_of.push(0);
        let (from, before) = (self.deep, std::mem::replace(&mut self.deepest, self.deep));
        let name = format!("{}.{}{}", self.kinds[seat.kind], seat.prefix, f.name);
        let is_task = f.kind == FunKind::Task;
        self.out.funs.push(ir::Fun {
            kind: Some(seat.kind),
            name,
            shown: format!("{}{}", seat.prefix, f.name).into(),
            line: f.at.line,
            is_task,
            params: f.params.len() + seat.is_item() as usize,
            gives: None,
            locals: vec![],
            body: vec![],
            facts: facts::none(),
        });
        self.done.insert(key.clone(), (id, None));
        self.busy.push(key.clone());
        let mut b = Body {
            seat: seat.clone(),
            fun: f,
            vars: vec![],
            locals: if seat.is_item() { vec![("item".into(), ir::Ty::Count)] } else { vec![] },
            lent: BTreeMap::new(),
            here: BTreeSet::new(),
            needed: BTreeSet::new(),
            sets: Names::new(),
            gives: None,
            returned: false,
            loops: vec![],
            lost: BTreeMap::new(),
            names_part: false,
        };
        if f.kind == FunKind::On {
            let takes = match &*f.name {
                "update" => 0,
                "touch" => 1,
                _ => return fail(format!("there is no event called {}. Juke knows update and touch", f.name), f.at),
            };
            if f.params.len() != takes {
                let how = ["update hands over nothing", "touch hands over whom it touches, as in on touch(gem: Gem)"];
                return fail(how[takes], f.at);
            }
        }
        for (n, t) in &f.params {
            let ty = self.ty(t)?;
            if matches!(ty, Ty::Lib(_)) {
                return fail(format!("{} cannot be handed over", one(&t.name)), t.at);
            }
            if matches!(ty, Ty::List(_)) {
                return fail("a list cannot be handed over yet. Hand over whoever has it", t.at);
            }
            if f.kind == FunKind::On && !matches!(ty, Ty::Link(_)) {
                return fail("touch hands over an object or a part, and it is always there", t.at);
            }
            self.asks(&ty, t.at)?;
            b.declare(self, n, ty.clone(), t.at)?;
            // A function runs at once. A task has its first turn later, and by then anyone can be gone
            if !is_task && matches!(ty, Ty::Link(_)) {
                b.here.insert(n.to_string());
            }
        }
        let body = self.block(&mut b, &f.body)?;
        let gives = b.gives.flatten();
        if gives.is_some() && !b.returned {
            return fail(format!("{} gives something back in one place, so it has to in every other", f.name), at);
        }
        self.busy.pop();
        self.depth_of[id] = self.deepest - from;
        self.deepest = self.deepest.max(before);
        let fun = &mut self.out.funs[id];
        fun.gives = gives.as_ref().map(Ty::ir);
        fun.locals = b.locals;
        fun.body = body;
        if b.names_part {
            self.out.names_parts.insert(id);
        }
        self.sets.insert(id, b.sets);
        self.done.insert(key, (id, gives.clone()));
        Ok((id, gives))
    }
    /// Someone asks for anything with this part. Every object has to have one clear answer.
    fn asks(&self, t: &Ty, at: At) -> Res<()> {
        let Some(n) = t.who().filter(|n| self.things[*n].is_part) else { return Ok(()) };
        let all = self.has.get(n).map(|v| &v[..]).unwrap_or_default();
        if all.is_empty() && self.lists.contains_key(n) {
            return fail(format!("{} is only kept in lists, so there can be no link to one", one(n)), at);
        }
        if all.is_empty() {
            return fail(format!("no object has {}, so this can never happen", one(n)), at);
        }
        for (k, prefix) in all {
            if all.iter().any(|o| o.0 == *k && o.1 != *prefix) {
                return fail(
                    format!("{} has more than one {n}, so it is not clear which one is meant", self.kinds[*k]),
                    at,
                );
            }
        }
        Ok(())
    }
    fn kinds_of(&self, t: &Ty) -> Vec<usize> {
        t.who().map(|n| self.seats(n).iter().map(|s| s.kind).collect()).unwrap_or_default()
    }
    /// Every object that this name can stand for, with the way to the part.
    fn seats(&self, n: &Name) -> Vec<Seat> {
        if self.things[n].is_part {
            let all = self.has.get(n).map(|v| &v[..]).unwrap_or_default();
            all.iter().map(|(kind, prefix)| Seat { kind: *kind, thing: n.clone(), prefix: prefix.clone() }).collect()
        } else {
            let kind = self.kinds.iter().position(|k| k == n).expect("kind");
            vec![Seat { kind, thing: n.clone(), prefix: String::new() }]
        }
    }

    /// One more is inside of all the others. This does not have to be taken back if something is wrong, because then it ends.
    fn deeper(&mut self, at: At) -> Res<()> {
        self.deep += 1;
        self.goes_to(self.deep, at)
    }
    fn goes_to(&mut self, deep: u32, at: At) -> Res<()> {
        self.deepest = self.deepest.max(deep);
        if deep > DEEPEST {
            let what = "functions that call each other, with their blocks and brackets,";
            return fail(format!("this is nested too deeply: {what} can go {DEEPEST} deep"), at);
        }
        Ok(())
    }
    fn block(&mut self, b: &mut Body<'a>, all: &[Stmt]) -> Res<Vec<ir::Stmt>> {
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
    /// All fields of a part, for a list to keep: one that is written down here, or a copy of one that is in a list.
    fn whole(&mut self, b: &mut Body<'a>, n: &Name, x: &Expr, out: &mut Pre) -> Res<Vec<(usize, bool, ir::Expr)>> {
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
    /// Checks a loop. What is certain at its beginning has to be certain in every turn, so whatever a turn takes away
    /// is taken away, and the loop is checked again. Also gives back whether something leaves the loop early.
    fn again<T>(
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
    /// A body that gameplay code moves has to be moved from then on.
    fn moves(&self, p: &Place, out: &mut Pre, line: u32) {
        let role = |a: &(usize, usize)| self.out.kinds[a.0].columns[a.1].role;
        if p.at.iter().any(|a| matches!(role(a), Role::Velocity | Role::Gravity)) {
            let at = |k: usize| self.out.kinds[k].columns.iter().position(|c| c.role == Role::Moves).expect("body");
            let to = Place { who: p.who.clone(), at: p.at.iter().map(|a| (a.0, at(a.0))).collect() };
            out.push(ir::Stmt { line, kind: ir::St::Set(to, ir::Expr::Bool(true)) })
        }
    }
    fn fits(&self, want: &Ty, got: &Ty, at: At, what: &str) -> Res<()> {
        let ok = want == got
            || match (want, got) {
                (Ty::Maybe(_), Ty::Nobody) => true,
                (Ty::Maybe(a), Ty::Link(b)) => a == b,
                _ => false,
            };
        if ok {
            return Ok(());
        }
        if let (Some(w), Some(g)) = (want.who(), got.who())
            && self.things[w].is_part
            && !self.things[g].is_part
        {
            let k = self.kinds.iter().position(|k| k == g).expect("kind");
            return match self.has.get(w).into_iter().flatten().find(|h| h.0 == k) {
                Some((_, p)) => fail(
                    format!(
                        "{what} needs {}, but this is {}. Hand over its {}",
                        one(w),
                        one(g),
                        p.trim_end_matches('.')
                    ),
                    at,
                ),
                None => fail(format!("{what} needs {}, but this is {}, and that has none", one(w), one(g)), at),
            };
        }
        fail(format!("{what} needs {}, but this is {}", want.show(), got.show()), at)
    }
    /// An expression whose value is wanted, and not only the place. Parts become links to them.
    fn value(&mut self, b: &mut Body<'a>, x: &Expr, out: &mut Pre) -> Res<Got> {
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
    fn expr(&mut self, b: &mut Body<'a>, x: &Expr, out: &mut Pre) -> Res<Got> {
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
    fn arithmetic(&self, op: Op, a: Got, c: Got, at: At) -> Res<Got> {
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
    /// A condition, and who is certain to be there if it holds, or if it does not.
    #[allow(clippy::type_complexity)]
    fn condition(&mut self, b: &mut Body<'a>, x: &Expr, out: &mut Pre) -> Res<(ir::Expr, (Vec<String>, Vec<String>))> {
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
    fn must_be_here(&self, b: &Body, on: &Expr, g: &Got, at: At) -> Res<()> {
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
    /// For `attack` or `other.attack`: whose it is, where it is written, and its name.
    fn target(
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
    fn args(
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
    fn call(&mut self, b: &mut Body<'a>, x: &Expr, out: &mut Pre, wanted: bool) -> Res<Option<Got>> {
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
/// `Coin(worth: 1, worth: 2)` does not say which of the two is meant.
fn once(given: &[(Name, Expr)]) -> Res<()> {
    for (i, (n, x)) in given.iter().enumerate() {
        if given[..i].iter().any(|g| g.0 == *n) {
            return fail(format!("{n} is given twice"), x.at);
        }
    }
    Ok(())
}
/// Whether a path such as `self.foe.hero` goes through a field with one of these names.
fn leads_through(path: &str, names: &Names) -> bool {
    path.split('.').skip(1).any(|p| names.contains(p))
}
impl<'a> Body<'a> {
    fn local(&mut self, name: &str, ty: ir::Ty) -> usize {
        self.locals.push((name.into(), ty));
        self.locals.len() - 1
    }
    fn declare(&mut self, c: &Checker, n: &Name, ty: Ty, at: At) -> Res<usize> {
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
    fn settle(&mut self, g: &mut Got, out: &mut Pre, line: u32) {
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
    fn lend(&mut self, g: Got, out: &mut Pre, line: u32) -> Lent {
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
    /// Fields with these names may have changed, whoever has them.
    fn forget(&mut self, names: &Names) {
        if names.is_empty() {
            return;
        }
        self.sets.extend(names.iter().cloned());
        self.here.retain(|h| !leads_through(h, names))
    }
    /// Something that was worked out first keeps the value that it had, even if what comes later changes it.
    fn keep_order(&mut self, g: &mut Got, out: &mut Pre, from: usize, line: u32) {
        if out.len() > from && !g.x.is_fixed() {
            let i = self.local("first", g.ty.ir());
            let x = std::mem::replace(&mut g.x, ir::Expr::Local(i));
            out.insert(from, ir::Stmt { line, kind: ir::St::Let(i, x) })
        }
    }
}
fn use_list(t: &Ty) -> &'static str {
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
/// Whether something like this is in here, at any depth.
fn has(b: &[Stmt], what: &dyn Fn(&St) -> bool) -> bool {
    b.iter().any(|s| {
        what(&s.kind)
            || match &s.kind {
                St::If(_, a, b) => has(a, what) || has(b, what),
                St::While(_, b) | St::Each(_, _, b) => has(b, what),
                _ => false,
            }
    })
}
fn how_to_use(l: &str) -> &'static str {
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
/// An object can have several events of one name, as in `on touch(gem: Gem)` and `on touch(wolf: Wolf)`.
fn key_name(f: &Fun) -> Name {
    match &f.params[..] {
        [(_, t)] if f.kind == FunKind::On => format!("{}({})", f.name, t.name).into(),
        _ => f.name.clone(),
    }
}
fn text(x: &Expr) -> String {
    match &x.kind {
        Ex::Name(n) => n.to_string(),
        Ex::Dot(on, n) => format!("{}.{n}", text(on)),
        Ex::Call(f, _) => text(f),
        Ex::At(on, _) => format!("{}[...]", text(on)),
        _ => "this".into(),
    }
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

#[cfg(test)]
mod loop_tests {
    use super::{Res, look_at};
    use std::cell::Cell;

    thread_local! {
        pub(super) static FROM_SCRATCH: Cell<bool> = const { Cell::new(false) };
        pub(super) static PASSES: Cell<usize> = const { Cell::new(0) };
    }

    fn run(src: &str, fresh: bool) -> (Res<String>, usize) {
        PASSES.set(0);
        FROM_SCRATCH.set(fresh);
        // on this thread, because that is where the two above are
        let result = look_at(&src.into()).map(|p| crate::c::write(&p, "loops.jk"));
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
