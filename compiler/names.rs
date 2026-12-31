//! Who everybody in a game is, and what others call them. Three things are kept apart here:
//!
//! - **Who somebody is:** the file that an object or a part is written in, and its name there. No alias changes that, and live
//!   edits go by it.
//! - **What a file calls them:** that name, or the one that this file gives them with `as`. Nobody else knows it.
//! - **What the host calls an object:** its name, or the one that the main file gives it.
//!
//! What is private in a file is nobody else's business, so other files do not know it at all. The main file can still say what
//! the host calls a private object, because the host has to tell objects apart. Its code cannot use that name either.
//!
//! Here, everybody gets a name that is there once, such as `Health#3`, and nothing after this knows another one. Nobody can
//! write that. So nobody is taken for somebody else, and a message can use the names of the file that it is about.
//!
//! A world also remembers everybody who has ever been in it (`Past`), so that several edits cannot do what one may not.
use crate::check::is_taken;
use crate::files::Uses;
use crate::identity;
use crate::syntax::{Alias, At, Ex, Expr, Name, Over, Res, St, Stmt, Thing, fail};
use crate::world::Refusal;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt::{Display, Formatter};
use std::sync::Arc;

/// Who somebody is.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Id {
    /// As the host calls the file, as in `enemies/wolf.jk`. None if the whole game is one text without a name, because nobody
    /// knows which file that is, or whether it is one.
    pub file: Option<Arc<str>>,
    pub name: Name,
}
impl Display for Id {
    fn fmt(&self, f: &mut Formatter) -> std::fmt::Result {
        let file = match self.file.as_deref() {
            None => "a file without a name",
            Some("") => "the main file",
            Some(file) => file,
        };
        write!(f, "{} in {file}", self.name)
    }
}
/// An object or a part.
#[derive(Clone, PartialEq, Debug)]
pub struct Somebody {
    pub id: Id,
    pub is_object: bool,
    pub at: At,
    /// What the host calls an object, and where the game says so. The number of the program has this for parts as well.
    pub called: (Name, At),
    /// Everything that is written in there, as identity.rs writes it down, with a gap for everybody whom it names, and who
    /// they are.
    written: (Vec<u8>, Vec<usize>),
}
/// A field of an object that is a part, leads to somebody or keeps them.
#[derive(Clone, PartialEq, Debug)]
pub struct Field {
    /// Whose it is, by the place among all, and which one, as in `health.by`.
    pub of: usize,
    pub path: String,
    /// Who is in there.
    pub who: usize,
    pub line: u32,
}
/// Everybody in a game, in the order of the game.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Names {
    pub all: Vec<Somebody>,
    pub fields: Vec<Field>,
    /// The numbers that they have in the world that runs this. Nothing as long as none does.
    pub who: Vec<usize>,
}
/// Everybody who has ever been in a world. Each has a number there, which stays the same for as long as the game runs.
#[derive(Clone, Debug, Default)]
pub struct Past {
    /// Where each was last. A text without a name does not say that, so whoever has been in a file is still known by it.
    last: Vec<Id>,
    /// Who has been taken out. The last one is at the end.
    gone: Vec<Gone>,
    /// Whom the host has known by which name. No name ever comes to mean somebody else.
    host: BTreeMap<Name, usize>,
}
#[derive(Clone, Debug)]
struct Gone {
    who: usize,
    /// Where that was, also if it was in a text without a name.
    id: Id,
    /// What was written in there, and the numbers of everybody whom it named.
    written: (Vec<u8>, Vec<usize>),
}

/// A file of the game, as the parser has read it.
pub(crate) struct Read<'f> {
    /// Its name with and without `.jk`.
    pub file: &'f str,
    pub path: &'f str,
    pub named: Vec<(Name, At)>,
    pub aliases: Vec<Alias>,
    /// Files are known by their places among all of them.
    pub uses: Uses,
}
/// Whom a name in a file can mean, by their places among all.
#[derive(Clone, Copy)]
enum Found {
    One(usize),
    Two(usize, usize),
    /// What the main file calls a private object of another file. That is only for the host, and code cannot use it.
    Host(usize),
}
/// What each file calls whom.
pub(crate) struct Scopes {
    ids: Vec<Id>,
    knows: Vec<BTreeMap<Name, Found>>,
    aliases: Vec<BTreeMap<usize, Name>>,
}

/// Finds out whom every name means. After that, everybody has the same name everywhere. `home` has the file of each.
pub(crate) fn settle(read: &[Read], home: &[usize], tree: &mut [Thing]) -> Res<(Names, Scopes)> {
    let scopes = look_up(read, home, tree)?;
    every_name_is_clear(read, home, tree, &scopes)?;
    let given = name_for_the_host(read, home, tree, &scopes)?;
    rename(home, tree, &scopes);
    let one = |((t, id), at): ((&Thing, &Id), At)| {
        let (id, called) = (id.clone(), (t.called.clone(), at));
        Somebody { id, is_object: !t.is_part, at: t.at, called, written: identity::apart(t) }
    };
    let all = tree.iter().zip(&scopes.ids).zip(given).map(one).collect();
    Ok((Names { all, ..Default::default() }, scopes))
}
/// Where in the list everybody with this name is.
fn by_name<'a>(all: impl Iterator<Item = &'a Id>) -> BTreeMap<&'a Name, Vec<usize>> {
    let mut out: BTreeMap<_, Vec<_>> = BTreeMap::new();
    all.enumerate().for_each(|(i, id)| out.entry(&id.name).or_default().push(i));
    out
}
/// What each file calls whom: first what it says itself, and then what is public in the files that it uses.
fn look_up(read: &[Read], home: &[usize], tree: &[Thing]) -> Res<Scopes> {
    let has_files = read.len() > 1 || read.iter().any(|r| !r.file.is_empty());
    let file = |f: usize| has_files.then(|| read[f].file.into());
    let ids = tree.iter().zip(home).map(|(t, f)| Id { file: file(*f), name: t.name.clone() });
    let mut all = Scopes { ids: ids.collect(), knows: vec![], aliases: vec![] };
    let mut own: Vec<BTreeMap<Name, usize>> = vec![BTreeMap::new(); read.len()];
    for (i, t) in tree.iter().enumerate() {
        // if there are two in one file, both get the name of the first one, and the checker finds them
        own[home[i]].entry(t.name.clone()).or_insert(i);
    }
    for (f, r) in read.iter().enumerate() {
        let (mut says, mut aliases) = (own[f].clone(), BTreeMap::new());
        for Alias { of, from: (from, from_at), to: (to, at) } in &r.aliases {
            let of = read.iter().position(|o| *o.path == **of).expect("a file that was read");
            let Some(i) = own[of].get(from).copied() else {
                return fail(format!("there is no {from} in {}", read[of].file), *from_at);
            };
            if tree[i].is_private && (f > 0 || tree[i].is_part) {
                let host = if tree[i].is_part { "" } else { ". The main file can say what the host calls it" };
                return fail(private_in(from, read[of].file) + host, *from_at);
            }
            if let Some(name) = aliases.insert(i, to.clone()) {
                return fail(format!("{} already has another name in this file: {name}", all.ids[i]), *at);
            }
            let (mut who, mut other, mut at) = (i, says.insert(to.clone(), i), *at);
            // If only the other one is private, that one gets another name, because code here can only mean this one
            if let Some(o) = other.filter(|o| home[*o] != f && tree[*o].is_private && !tree[i].is_private) {
                at = r.aliases.iter().find(|a| a.to.0 == *to).expect("where it got its name").to.1;
                (who, other) = (o, Some(i))
            }
            let why = match other {
                Some(o) if home[o] == f => {
                    format!("there is {} {to} in this file", if tree[o].is_part { "a part" } else { "an object" })
                }
                Some(o) => format!("{to} is {} in this file", all.ids[o]),
                None if is_taken(to) => format!("{to} is something that Juke brings with it"),
                None => continue,
            };
            let (id, how) = (&all.ids[who], another(read[home[who]].path, &all.ids[who].name));
            return fail(format!("{why}, so {id} needs another name here, such as {how}"), at);
        }
        let mut knows: BTreeMap<Name, Found> = BTreeMap::new();
        let is_open = |i: &usize| !tree[*i].is_private && !aliases.contains_key(i);
        for (name, i) in r.uses.iter().flat_map(|u| &own[u.0]).filter(|n| is_open(n.1)) {
            let found = match knows.get(name) {
                Some(Found::One(o) | Found::Two(o, _) | Found::Host(o)) => Found::Two(*o, *i),
                None => Found::One(*i),
            };
            knows.insert(name.clone(), found);
        }
        for (name, i) in says {
            let is_for_code = home[i] == f || !tree[i].is_private;
            knows.insert(name, if is_for_code { Found::One(i) } else { Found::Host(i) });
        }
        all.knows.push(knows);
        all.aliases.push(aliases)
    }
    Ok(all)
}
/// Whoever names somebody has to know who that is.
fn every_name_is_clear(read: &[Read], home: &[usize], tree: &[Thing], scopes: &Scopes) -> Res<()> {
    let anywhere = by_name(scopes.ids.iter());
    let hidden = |i: usize| private_in(&scopes.ids[i].name, read[home[i]].file);
    for ((r, knows), aliases) in read.iter().zip(&scopes.knows).zip(&scopes.aliases) {
        for (name, at) in &r.named {
            let all = anywhere.get(name).map_or(&[][..], |a| a);
            let there: Vec<usize> = all.iter().copied().filter(|i| !tree[*i].is_private).collect();
            let why = match (knows.get(name), &there[..]) {
                (Some(Found::One(_)), _) => continue,
                (Some(Found::Host(i)), _) => format!("{name} is only a name for the host. {}", hidden(*i)),
                // one in a file that this one uses is more likely to be meant
                (None, []) => match all.iter().find(|i| r.uses.iter().any(|u| u.0 == home[**i])).or(all.first()) {
                    Some(i) => hidden(*i),
                    None => continue,
                },
                (Some(Found::Two(a, b)), _) => {
                    let [a, b] = [a, b].map(|i| &read[home[*i]]);
                    let how = with_another(r, b.path, name);
                    format!("{name} is in {} and in {}. Give one of them another name, as in {how}", a.file, b.file)
                }
                (None, [i, ..]) if aliases.contains_key(i) => {
                    format!("{} is called {} in this file", scopes.ids[*i], aliases[i])
                }
                (None, [i, ..]) => {
                    let files: Vec<String> = there.iter().map(|i| format!("{}.jk", read[home[*i]].path)).collect();
                    let how = use_it(read[home[*i]].path, home[*i] == 0);
                    format!("{name} is in {}. {how}", files.join(" and in "))
                }
            };
            return fail(why, *at);
        }
    }
    Ok(())
}
/// Why nobody else can use something: `water` in `crops.jk`, or in the main file if that has no name.
pub(crate) fn private_in(name: &str, file: &str) -> String {
    let file = if file.is_empty() { "the main file" } else { file };
    format!("{name} is private in {file}, so only that file can use it")
}
/// What to write so that a file knows what is in that one.
fn use_it(path: &str, is_main: bool) -> String {
    // the main file can have any name, because nobody has to name it. The others are here because of a `use`
    let fine = crate::files::as_name(path);
    if !is_main || fine == path {
        format!("Write \"use {path}\" at the top of this file to use it here")
    } else {
        format!("Call that file {fine}.jk, and write \"use {fine}\" at the top of this one")
    }
}
/// `CropsHealth` for the `Health` in `crops.jk`.
fn another(path: &str, name: &str) -> String {
    let file = path.rsplit('/').next().unwrap_or_default();
    let first = file.chars().take(1).map(|c| c.to_ascii_uppercase());
    first.chain(file.chars().skip(1)).chain(name.chars()).take(40).collect()
}
/// The line that gives somebody another name in this file, next to those that have one already.
fn with_another(r: &Read, path: &str, name: &str) -> String {
    let others = r.aliases.iter().filter(|a| *a.of == *path && *a.from.0 != *name);
    let others: String = others.map(|a| format!("{} as {}, ", a.from.0, a.to.0)).collect();
    format!("\"use {path} with {others}{name} as {}\"", another(path, name))
}
/// Finds out what the host calls everybody, and gives back where the game says so. The host has to tell objects apart, so nobody
/// can have the name of another one. It never hears of parts. But the number of the program has to say which of them is meant,
/// so one whose name is taken gets a number behind it.
fn name_for_the_host(read: &[Read], home: &[usize], tree: &mut [Thing], scopes: &Scopes) -> Res<Vec<At>> {
    let main = scopes.aliases.first();
    let mut taken: BTreeMap<Name, usize> = BTreeMap::new();
    for i in (0..tree.len()).filter(|i| !tree[*i].is_part).collect::<Vec<_>>() {
        let name = main.and_then(|m| m.get(&i)).unwrap_or(&tree[i].name).clone();
        if let Some(other) = taken.insert(name.clone(), i).filter(|o| scopes.ids[*o] != scopes.ids[i]) {
            // If only one of them is private, that one gets another name, because no code here can use the one that it has.
            // Otherwise the one that has got its name here, and whoever is in the main file has to keep it
            let hides = |k: usize| home[k] > 0 && tree[k].is_private;
            let has_one = main.is_some_and(|m| m.contains_key(&other));
            let is_other = if hides(other) != hides(i) { hides(other) } else { home[i] == 0 || has_one };
            let who = if is_other { other } else { i };
            let at = read[0].uses.iter().find(|u| u.0 == home[who]).map_or(At { line: 1, col: 1 }, |u| u.1);
            let how = with_another(&read[0], read[home[who]].path, &scopes.ids[who].name);
            let both = format!("{} and {} would both be called {name}", scopes.ids[other], scopes.ids[i]);
            return fail(format!("for the host, {both}. Give one of them another name in this file, as in {how}"), at);
        }
        tree[i].called = name
    }
    for (i, t) in tree.iter_mut().enumerate().filter(|t| t.1.is_part) {
        let mut n = 1;
        while taken.contains_key(&t.called) {
            n += 1;
            t.called = format!("{} {n}", t.name).into()
        }
        taken.insert(t.called.clone(), i);
    }
    let given = |t: &Thing| {
        let alias = read[0].aliases.iter().find(|a| !t.is_part && a.to.0 == t.called);
        alias.map_or(t.at, |a| a.to.1)
    };
    Ok(tree.iter().map(given).collect())
}
/// Gives everybody a name that is there once, wherever they are named.
fn rename(home: &[usize], tree: &mut [Thing], scopes: &Scopes) {
    let once: Vec<Name> = scopes.ids.iter().enumerate().map(|(i, id)| format!("{}#{i}", id.name).into()).collect();
    let who = |f: usize, n: &Name| match scopes.knows[f].get(n) {
        Some(Found::One(i)) => Some(*i),
        _ => None,
    };
    let mut kept = BTreeSet::new();
    for (t, f) in tree.iter().zip(home) {
        let lists = t.fields.iter().filter_map(|x| x.ty.as_ref()).filter(|t| t.list);
        kept.extend(lists.filter_map(|t| who(*f, &t.name)).filter(|i| tree[*i].is_part))
    }
    for (t, f) in tree.iter_mut().zip(home) {
        named_in(t, &mut |n, can_be_a_call| {
            // `Coin()` is a new part if a list keeps those, and a call otherwise, as in the checker
            if let Some(i) = who(*f, n).filter(|i| !can_be_a_call || kept.contains(i)) {
                *n = once[i].clone()
            }
        })
    }
}
/// Where somebody is among all, by a name that `rename` has given: 3 for `Health#3`.
pub(crate) fn place(name: &str) -> Option<usize> {
    name.split_once('#')?.1.parse().ok()
}
/// The same text with the names that everybody has in their own file: `Health` for `Health#3`.
pub(crate) fn plain(text: &str) -> String {
    let mut parts = text.split('#');
    let first = parts.next().unwrap_or_default().to_string();
    parts.fold(first, |out, p| out + p.trim_start_matches(|c: char| c.is_ascii_digit()))
}
/// Every place in an object or a part that names one, also itself, and whether it could be the call of a function as well.
fn named_in(t: &mut Thing, one: &mut dyn FnMut(&mut Name, bool)) {
    one(&mut t.name, false);
    t.fields.iter_mut().filter_map(|f| f.ty.as_mut()).for_each(|t| one(&mut t.name, false));
    for f in &mut t.funs {
        f.params.iter_mut().for_each(|p| one(&mut p.1.name, false));
        in_block(&mut f.body, one)
    }
}
fn in_block(b: &mut [Stmt], one: &mut dyn FnMut(&mut Name, bool)) {
    for s in b {
        match &mut s.kind {
            // whatever stands by itself or behind `start` is a call in any case
            St::Do(Expr { kind: Ex::Call(f, with), .. }) | St::Start(Expr { kind: Ex::Call(f, with), .. }) => {
                in_expr(f, one);
                with.iter_mut().for_each(|x| in_expr(x, one))
            }
            St::Let(_, x) | St::Wait(x) | St::Start(x) | St::Stop(x) | St::Needs(x) | St::Destroy(x) | St::Do(x) => {
                in_expr(x, one)
            }
            St::Return(x) => x.iter_mut().for_each(|x| in_expr(x, one)),
            St::Set(to, _, x) => [to, x].into_iter().for_each(|x| in_expr(x, one)),
            St::If(x, yes, no) => {
                in_expr(x, one);
                in_block(yes, one);
                in_block(no, one)
            }
            St::While(x, body) => {
                in_expr(x, one);
                in_block(body, one)
            }
            St::Each(_, over, body) => {
                match over {
                    Over::All(t) => one(&mut t.name, false),
                    Over::List(x) => in_expr(x, one),
                    Over::Count(from, to) => [from, to].into_iter().for_each(|x| in_expr(x, one)),
                }
                in_block(body, one)
            }
            St::Break | St::Continue => {}
        }
    }
}
fn in_expr(x: &mut Expr, one: &mut dyn FnMut(&mut Name, bool)) {
    match &mut x.kind {
        Ex::Num(..) | Ex::Text(_) | Ex::Name(_) => {}
        Ex::Dot(x, _) | Ex::Neg(x) | Ex::Not(x) => in_expr(x, one),
        Ex::Bin(_, a, b) | Ex::At(a, b) => [a, b].into_iter().for_each(|x| in_expr(x, one)),
        Ex::Call(f, with) => {
            match (&mut f.kind, with.first_mut().map(|x| &mut x.kind)) {
                (Ex::Name(n), None) => one(n, true),
                (Ex::Name(all), Some(Ex::Name(n))) if &**all == "all" => one(n, false),
                _ => in_expr(f, one),
            }
            with.iter_mut().for_each(|x| in_expr(x, one))
        }
        Ex::Make(n, given, place) => {
            one(n, false);
            given.iter_mut().map(|g| &mut g.1).chain(place.as_deref_mut()).for_each(|x| in_expr(x, one))
        }
        Ex::New(n, given) => {
            one(n, false);
            given.iter_mut().for_each(|g| in_expr(&mut g.1, one))
        }
    }
}
impl Scopes {
    /// A message about something in this file, with the names that everybody has there.
    pub(crate) fn say(&self, file: usize, message: &str) -> String {
        let mut parts = message.split('#');
        let mut out = parts.next().unwrap_or_default().to_string();
        for part in parts {
            let digits = part.find(|c: char| !c.is_ascii_digit()).unwrap_or(part.len());
            let place: Option<usize> = part[..digits].parse().ok();
            let Some(i) = place.filter(|i| self.ids.get(*i).is_some_and(|id| out.ends_with(&*id.name))) else {
                out = out + "#" + part;
                continue;
            };
            out.truncate(out.len() - self.ids[i].name.len());
            let name = self.calls(file, i);
            // "a Health" can become "an Energy"
            for a in ["a ", "an "] {
                if out.strip_suffix(a).is_some_and(|o| o.is_empty() || o.ends_with(' ')) {
                    out.truncate(out.len() - a.len());
                    out += crate::check::one(&name).strip_suffix(&*name).unwrap_or_default();
                    break;
                }
            }
            out = out + &name + &part[digits..]
        }
        out
    }
    fn calls(&self, file: usize, i: usize) -> String {
        let id = &self.ids[i];
        let has_it_alone = || self.ids.iter().filter(|o| o.name == id.name).count() == 1;
        match (self.aliases[file].get(&i), self.knows[file].get(&id.name)) {
            (Some(name), _) => name.to_string(),
            (_, Some(Found::One(k))) if *k == i => id.name.to_string(),
            // this file does not know them, and nobody else could be meant
            (_, None) if has_it_alone() => id.name.to_string(),
            _ => id.to_string(),
        }
    }
}

impl Names {
    /// Notes who is in the fields of every object, and of its parts. Only for a tree that has been checked: no part contains
    /// itself there.
    pub(crate) fn and_fields(mut self, tree: &[Thing]) -> Names {
        // an object, or a part of it, and what the names of its fields begin with
        let mut open: VecDeque<(usize, usize, String)> =
            (0..tree.len()).filter(|i| !tree[*i].is_part).map(|i| (i, i, String::new())).collect();
        while let Some((of, holds, before)) = open.pop_front() {
            for f in &tree[holds].fields {
                let Some((is_link, who)) = f.ty.as_ref().and_then(|t| Some((t.maybe, place(&t.name)?))) else {
                    continue;
                };
                let path = format!("{before}{}", f.name);
                if !is_link && tree[who].is_part {
                    open.push_back((of, who, format!("{path}.")))
                }
                self.fields.push(Field { of, path, who, line: f.at.line })
            }
        }
        self
    }
    /// Every object, with its place among all.
    fn objects(&self) -> impl Iterator<Item = (usize, &Somebody)> {
        self.all.iter().enumerate().filter(|(_, s)| s.is_object)
    }
    /// Whom somebody names, by their numbers.
    fn whom(&self, i: usize) -> Vec<usize> {
        self.all[i].written.1.iter().map(|w| self.who[*w]).collect()
    }
    /// Who everybody in a newer version is. That has to be certain, and whoever could be another one is somebody new:
    ///
    /// - Whoever has the same name in the same file as before is the same one, whatever is written in there now.
    /// - If one had a name before, and one has it now, but in another file, that one has moved. Nothing else may have changed.
    /// - Whoever was taken out can come back to that file. If others have ever had the name, everything has to be as it was.
    /// - A text without a name does not say where anybody is, unless they were in one right before it. So the name has to do, and
    ///   nobody else may ever have had it. It does not help if everything is as it was: another one can look the same, and there
    ///   is no file to tell the two apart.
    ///
    /// Gives back whoever has moved and is not the same any more.
    fn who(&self, new: &Names, past: &Past) -> Result<Vec<usize>, (usize, usize)> {
        let (before, now) = (by_name(self.all.iter().map(|s| &s.id)), by_name(new.all.iter().map(|s| &s.id)));
        let ever = by_name(past.last.iter());
        let (mut who, mut moved, mut back) = (vec![], vec![], vec![]);
        for (j, s) in new.all.iter().enumerate() {
            let [before, now, ever] = [&before, &now, &ever].map(|all| all.get(&s.id.name).map_or(&[][..], |a| a));
            let was_here = |k: usize, was: &Id| *was == s.id || past.last[k] == s.id;
            let have_files = |k: usize| s.id.file.is_some() && past.last[k].file.is_some();
            let from = match (before, now) {
                ([i], [_]) if have_files(self.who[*i]) => Some(*i),
                _ => None,
            };
            let is_as_it_was = |g: &Gone| s.id.file.is_some() && g.written.0 == s.written.0;
            let is_back = |g: &&Gone| was_here(g.who, &g.id) && (ever.len() == 1 || is_as_it_was(g));
            who.push(if let Some(i) = before.iter().find(|i| was_here(self.who[**i], &self.all[**i].id)) {
                Some(self.who[*i])
            } else if let Some(i) = from.filter(|i| self.all[*i].written.0 == s.written.0) {
                moved.push((i, j));
                Some(self.who[i])
            } else if let Some(g) = past.gone.iter().rfind(is_back) {
                if ever.len() > 1 {
                    back.push((from, j, &g.written.1))
                }
                Some(g.who)
            } else if let ([_], [k]) = (now, ever)
                && !have_files(*k)
            {
                Some(*k)
            } else if let Some(i) = from {
                return Err((i, j));
            } else {
                None
            })
        }
        // If everything has to be as it was, the same ones have to be named as well, and only now it is known who they are. Whoever
        // names somebody else is not back, and then whoever names that one is not back either
        let names = |who: &[Option<usize>], j: usize, whom: &[usize]| {
            new.all[j].written.1.iter().map(|w| who[*w]).eq(whom.iter().map(|k| Some(*k)))
        };
        while let Some(n) = back.iter().position(|(_, j, whom)| !names(&who, *j, whom)) {
            let (from, j, _) = back.remove(n);
            if let Some(i) = from {
                return Err((i, j));
            }
            who[j] = None
        }
        if let Some(changed) = moved.into_iter().find(|(i, j)| !names(&who, *j, &self.whom(*i))) {
            return Err(changed);
        }
        let mut next = past.last.len()..;
        Ok(who.into_iter().map(|k| k.or_else(|| next.next()).expect("there is no last number")).collect())
    }
    /// Whether this is the same program: the same everybody, in the same order, and with the same in them.
    pub fn is_same(&self, new: &Names) -> bool {
        let is_same = |(a, b): (&Somebody, &Somebody)| a.called.0 == b.called.0 && a.written == b.written;
        self.who == new.who && self.all.iter().zip(&new.all).all(is_same)
    }
    /// Whether a game that runs can go on with this version, as far as names go, and who everybody in there is then. Neither
    /// a name that the host has once known nor a field may come to mean somebody else.
    pub fn go_on(
        &self,
        new: &Names,
        past: &Past,
        in_level: &dyn Fn(&str) -> bool,
    ) -> Result<(Vec<usize>, Past), Refusal> {
        let refuse = |field: &str, at: At, message: String| {
            Err(Refusal { line: at.line, col: at.col, field: field.into(), message, ..Default::default() })
        };
        let who = match self.who(new, past) {
            Ok(who) => who,
            Err((i, j)) => {
                let (was, s) = (&past.last[self.who[i]], &new.all[j]);
                let why = format!("{was} has become {}, and is not the same any more", s.id);
                let how = "Save the move by itself first, and the change after that";
                return refuse(&was.name, s.at, format!("{why}. {how}"));
            }
        };
        for (j, Somebody { id, called: (called, at), .. }) in new.objects() {
            let Some(first) = past.host.get(called).filter(|k| **k != who[j]) else { continue };
            let was = &past.last[*first];
            let (is, how) = if was == id && id.file.is_some() {
                let how = "Bring it back as it was first, and save the change after that. If this is another one, it needs another name";
                ("which was taken out, and it is not certain that this is the same one".to_string(), how)
            } else {
                let how = "A name cannot come to mean another object while the game runs. Use another one, or start the game again";
                let is = if was == id { "this could be another one".into() } else { format!("it would be {id}") };
                (format!("and {is} now"), how)
            };
            return refuse(called, *at, format!("for the host, {called} is {was}, {is}. {how}"));
        }
        let now: BTreeMap<usize, &Somebody> = who.iter().copied().zip(&new.all).collect();
        for (i, Somebody { id, called: (was, _), .. }) in self.objects() {
            // an object that is gone, or a part now, is up to the runtime
            let Some(there) = now.get(&self.who[i]).filter(|n| n.is_object) else { continue };
            let (called, at) = &there.called;
            if called != was && in_level(was) {
                let why = format!("for the host, {id} is {was}, and some of them are in the level");
                return refuse(was, *at, format!("{why}. It can only be called {called} when they are gone"));
            }
        }
        let fields: BTreeMap<(usize, &str), usize> =
            self.fields.iter().map(|f| ((self.who[f.of], &*f.path), f.who)).collect();
        for f in &new.fields {
            let Some(i) = fields.get(&(who[f.of], &*f.path)).copied() else { continue };
            let (was, is) = (&self.all[i].id, &new.all[f.who].id);
            // with another name as well, it is up to the runtime, as for every type
            if was.name == is.name && self.who[i] != who[f.who] {
                let field = format!("{}.{}", new.all[f.of].called.0, f.path);
                let mut why = format!("{field} changed from {was} to {is}, which needs a migration");
                if new.all.iter().all(|s| s.id != *was) {
                    why += ". Several have had this name, so it is not certain that this is still the same one"
                }
                return refuse(&field, At { line: f.line, col: 0 }, why);
            }
        }
        let past = past.and(self, new, &who);
        Ok((who, past))
    }
}
impl Past {
    /// The same after an edit: where everybody is now, who has gone, and whom the host knows.
    fn and(&self, old: &Names, new: &Names, who: &[usize]) -> Past {
        let mut past = self.clone();
        let here: BTreeSet<usize> = who.iter().copied().collect();
        past.gone.retain(|g| !here.contains(&g.who));
        for (i, Somebody { id, written, .. }) in
            old.all.iter().enumerate().filter(|(i, _)| !here.contains(&old.who[*i]))
        {
            past.gone.push(Gone { who: old.who[i], id: id.clone(), written: (written.0.clone(), old.whom(i)) })
        }
        for (k, Somebody { id, .. }) in who.iter().zip(&new.all) {
            if *k == past.last.len() {
                past.last.push(id.clone())
            } else if id.file.is_some() {
                past.last[*k] = id.clone()
            }
        }
        past.host.extend(new.objects().map(|(j, s)| (s.called.0.clone(), who[j])));
        past
    }
}
