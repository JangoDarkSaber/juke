//! What a message proposes if a name is in the way. Whoever does what it says should have changed nothing else: every name in that
//! file means who it did, and everybody acts in the same order. If the compiler cannot know that, the message says what changes.
//! It only says whom a name means if nobody else can be meant after that.
//!
//! In a library, its `main.jk` is what the main file is for a game: it decides the order, and it gives others another name for
//! everybody outside. So there are two of them that a message can be about, and each has to be repaired in its own place.
use super::{Found, Id, Own, Read, Scopes, main_of, of, only_for, opens};
use crate::check::is_taken;
use crate::libraries::{Layout, can_use, line};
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

/// The game as its files are now. Where a `use` stands can decide who acts first. That is also in the number of the program, so
/// with another order, a game that was recorded does not fit any more.
#[derive(Clone, Copy)]
pub(super) struct Game<'a> {
    pub read: &'a [Read<'a>],
    pub home: &'a [usize],
    pub tree: &'a [Thing],
    pub scopes: &'a Scopes,
}
impl Game<'_> {
    fn library(&self, f: usize) -> Option<&str> {
        of(self.read[f].file)
    }
    /// What this file has to name to get at somebody, and what they are called there. What is in another library is known by its
    /// `main.jk`, and by the name that it has outside.
    fn named(&self, f: usize, i: usize) -> (usize, &Name) {
        let home = self.home[i];
        match self.library(home).filter(|l| self.library(f) != Some(l)).and_then(|l| main_of(self.read, l)) {
            Some(main) => (main, &self.scopes.outside[i].0),
            None => (home, &self.scopes.ids[i].name),
        }
    }
    /// Whether this file uses the file or the library that somebody is in.
    pub fn uses(&self, f: usize, i: usize) -> bool {
        self.read[f].uses.iter().any(|u| u.0 == self.named(f, i).0)
    }
    /// Whom another name is for, as in `use crops with Health as CropsHealth`, or why this file cannot give them one. That is
    /// somebody whom its code can use. The main file can also name an object that it cannot use, because this is then what the host
    /// calls it, and `main.jk` can do that in its own library.
    pub fn whom(&self, own: &Own, f: usize, to: usize, name: &Name) -> Result<usize, String> {
        let Game { read, home, tree, scopes } = *self;
        let (file, in_file) = (read[f].file, own[to].get(name).copied());
        let is_from_outside = self.library(f) != self.library(to);
        if let Some(i) = in_file.filter(|i| !tree[*i].is_private) {
            return Ok(i);
        }
        let inside = || (0..tree.len()).filter(|i| self.library(home[*i]) == self.library(to));
        let object = if is_from_outside {
            inside().find(|i| !tree[*i].is_part && scopes.outside[*i].0 == *name)
        } else {
            in_file.filter(|i| !tree[*i].is_part)
        };
        let says_it_for_others =
            if is_from_outside { f == 0 && of(file).is_none() } else { f == 0 || opens(file).is_some() };
        if let Some(i) = object {
            let who = match self.library(f) {
                _ if says_it_for_others => return Ok(i),
                Some(library) if !is_from_outside => format!("The main.jk of {library} can say what others call it"),
                Some(_) => "The main file of a game can say what the host calls it".into(),
                None => "The main file can say what the host calls it".into(),
            };
            return Err(format!("{}. {who}", only_for(name, file, read[home[i]].file)));
        }
        let it = in_file.or_else(|| inside().filter(|_| is_from_outside).find(|i| scopes.ids[*i].name == *name));
        Err(match it {
            Some(i) if !tree[i].is_part => {
                format!("{} is called {} outside of its library", scopes.ids[i], scopes.outside[i].0)
            }
            Some(i) => only_for(name, file, read[home[i]].file),
            None => format!("there is no {name} in {}", read[to].file),
        })
    }
    /// `CropsHealth` for the `Health` in `crops.jk`, and `WeatherHealth` for one that is somewhere in the library `weather`. If
    /// somebody in the game has that name, or the code here says it already, a number comes behind it.
    pub fn another(&self, f: usize, i: usize) -> String {
        let (r, scopes, (to, name)) = (&self.read[f], self.scopes, self.named(f, i));
        let file = line(r.file, self.read[to].path);
        let file = file.rsplit(['/', ' ']).next().unwrap_or_default();
        let first = file.chars().take(1).map(|c| c.to_ascii_uppercase());
        let both: String = first.chain(file.chars().skip(1)).chain(name.chars()).collect();
        let is_said = |n: &str| r.aliases.iter().map(|a| &a.to).chain(&r.named).any(|(name, _)| **name == *n);
        let all = || scopes.ids.iter().map(|id| &id.name).chain(scopes.outside.iter().map(|o| &o.0));
        let is_free = |n: &String| !is_taken(n) && all().all(|name| **name != **n) && !is_said(n);
        let ends = std::iter::once(String::new()).chain((2..).map(|n: usize| n.to_string()));
        let mut all = ends.map(|end| both.chars().take(40 - end.len()).collect::<String>() + &end);
        all.find(is_free).expect("there is always one more number")
    }
    /// The line that gives somebody another name in this file, next to those that have one already.
    pub fn with_another(&self, f: usize, i: usize) -> String {
        let (r, (to, name)) = (&self.read[f], self.named(f, i));
        let path = self.read[to].path;
        let others = r.aliases.iter().filter(|a| *a.of == *path && a.from.0 != *name);
        let others: String = others.map(|a| format!("{} as {}, ", a.from.0, a.to.0)).collect();
        format!("\"use {} with {others}{name} as {}\"", line(r.file, path), self.another(f, i))
    }

    /// The main file that decides the order of these two: that of their library if they are in the same one, and otherwise that of
    /// the game.
    fn decides(&self, f: usize, to: usize) -> usize {
        let library = self.library(f).filter(|l| self.library(to) == Some(l) && self.library(0) != Some(l));
        library.and_then(|l| main_of(self.read, l)).unwrap_or(0)
    }
    /// What a message calls a file, or for what is in another library, that library.
    fn show(&self, f: usize, other: usize) -> String {
        match self.library(other).filter(|l| self.library(f) != Some(l)) {
            Some(library) => format!("the library {library}"),
            None => self.read[other].file.into(),
        }
    }
    /// The first two files that change places if a file also uses that one, behind everything in it, and whether some of their
    /// objects act in another order then.
    fn moves(&self, f: usize, to: usize) -> Option<(usize, usize, bool)> {
        let now = Layout { read: self.read, more: None }.order();
        let places: BTreeMap<(usize, usize), usize> = now.into_iter().zip(0..).collect();
        let then: Vec<usize> =
            Layout { read: self.read, more: Some((f, to)) }.order().iter().map(|x| places[x]).collect();
        [true, false].into_iter().find_map(|objects| {
            let counts = |i: &usize| !(objects && self.tree[*i].is_part);
            let now = (0..self.tree.len()).filter(counts);
            let (a, b) = now.zip(then.iter().copied().filter(counts)).find(|(a, b)| a != b)?;
            Some((self.home[a], self.home[b], objects))
        })
    }
    /// The files that come before this one, although that main file does not name them. If it names these first and then this one,
    /// all at its end, everybody stays where they are.
    fn before(&self, main: usize, to: usize) -> Vec<usize> {
        let layout = Layout { read: self.read, more: None };
        let rest = layout.found(main).into_iter().skip(1 + layout.names(main));
        rest.take_while(|f| *f != to).collect()
    }
    /// The other names that this file says and does not know yet, if it uses some more files that have them. In front of them is
    /// which of these files that are.
    ///
    /// Code that comes from another file can have meant somebody else by each of them: something private there, or somebody whom
    /// only that file calls so. Nobody can see that from here, so this leaves none of them out.
    fn settles(&self, f: usize, more: &[usize], name: &Name) -> BTreeMap<Vec<usize>, BTreeSet<&str>> {
        let mut all: BTreeMap<Vec<usize>, BTreeSet<&str>> = BTreeMap::new();
        for (n, _) in self.read[f].named.iter().filter(|n| n.0 != *name && !self.scopes.knows[f].contains_key(&n.0)) {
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
    /// What changes if a file uses one more, and what would keep the order. A main file decides that, so one more has the best
    /// place at its end.
    fn one_more(&self, f: usize, to: usize, name: &Name) -> String {
        let (main, then) = (self.decides(f, to), self.then_they_mean(self.settles(f, &[to], name)));
        let Some((before, after, acts)) = self.moves(f, to) else {
            return if f == main { format!(", so that the order stays as it is{then}") } else { then };
        };
        // parts of a library only count if the game reaches them, and as long as a name is unclear, nobody knows whether it does
        let can_count =
            [before, after].iter().all(|f| self.library(*f).is_some() && self.library(*f) != self.library(0));
        let fit = if can_count && !acts { "may not fit" } else { "do not fit" };
        let [before, after] = [before, after].map(|f| self.show(main, f));
        let acts = if acts { ", so its objects act first" } else { "" };
        let what = format!("That puts {after} before {before}{acts}, and old recordings {fit}{then}");
        let lines = |all: &[usize]| {
            let one = |to: &usize| format!("\"use {}\"", line(self.read[main].file, self.read[*to].path));
            all.iter().map(one).collect::<Vec<_>>().join(" and ")
        };
        let first = self.before(main, to);
        let all = [&first[..], &[to]].concat();
        if f != main {
            let main = if main == 0 { "the main file" } else { self.read[main].file };
            return format!(". {what}. To keep the order, also write {} at the end of {main}", lines(&all));
        }
        // here, those that come before it can have such names too
        let mut then = self.settles(f, &all, name);
        then.remove(&vec![to]);
        format!(". {what}. To keep the order, write {} before it{}", lines(&first), self.then_they_mean(then))
    }

    /// What to write so that this file can use `it`, which has this name and is in that file.
    pub fn use_it(&self, f: usize, to: usize, name: &Name, it: &str) -> String {
        // the main file can have any name, because nobody has to name it. The others are here because of a `use`
        let path = line(self.read[f].file, self.read[to].path);
        let (fine, what) = (crate::files::as_name(&path), self.one_more(f, to, name));
        if to == 0 && fine != path {
            return format!("Call that file {fine}.jk, and write \"use {fine}\" at the top of this one{what}");
        }
        let place = match self.read[f].uses.last() {
            _ if f == self.decides(f, f) => "at the end of this file".into(),
            Some((last, _)) => format!("below \"use {}\"", line(self.read[f].file, self.read[*last].path)),
            None => "at the top of this file".into(),
        };
        format!("Write \"use {path}\" {place} to use {it} here{what}")
    }
    /// Two would have the same name for the host. Or if they are in one library, for everybody outside of it. So a main file has to
    /// give one of them another one: that of the game, or the `main.jk` of that library. This says which one, and how.
    pub fn both_would_be(&self, main: usize, outside: bool, name: &Name, [a, b]: [usize; 2]) -> (String, At) {
        let (scopes, r) = (self.scopes, &self.read[main]);
        let used = |k: usize| r.uses.iter().find(|u| u.0 == self.named(main, k).0);
        let means = |k: usize| matches!(scopes.knows[main].get(name), Some(Found::One(o)) if *o == k);
        // whether code in other files of the game can use it, or in other files of that library
        let is_open = |k: usize| !self.tree[k].is_private && can_use(r.file, self.read[self.home[k]].file);
        // only the main file of a game can name what is inside of other libraries
        let is_out_of_reach =
            |k: usize| of(r.file).is_some() && self.library(self.home[k]) != of(r.file) && !is_open(k);
        // What speaks against another name for one of them, the worst first. The name means this one in the main file. That is
        // always so for whoever is in there, and nobody could give them another one. Then, other files can use it. And last, the
        // main file would have to name so many others as well, or the order changes
        let against = |k: usize| {
            let to = self.named(main, k).0;
            let others = self.moves(main, to).map_or(0, |_| self.before(self.decides(main, to), to).len());
            (is_out_of_reach(k), means(k), is_open(k), others)
        };
        // if nothing makes a difference, it is the one that has got its name here, or else the later one
        let has_one = scopes.aliases[main].contains_key(&a);
        let is_a = against(a) < against(b) || against(a) == against(b) && has_one;
        let (who, stays) = if is_a { (a, b) } else { (b, a) };
        let [first, second] = [a, b].map(|k| &scopes.ids[k]);
        let whom = if outside { "outside of this library" } else { "for the host" };
        let both = format!("{whom}, {first} and {second} would both be called {name}");
        if is_out_of_reach(who) {
            let why =
                "Only the main file of a game can give one of them another name, and this one is in a library itself";
            return (format!("{both}. {why}"), r.first);
        }
        let how = self.with_another(main, who);
        let (place, at) = match used(who) {
            Some((_, at)) => (String::new(), *at),
            None => (format!(" at the end{}", self.one_more(main, self.named(main, who).0, name)), r.first),
        };
        // What a library calls an object is also what the host hears. It has never heard of a part, so if that one is new, another name
        // for the object would be a change for nothing
        let (what, then) = match outside {
            true if self.tree[stays].is_part => {
                let what = "Call the part something else, or give the object another name in this file";
                (what, ". The host calls it that as well, so old recordings do not fit")
            }
            true => ("Give one of them another name in this file", ". The host calls it that as well"),
            false => ("Give one of them another name in this file", ""),
        };
        // if the code here cannot use that one, it cannot have meant it
        if means(stays) && code_says(r, name) && is_open(who) {
            let it = called(name, &scopes.ids[stays]);
            let why = format!("In this file, {name} means {it}, so give the other one another name here");
            return (format!("{both}. {why}, as in {how}{place}{then}"), at);
        }
        (format!("{both}. {what}, as in {how}{place}{then}"), at)
    }
}
