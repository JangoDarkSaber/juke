//! The syntax tree to the intermediate form: names, types, units, and who may be gone.
//!
//! This file has the way through a game: every object and part, and every function once for each object that has it. What
//! that needs is next to it, in `check/`. `types` knows what a value is, `places` where it is kept, `library` what Juke
//! brings with it, and `here` who is certain to be there. `statements` and `expressions` go through the code, and write
//! the form. `alone` looks after the parts that no object has.
use crate::files::{Files, Game, Lines, in_order};
use crate::ir::{self, First, Place, Role};
use crate::names::plain;
use crate::room::{DEEPEST, with_room};
use crate::syntax::{At, Error, Expr, Fun, FunKind, Name, Res, Thing, fail};
use crate::{facts, identity};
use std::collections::{BTreeMap, BTreeSet};

mod alone;
mod expressions;
mod here;
mod library;
mod places;
mod statements;
mod types;
use library::BUILT;
use types::Ty;
pub(crate) use types::{is_taken, one};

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
    /// Which file each line is in. What is private can only be used there. See `may_use` in types.rs.
    lines: &'a Lines,
    kinds: Vec<Name>,
    fields: BTreeMap<(usize, String), Known>,
    /// Which objects have a part, and under which name.
    has: BTreeMap<Name, Vec<(usize, String)>>,
    /// Which objects keep a part in a list, and in which.
    lists: BTreeMap<Name, Vec<(usize, String)>>,
    /// How many kinds of objects there are. Behind them comes every part as a kind of its own, if there is one that no
    /// object has. See alone.rs.
    objects: usize,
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
/// A call of something that Juke brings with it, as the code has it.
#[derive(Clone, Copy)]
struct Call<'c> {
    n: &'c Name,
    args: &'c [Expr],
    at: At,
    /// Whether somebody asks for what it gives back.
    wanted: bool,
}

/// A game in one file, or in several.
pub fn check(files: impl Into<Files>) -> Res<ir::Program> {
    let files = files.into();
    with_room(|| look_at(&files, true))
}
/// The same for files that a game is still to use, so they can have parts and no object.
pub fn library(files: impl Into<Files>) -> Res<ir::Program> {
    let files = files.into();
    with_room(|| look_at(&files, false))
}
fn look_at(files: &Files, is_game: bool) -> Res<ir::Program> {
    let Game { tree, lines, names, scopes } = in_order(files, is_game)?;
    let done = look_through(&tree, &lines, names.reached).and_then(|p| {
        if p.kinds.is_empty() && (is_game || tree.is_empty()) {
            // half-saved files look like this, and taking one would empty the level
            let all = if files.0.len() > 1 { "game" } else { "file" };
            return fail(format!("there is no object in this {all}"), At { line: 1, col: 1 });
        }
        Ok(p)
    });
    match done {
        Ok(p) => Ok(ir::Program { lines, names: names.and_fields(&tree), ..p }),
        Err(e) => {
            let message = scopes.say(lines.which(e.at.line), &e.message);
            Err(lines.place(Error { message, ..e }))
        }
    }
}
/// The game reaches so many of them. The others are behind those.
fn look_through(tree: &[Thing], lines: &Lines, reached: usize) -> Res<ir::Program> {
    let mut c = Checker {
        things: BTreeMap::new(),
        lines,
        kinds: vec![],
        fields: BTreeMap::new(),
        has: BTreeMap::new(),
        lists: BTreeMap::new(),
        objects: 0,
        rows: BTreeMap::new(),
        out: ir::Program { id: identity::id(&tree[..reached]), ..Default::default() },
        done: BTreeMap::new(),
        busy: vec![],
        deep: 0,
        deepest: 0,
        depth_of: vec![],
        sets: BTreeMap::new(),
    };
    for t in tree {
        if is_taken(&plain(&t.name)) || c.things.insert(t.name.clone(), t).is_some() {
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
        c.kind(t)?
    }
    c.objects = c.kinds.len();
    c.tasks_of_parts(0);
    let (alone, others): (Vec<&Thing>, Vec<&Thing>) =
        tree.iter().partition(|t| t.is_part && !c.has.contains_key(&t.name) && !c.lists.contains_key(&t.name));
    let rows = c.out.rows.len();
    if !alone.is_empty() {
        c.every_part_alone(tree)?
    }
    // parts that nobody has come last, so that no function of the game has another number because of them
    for t in others.into_iter().chain(alone) {
        let mut seats: Vec<Seat> = if t.is_part {
            let all = [&c.has, &c.lists].map(|all| all.get(&t.name).cloned().unwrap_or_default());
            all.concat().into_iter().map(|(kind, prefix)| Seat { kind, thing: t.name.clone(), prefix }).collect()
        } else {
            let kind = c.kinds.iter().position(|k| *k == t.name).expect("kind");
            vec![Seat { kind, thing: t.name.clone(), prefix: String::new() }]
        };
        if seats.is_empty() {
            seats.push(c.alone(&t.name))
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
    if out.kinds.len() > c.objects {
        alone::leave_out(&mut out, c.objects, rows)
    }
    out.rows.iter_mut().for_each(|r| r.name = plain(&r.name).into());
    facts::find(&mut out);
    Ok(out)
}
/// Names that always mean the same.
const FIXED: [&str; 6] = ["self", "owner", "true", "false", "none", "dt"];

impl<'a> Checker<'a> {
    /// An object, or a part as if an object had it.
    fn kind(&mut self, t: &'a Thing) -> Res<()> {
        let k = self.kinds.len();
        self.kinds.push(t.name.clone());
        self.out.kinds.push(ir::Kind {
            name: t.called.clone(),
            columns: vec![],
            update: None,
            touches: vec![],
            tasks: vec![],
        });
        self.lay_out(k, t, "", &[], t.is_part as u32)?;
        for f in t.funs.iter().filter(|f| f.kind == FunKind::Task) {
            self.out.kinds[k].tasks.push(ir::Task { name: f.name.clone(), fun: usize::MAX })
        }
        Ok(())
    }
    /// Tasks of parts belong to the object that has the part. For every kind from this one on.
    fn tasks_of_parts(&mut self, from: usize) {
        for (part, all) in &self.has {
            for (k, prefix) in all.iter().filter(|(k, _)| *k >= from) {
                for f in self.things[part].funs.iter().filter(|f| f.kind == FunKind::Task) {
                    let name = format!("{prefix}{}", f.name).into();
                    self.out.kinds[*k].tasks.push(ir::Task { name, fun: usize::MAX })
                }
            }
        }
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
        let name = format!("{}.{}{}", self.out.kinds[seat.kind].name, seat.prefix, f.name);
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
        let Some(n) = t.who().filter(|n| self.things[*n].is_part && !self.is_alone()) else { return Ok(()) };
        let all = self.has.get(n).map(|v| &v[..]).unwrap_or_default();
        if all.is_empty() && self.lists.contains_key(n) {
            return fail(format!("{} is only kept in lists, so there can be no link to one", one(n)), at);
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
            if self.is_alone() || all.is_empty() && !self.lists.contains_key(n) {
                return vec![self.alone(n)];
            }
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
}
/// An object can have several events of one name, as in `on touch(gem: Gem)` and `on touch(wolf: Wolf)`.
fn key_name(f: &Fun) -> Name {
    match &f.params[..] {
        [(_, t)] if f.kind == FunKind::On => format!("{}({})", f.name, t.name).into(),
        _ => f.name.clone(),
    }
}
