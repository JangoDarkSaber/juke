//! What a message proposes if a name is in the way. Whoever does what it says should have changed nothing else: every name in that
//! file means who it did, and everybody acts in the same order. If the compiler cannot know that, the message says what changes.
//! It only says whom a name means if nobody else can be meant after that.
use super::{Found, Id, Read, Scopes};
use crate::check::is_taken;
use crate::syntax::{At, Name, Thing};
use std::collections::{BTreeMap, BTreeSet};

/// Whether the code in this file says a name.
pub(super) fn code_says(r: &Read, name: &Name) -> bool {
    r.named.iter().any(|n| n.0 == *name)
}
/// Two have a name in a file, and nobody knows whom the code there means by it. So this says whom it will mean.
pub(super) fn then_it_means(name: &Name, who: &Id) -> String {
    format!(". Then {name} in this file means {}", called(name, who))
}
/// `Flame in fire.jk`, or `the one in fire.jk` if that is the name that it is about.
fn called(name: &Name, who: &Id) -> String {
    if who.name == *name { format!("the one in {}", who.place()) } else { who.to_string() }
}
/// `CropsHealth` for the `Health` in `crops.jk`. If somebody in the game has that name, or the code here says it already, a number
/// comes behind it.
pub(super) fn another(r: &Read, ids: &[Id], path: &str, name: &str) -> String {
    let file = path.rsplit('/').next().unwrap_or_default();
    let first = file.chars().take(1).map(|c| c.to_ascii_uppercase());
    let both: String = first.chain(file.chars().skip(1)).chain(name.chars()).collect();
    let is_said = |n: &str| r.aliases.iter().map(|a| &a.to).chain(&r.named).any(|(name, _)| **name == *n);
    let is_free = |n: &String| !is_taken(n) && ids.iter().all(|id| *id.name != **n) && !is_said(n);
    let ends = std::iter::once(String::new()).chain((2..).map(|n: usize| n.to_string()));
    let mut all = ends.map(|end| both.chars().take(40 - end.len()).collect::<String>() + &end);
    all.find(is_free).expect("there is always one more number")
}
/// The line that gives somebody another name in this file, next to those that have one already.
pub(super) fn with_another(r: &Read, ids: &[Id], path: &str, name: &str) -> String {
    let others = r.aliases.iter().filter(|a| *a.of == *path && *a.from.0 != *name);
    let others: String = others.map(|a| format!("{} as {}, ", a.from.0, a.to.0)).collect();
    format!("\"use {path} with {others}{name} as {}\"", another(r, ids, path, name))
}

/// The game as its files are now. Where a `use` stands can decide who acts first. That is also in the number of the program, so
/// with another order, a game that was recorded does not fit any more.
pub(super) struct Game<'a> {
    pub read: &'a [Read<'a>],
    pub home: &'a [usize],
    pub tree: &'a [Thing],
    pub scopes: &'a Scopes,
}
impl Game<'_> {
    /// The first two files that change places if a file also uses that one, behind everything in it, and whether some of their
    /// objects act in another order then.
    fn moves(&self, at: usize, to: usize) -> Option<(usize, usize, bool)> {
        // breadth-first, as in files.rs. As the game is now, that is the order in `read`
        let (mut then, mut next) = (vec![0], 0);
        while let Some(f) = then.get(next).copied() {
            let more = (f == at).then_some(to);
            for to in self.read[f].uses.iter().map(|u| u.0).chain(more) {
                if !then.contains(&to) {
                    then.push(to)
                }
            }
            next += 1
        }
        [true, false].into_iter().find_map(|objects| {
            let has_some = |f: &usize| self.home.iter().zip(self.tree).any(|(h, t)| h == f && !(objects && t.is_part));
            let now = (0..self.read.len()).filter(has_some);
            let (a, b) = now.zip(then.iter().copied().filter(has_some)).find(|(a, b)| a != b)?;
            Some((a, b, objects))
        })
    }
    /// The files that come before this one, although the main file does not name them. If it names these first and then this one,
    /// all at its end, everybody stays where they are.
    fn before(&self, to: usize) -> Vec<usize> {
        (1 + self.read[0].uses.len()..to).collect()
    }
    /// The other names that this file says and does not know yet, if it uses some more files that have them. In front of them is
    /// which of these files that are.
    ///
    /// Code that comes from another file can have meant somebody else by each of them: something private there, or somebody whom
    /// only that file calls so. Nobody can see that from here, so this leaves none of them out.
    fn settles(&self, at: usize, more: &[usize], name: &Name) -> BTreeMap<Vec<usize>, BTreeSet<&str>> {
        let mut all: BTreeMap<Vec<usize>, BTreeSet<&str>> = BTreeMap::new();
        for (n, _) in self.read[at].named.iter().filter(|n| n.0 != *name && !self.scopes.knows[at].contains_key(&n.0)) {
            let is_it = |i: &usize| self.scopes.ids[*i].name == *n && !self.tree[*i].is_private;
            let has_it = |f: &usize| (0..self.tree.len()).filter(is_it).any(|i| self.home[i] == *f);
            all.entry(more.iter().copied().filter(has_it).collect()).or_default().insert(n);
        }
        all.remove(&vec![]);
        all
    }
    /// Says whom these names mean after that. If several files have one, it still means nobody.
    fn then_they_mean(&self, all: BTreeMap<Vec<usize>, BTreeSet<&str>>) -> String {
        let one = |(files, names): (Vec<usize>, BTreeSet<&str>)| {
            let (means, the_one) = if names.len() > 1 { ("mean", "the ones") } else { ("means", "the one") };
            let means = if files.len() > 1 { "could mean" } else { means };
            let who: Vec<String> = files.iter().map(|f| format!("{the_one} in {}", self.read[*f].file)).collect();
            let names: Vec<&str> = names.into_iter().collect();
            format!("{} in this file {means} {}", names.join(" and "), who.join(" or "))
        };
        let all: Vec<String> = all.into_iter().map(one).collect();
        if all.is_empty() { String::new() } else { format!(". Then {}", all.join(", and ")) }
    }
    /// What changes if a file uses one more, and what would keep the order. The main file decides that, so one more has the best
    /// place at its end.
    fn one_more(&self, at: usize, to: usize, name: &Name) -> String {
        let then = self.then_they_mean(self.settles(at, &[to], name));
        let Some((before, after, acts)) = self.moves(at, to) else {
            return if at == 0 { format!(", so that the order stays as it is{then}") } else { then };
        };
        let [before, after] = [before, after].map(|f| self.read[f].file);
        let acts = if acts { ", so its objects act first" } else { "" };
        let what = format!("That puts {after} before {before}{acts}, and old recordings do not fit{then}");
        let lines = |all: &[usize]| {
            let all: Vec<String> = all.iter().map(|f| format!("\"use {}\"", self.read[*f].path)).collect();
            all.join(" and ")
        };
        let first = self.before(to);
        let all = [&first[..], &[to]].concat();
        if at > 0 {
            return format!(". {what}. To keep the order, also write {} at the end of the main file", lines(&all));
        }
        // here, those that come before it can have such names too
        let mut then = self.settles(at, &all, name);
        then.remove(&vec![to]);
        format!(". {what}. To keep the order, write {} before it{}", lines(&first), self.then_they_mean(then))
    }

    /// What to write so that this file can use `it`, which has this name and is in that file.
    pub fn use_it(&self, at: usize, to: usize, name: &Name, it: &str) -> String {
        // the main file can have any name, because nobody has to name it. The others are here because of a `use`
        let (path, fine) = (self.read[to].path, crate::files::as_name(self.read[to].path));
        let what = self.one_more(at, to, name);
        if to == 0 && fine != path {
            return format!("Call that file {fine}.jk, and write \"use {fine}\" at the top of this one{what}");
        }
        let place = match self.read[at].uses.last() {
            _ if at == 0 => "at the end of this file".into(),
            Some((last, _)) => format!("below \"use {}\"", self.read[*last].path),
            None => "at the top of this file".into(),
        };
        format!("Write \"use {path}\" {place} to use {it} here{what}")
    }
    /// Two objects would have the same name for the host, so the main file has to give one of them another one. This says which
    /// one, and how.
    pub fn both_would_be(&self, name: &Name, [a, b]: [usize; 2]) -> (String, At) {
        let scopes = self.scopes;
        let used = |k: usize| self.read[0].uses.iter().find(|u| u.0 == self.home[k]);
        let means = |k: usize| matches!(scopes.knows[0].get(name), Some(Found::One(o)) if *o == k);
        // What speaks against another name for one of them, the worst first. The name means this one in the main file. That is
        // always so for whoever is in there, and nobody could give them another one. Then, other files can use it. And last, the
        // main file would have to name so many others as well, or the order changes
        let against = |k: usize| {
            let others = self.moves(0, self.home[k]).map_or(0, |_| self.before(self.home[k]).len());
            (means(k), !self.tree[k].is_private, others)
        };
        // if nothing makes a difference, it is the one that has got its name here, or else the later one
        let has_one = scopes.aliases[0].contains_key(&a);
        let is_a = against(a) < against(b) || against(a) == against(b) && has_one;
        let (who, stays) = if is_a { (a, b) } else { (b, a) };
        let how = with_another(&self.read[0], &scopes.ids, self.read[self.home[who]].path, &scopes.ids[who].name);
        let (place, at) = match used(who) {
            Some((_, at)) => (String::new(), *at),
            None => (format!(" at the end{}", self.one_more(0, self.home[who], name)), At { line: 1, col: 1 }),
        };
        let [first, second] = [a, b].map(|k| &scopes.ids[k]);
        let both = format!("for the host, {first} and {second} would both be called {name}");
        // if that one is private, the code here cannot have meant it
        if means(stays) && code_says(&self.read[0], name) && !self.tree[who].is_private {
            let it = called(name, &scopes.ids[stays]);
            let why = format!("In this file, {name} means {it}, so give the other one another name here");
            return (format!("{both}. {why}, as in {how}{place}"), at);
        }
        (format!("{both}. Give one of them another name in this file, as in {how}{place}"), at)
    }
}
