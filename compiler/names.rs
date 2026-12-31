//! Who everybody in a game is, and what others call them. Three things are kept apart here:
//!
//! - **Who somebody is:** the file that an object or a part is written in, and its name there. No alias changes that.
//! - **What a file calls them:** that name, or the one that this file gives them with `as`. Nobody else knows it.
//! - **What the host calls an object:** its name, or the one that the main file gives it.
//!
//! Here, everybody gets a name that is there once, such as `Health#3`, and nothing after this knows another one. Nobody can
//! write that. So nobody is taken for somebody else, and a message can use the names of the file that it is about.
use crate::check::is_taken;
use crate::files::Uses;
use crate::syntax::{Alias, At, Ex, Expr, Name, Over, Res, St, Stmt, Thing, fail};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{Display, Formatter};
use std::sync::Arc;

/// Who somebody is.
#[derive(Clone, PartialEq, Debug)]
pub struct Id {
    /// As the host calls the file, as in `enemies/wolf.jk`. Nothing if the game is one text without a name.
    pub file: Arc<str>,
    pub name: Name,
}
impl Display for Id {
    fn fmt(&self, f: &mut Formatter) -> std::fmt::Result {
        let Id { file, name } = self;
        if file.is_empty() { write!(f, "{name}") } else { write!(f, "{name} in {file}") }
    }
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
}
/// What each file calls whom.
pub(crate) struct Scopes {
    ids: Vec<Id>,
    knows: Vec<BTreeMap<Name, Found>>,
    aliases: Vec<BTreeMap<usize, Name>>,
}

/// Finds out whom every name means. After that, everybody has the same name everywhere. `home` has the file of each.
pub(crate) fn settle(read: &[Read], home: &[usize], tree: &mut [Thing]) -> Res<Scopes> {
    let scopes = look_up(read, home, tree)?;
    every_name_is_clear(read, home, &scopes)?;
    name_for_the_host(read, home, tree, &scopes)?;
    rename(home, tree, &scopes);
    Ok(scopes)
}
/// What each file calls whom: first what it says itself, and then what is in the files that it uses.
fn look_up(read: &[Read], home: &[usize], tree: &[Thing]) -> Res<Scopes> {
    let ids = tree.iter().zip(home).map(|(t, f)| Id { file: read[*f].file.into(), name: t.name.clone() });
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
            let who = &all.ids[i];
            if let Some(name) = aliases.insert(i, to.clone()) {
                return fail(format!("{who} already has another name in this file: {name}"), *at);
            }
            let why = match says.insert(to.clone(), i) {
                Some(o) if home[o] == f => {
                    format!("there is {} {to} in this file", if tree[o].is_part { "a part" } else { "an object" })
                }
                Some(o) => format!("{to} is {} in this file", all.ids[o]),
                None if is_taken(to) => format!("{to} is something that Juke brings with it"),
                None => continue,
            };
            let how = another(read[of].path, from);
            return fail(format!("{why}, so {who} needs another name here, such as {how}"), *at);
        }
        let mut knows: BTreeMap<Name, Found> = BTreeMap::new();
        for (name, i) in r.uses.iter().flat_map(|u| &own[u.0]).filter(|n| !aliases.contains_key(n.1)) {
            let found = match knows.get(name) {
                Some(Found::One(o) | Found::Two(o, _)) => Found::Two(*o, *i),
                None => Found::One(*i),
            };
            knows.insert(name.clone(), found);
        }
        knows.extend(says.into_iter().map(|(name, i)| (name, Found::One(i))));
        all.knows.push(knows);
        all.aliases.push(aliases)
    }
    Ok(all)
}
/// Whoever names somebody has to know who that is.
fn every_name_is_clear(read: &[Read], home: &[usize], scopes: &Scopes) -> Res<()> {
    let mut anywhere: BTreeMap<&Name, Vec<usize>> = BTreeMap::new();
    scopes.ids.iter().enumerate().for_each(|(i, id)| anywhere.entry(&id.name).or_default().push(i));
    for ((r, knows), aliases) in read.iter().zip(&scopes.knows).zip(&scopes.aliases) {
        for (name, at) in &r.named {
            let there = anywhere.get(name).map_or(&[][..], |a| a);
            let why = match (knows.get(name), there) {
                (Some(Found::One(_)), _) | (None, []) => continue,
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
/// Finds out what the host calls everybody. The host has to tell objects apart, so nobody
/// can have the name of another one. It never hears of parts. But the number of the program has to say which of them is meant,
/// so one whose name is taken gets a number behind it.
fn name_for_the_host(read: &[Read], home: &[usize], tree: &mut [Thing], scopes: &Scopes) -> Res<()> {
    let main = scopes.aliases.first();
    let mut taken: BTreeMap<Name, usize> = BTreeMap::new();
    for i in (0..tree.len()).filter(|i| !tree[*i].is_part).collect::<Vec<_>>() {
        let name = main.and_then(|m| m.get(&i)).unwrap_or(&tree[i].name).clone();
        if let Some(other) = taken.insert(name.clone(), i).filter(|o| scopes.ids[*o] != scopes.ids[i]) {
            // the one that has got its name here can get another one, and whoever is in the main file has to keep it
            let who = if home[i] == 0 || main.is_some_and(|m| m.contains_key(&other)) { other } else { i };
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
    Ok(())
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
