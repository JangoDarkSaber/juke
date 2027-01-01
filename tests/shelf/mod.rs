//! Random games with libraries. Here, everybody is known by their place in a list, so nothing in it depends on a name or a file.
//! The text is made from that. Names are in the way of each other everywhere, and every file gives others another name where it
//! has to.
//!
//! The same game can also be written down in two other ways that need no library: with each library as ordinary files, and with
//! everybody in a file of their own.
#![allow(dead_code)] // not every test needs all of it
use super::divide::Rng;
use juke::Files;
use std::collections::{BTreeMap, BTreeSet};

/// How somebody can name somebody else. Every one of them is a place in the text where the name of an object or a part can stand.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Way {
    /// A part that is in there.
    Has,
    /// A list of them. For parts, there is a function that makes one.
    Keeps,
    Link,
    /// A parameter of a function.
    Takes,
    /// `make` in a function.
    Makes,
    /// `all(Wolf).count`.
    Counts,
    /// `for each wolf in all(Wolf)`.
    Each,
    /// A function gives one back.
    Gives,
    /// A parameter of a task.
    Task,
    /// An object can have an event for whoever touches it.
    Touch,
}
use Way::*;
/// What a part is for. An object can have a part once, and then there can be links to it. One that is kept in a list is plain data.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum For {
    Objects,
    /// Who has it.
    Somebody(usize),
    Lists,
    Nobody,
}
#[derive(Clone, PartialEq, Debug)]
pub struct One {
    pub name: String,
    pub is_object: bool,
    pub role: For,
    /// Whether it is private.
    pub hides: bool,
    pub file: usize,
    /// Something in there that can change.
    pub n: usize,
    pub names: Vec<(Way, usize)>,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Line {
    Thing(usize),
    Use(usize),
}
#[derive(Clone, PartialEq, Debug)]
pub struct Shelf {
    /// Paths without `.jk`. The main file comes first. A library can use those that come later.
    pub files: Vec<String>,
    /// Nobody is ever taken out of this list. Whoever is gone stands in no file.
    pub all: Vec<One>,
    /// What stands in each file, from top to bottom.
    pub lines: Vec<Vec<Line>>,
    /// Who has another name in which file.
    pub other: Vec<BTreeMap<usize, String>>,
}
const NAMES: [&str; 7] = ["Spark", "Flame", "Door", "Wolf", "Coin", "Lamp", "Rock"];
const LIBRARIES: [&str; 5] = ["weather", "wind", "sky", "dice", "sound"];

pub fn library(file: &str) -> Option<&str> {
    file.strip_prefix("libraries/")?.split_once('/').map(|l| l.0)
}
impl Shelf {
    pub fn new(rng: &mut Rng) -> Shelf {
        let mut files = vec!["main".to_string()];
        files.extend(["clouds", "more/rain"].iter().take(rng.below(3)).map(|f| f.to_string()));
        let first = rng.below(LIBRARIES.len());
        for i in 0..1 + rng.below(4) {
            let library = LIBRARIES[(first + i) % LIBRARIES.len()];
            let inside = ["main", "clouds", "rain", "more/clouds"];
            files.extend(inside.iter().take(1 + rng.below(4)).map(|f| format!("libraries/{library}/{f}")))
        }
        let n = files.len();
        let mut s = Shelf { files, all: vec![], lines: vec![vec![]; n], other: vec![BTreeMap::new(); n] };
        // no file is empty, and there is an object
        s.add(0, true, rng);
        for file in (1..n).chain((0..rng.below(2 * n)).map(|_| rng.below(n)).collect::<Vec<_>>()) {
            s.add(file, rng.below(5) < 2, rng);
        }
        for i in 0..s.all.len() {
            for _ in 0..rng.below(4) {
                s.name_one(i, rng)
            }
        }
        s.everybody_is_used(rng);
        for f in 0..n {
            for _ in 0..rng.below(3) {
                let more: Vec<usize> = (0..n).filter(|to| s.can_name(f, *to) && !s.uses(f).contains(to)).collect();
                if !more.is_empty() {
                    let (to, at) = (more[rng.below(more.len())], rng.below(s.lines[f].len() + 1));
                    s.lines[f].insert(at, Line::Use(to))
                }
            }
        }
        s.settle(rng);
        s
    }
    /// Somebody new, at some place in this file. Nobody is there if all names are taken.
    pub fn add(&mut self, file: usize, is_object: bool, rng: &mut Rng) -> Option<usize> {
        let free: Vec<&str> = NAMES.into_iter().filter(|n| self.there(file).all(|i| self.all[i].name != *n)).collect();
        let name = free.get(rng.below(free.len().max(1)))?.to_string();
        let i = self.all.len();
        // whoever has a part was there before it, so no part can be in itself
        let can_have = |k: &usize| self.is_there(*k) && self.all[*k].role != For::Lists && self.depth(*k) < 5;
        let who: Vec<usize> = (0..i).filter(can_have).filter(|k| self.can_use(self.all[*k].file, file)).collect();
        let role = match rng.below(4) {
            _ if is_object => For::Objects,
            0 | 1 if !who.is_empty() => For::Somebody(who[rng.below(who.len())]),
            2 => For::Lists,
            _ => For::Nobody,
        };
        let by_another_file = matches!(role, For::Somebody(who) if self.all[who].file != file);
        let hides = !by_another_file && rng.below(6) == 0;
        self.all.push(One { name, is_object, role, hides, file, n: rng.below(3), names: vec![] });
        if let For::Somebody(who) = role {
            self.all[who].names.push((Has, i))
        }
        let at = rng.below(self.lines[file].len() + 1);
        self.lines[file].insert(at, Line::Thing(i));
        Some(i)
    }
    /// This one names one more, if there is anybody left.
    pub fn name_one(&mut self, i: usize, rng: &mut Rng) {
        let whom: Vec<(Way, usize)> = (0..self.all.len())
            .filter(|k| self.is_there(*k) && self.can_see(self.all[i].file, *k))
            .flat_map(|k| self.ways(i, k).into_iter().map(move |way| (way, k)))
            .filter(|new| !self.all[i].names.contains(new))
            .collect();
        if !whom.is_empty() {
            self.all[i].names.push(whom[rng.below(whom.len())])
        }
    }
    /// How this one could name that one.
    pub fn ways(&self, i: usize, to: usize) -> Vec<Way> {
        let (me, to) = (&self.all[i], &self.all[to]);
        let is_data = me.role == For::Lists;
        let all: &[Way] = match to.role {
            For::Lists => &[Keeps],
            For::Objects => &[Keeps, Link, Takes, Makes, Counts, Each, Gives, Task, Touch],
            _ => &[Link, Takes, Counts, Each, Gives, Task, Touch],
        };
        let can = |w: &&Way| match w {
            Touch => me.is_object,
            Keeps | Task => !is_data,
            _ => true,
        };
        all.iter().filter(can).copied().collect()
    }
    fn depth(&self, i: usize) -> usize {
        if let For::Somebody(who) = self.all[i].role { 1 + self.depth(who) } else { 0 }
    }

    pub fn is_there(&self, i: usize) -> bool {
        self.lines[self.all[i].file].contains(&Line::Thing(i))
    }
    pub fn there(&self, file: usize) -> impl Iterator<Item = usize> + '_ {
        self.lines[file].iter().filter_map(|l| if let Line::Thing(i) = l { Some(*i) } else { None })
    }
    pub fn uses(&self, file: usize) -> Vec<usize> {
        self.lines[file].iter().filter_map(|l| if let Line::Use(f) = l { Some(*f) } else { None }).collect()
    }
    pub fn library(&self, file: usize) -> Option<&str> {
        library(&self.files[file])
    }
    /// Whether a file decides for others: the main file of the game, or the `main.jk` of a library.
    pub fn is_main(&self, file: usize) -> bool {
        file == 0 || self.library(file).is_some_and(|l| self.files[file] == format!("libraries/{l}/main"))
    }
    /// The file that decides next to this one.
    fn main_of(&self, file: usize) -> usize {
        (0..self.files.len()).find(|f| self.is_main(*f) && self.library(*f) == self.library(file)).unwrap()
    }
    /// Whether one file can name another one with `use`.
    pub fn can_name(&self, file: usize, to: usize) -> bool {
        let first = |f: usize| self.main_of(f);
        file != to && (first(file) == first(to) || first(file) < first(to) && self.is_main(to))
    }
    /// Whether code in one file can use what is public in another one.
    pub fn can_use(&self, file: usize, to: usize) -> bool {
        to == file || self.can_name(file, to)
    }
    pub fn can_see(&self, file: usize, i: usize) -> bool {
        self.all[i].file == file || !self.all[i].hides && self.can_use(file, self.all[i].file)
    }
    /// What a file has to name to get at somebody.
    pub fn door(&self, file: usize, i: usize) -> usize {
        let home = self.all[i].file;
        if self.library(file) == self.library(home) { home } else { self.main_of(home) }
    }
    /// Everybody stands in a file that the game finds.
    fn everybody_is_used(&mut self, rng: &mut Rng) {
        for f in 0..self.files.len() {
            let doors: BTreeSet<usize> = self
                .there(f)
                .flat_map(|i| &self.all[i].names)
                .map(|(_, to)| self.door(f, *to))
                .filter(|to| *to != f)
                .collect();
            for to in doors.into_iter().filter(|to| !self.uses(f).contains(to)).collect::<Vec<_>>() {
                let at = rng.below(self.lines[f].len() + 1);
                self.lines[f].insert(at, Line::Use(to))
            }
        }
        loop {
            let found = self.found();
            let Some(f) = (0..self.files.len()).find(|f| !found.contains(f)) else { break };
            // what is inside of a library is found as soon as its `main.jk` is, and that comes before it
            let by: Vec<usize> = found.iter().copied().filter(|x| self.can_name(*x, f)).collect();
            let by = by[rng.below(by.len())];
            let at = rng.below(self.lines[by].len() + 1);
            self.lines[by].insert(at, Line::Use(f))
        }
    }
    pub fn found(&self) -> Vec<usize> {
        let mut found = vec![0];
        for next in 0.. {
            let Some(f) = found.get(next) else { break };
            let more: Vec<usize> = self.uses(*f).into_iter().filter(|to| !found.contains(to)).collect();
            found.extend(more)
        }
        found
    }

    /// What everybody is called outside of their library.
    pub fn outside(&self, i: usize) -> &str {
        let main = self.main_of(self.all[i].file);
        let other = self.other[main].get(&i).filter(|_| main > 0 && self.all[i].is_object);
        other.unwrap_or(&self.all[i].name)
    }
    pub fn for_the_host(&self, i: usize) -> &str {
        self.other[0].get(&i).map_or(self.outside(i), |n| n)
    }
    /// Gives others another name wherever that has to be, and sometimes without a reason.
    pub fn settle(&mut self, rng: &mut Rng) {
        for f in 0..self.files.len() {
            for to in self.uses(f) {
                let mut open: Vec<usize> = self.there(to).filter(|i| self.can_see(f, *i)).collect();
                open.retain(|i| self.door(f, *i) == to && rng.below(8) == 0);
                open.into_iter().for_each(|i| _ = self.other[f].entry(i).or_insert(format!("Its{i}")))
            }
        }
        self.settle_what_has_to_be(rng)
    }
    pub fn settle_what_has_to_be(&mut self, rng: &mut Rng) {
        while let Some((f, i, name)) = self.is_in_the_way() {
            let to = self.door(f, i);
            if !self.uses(f).contains(&to) {
                let at = rng.below(self.lines[f].len() + 1);
                self.lines[f].insert(at, Line::Use(to))
            }
            self.other[f].insert(i, format!("{name}{i}"));
        }
    }
    /// Whether every file uses those that it needs, and nobody needs another name.
    pub fn everything_is_used(&self) -> bool {
        let fine = |f: usize| {
            let mut whom = self.there(f).flat_map(|i| &self.all[i].names).map(|(_, to)| self.door(f, *to));
            whom.all(|to| to == f || self.uses(f).contains(&to))
        };
        (0..self.files.len()).all(fine)
    }
    pub fn needs_another_name(&self) -> bool {
        self.is_in_the_way().is_some()
    }
    /// The first one who needs another name, in which file, and what for.
    fn is_in_the_way(&self) -> Option<(usize, usize, &'static str)> {
        let objects = || (0..self.all.len()).filter(|i| self.is_there(*i) && self.all[*i].is_object);
        // outside of each library, nobody has the name of another object or of a part that everybody can use
        for main in (1..self.files.len()).filter(|f| self.is_main(*f)) {
            let open = self.there(main).filter(|i| !self.all[*i].is_object && !self.all[*i].hides);
            let mut taken: BTreeMap<&str, usize> = open.map(|i| (&*self.all[i].name, i)).collect();
            for i in objects().filter(|i| self.library(self.all[*i].file) == self.library(main)) {
                if let Some(other) = taken.insert(self.outside(i), i) {
                    return Some((main, if self.all[i].file == main { other } else { i }, "Out"));
                }
            }
        }
        let mut taken: BTreeMap<&str, usize> = BTreeMap::new();
        for i in objects() {
            if let Some(other) = taken.insert(self.for_the_host(i), i) {
                return Some((0, if self.all[i].file == 0 { other } else { i }, "Host"));
            }
        }
        // whoever says a name can only mean one
        for f in 0..self.files.len() {
            let has = |k: usize, i: usize| k != i && self.all[k].name == self.all[i].name;
            let knows = |i: usize| {
                let used = self.uses(f);
                let open = used.iter().flat_map(|to| self.there(*to)).filter(|k| self.can_see(f, *k));
                open.chain(self.there(f)).any(|k| has(k, i))
            };
            for (_, i) in self.there(f).flat_map(|i| &self.all[i].names) {
                if self.all[*i].file != f && !self.other[f].contains_key(i) && knows(*i) {
                    return Some((f, *i, "Its"));
                }
            }
        }
        None
    }

    /// Something happens to a part that is in a library and not among these, and says what. Nobody among them names it, but others
    /// can. No file names another one because of it, because such a line would count.
    pub fn change_others(&mut self, reached: &BTreeSet<usize>, rng: &mut Rng) -> Option<&'static str> {
        let in_libraries: Vec<usize> = (0..self.files.len()).filter(|f| self.library(*f).is_some()).collect();
        let others: Vec<usize> = (0..self.all.len()).filter(|i| self.is_there(*i) && !reached.contains(i)).collect();
        let some = others.get(rng.below(others.len().max(1))).copied();
        let what = match (rng.below(6), some) {
            (0 | 1, _) | (_, None) => {
                let file = in_libraries[rng.below(in_libraries.len())];
                let new = self.add(file, false, rng)?;
                // whoever has it would reach it
                if let For::Somebody(who) = self.all[new].role
                    && reached.contains(&who)
                {
                    self.all[who].names.pop();
                    self.all[new].role = For::Nobody
                }
                (0..3).for_each(|_| self.name_one(new, rng));
                "one more"
            }
            (2, Some(i)) => {
                self.take_out(i);
                "one less"
            }
            (3, Some(i)) => {
                let file = self.all[i].file;
                let is_free = |n: &&str| self.there(file).all(|k| self.all[k].name != *n);
                let free: Vec<&str> = NAMES.into_iter().filter(is_free).collect();
                self.all[i].name = free.get(rng.below(free.len().max(1)))?.to_string();
                "another name"
            }
            (4, Some(i)) => {
                self.all[i].n += 1;
                self.all[i].names.retain(|(way, _)| *way == Has || rng.below(3) > 0);
                self.name_one(i, rng);
                "something else in it"
            }
            (_, Some(i)) => {
                let (from, library) = (self.all[i].file, self.library(self.all[i].file).map(Into::<String>::into));
                let same: Vec<usize> =
                    in_libraries.into_iter().filter(|f| self.library(*f) == library.as_deref()).collect();
                let to = same[rng.below(same.len())];
                if to != from && self.there(to).any(|k| self.all[k].name == self.all[i].name) {
                    return None;
                }
                self.lines[from].retain(|l| *l != Line::Thing(i));
                let at = rng.below(self.lines[to].len() + 1);
                self.lines[to].insert(at, Line::Thing(i));
                self.all[i].file = to;
                // nobody can give another name to a part that they cannot use any more
                for f in (0..self.files.len()).filter(|f| !self.can_see(*f, i)).collect::<Vec<_>>() {
                    self.other[f].remove(&i);
                }
                "another place"
            }
        };
        // whom they name has to be in a file that is used there already
        for i in (0..self.all.len()).filter(|i| self.is_there(*i)).collect::<Vec<_>>() {
            let file = self.all[i].file;
            let knows = |k: usize| {
                self.is_there(k)
                    && self.can_see(file, k)
                    && (self.all[k].file == file || self.uses(file).contains(&self.door(file, k)))
            };
            let (fine, lost): (Vec<_>, Vec<_>) = self.all[i].names.iter().copied().partition(|n| knows(n.1));
            if !lost.is_empty() && reached.contains(&i) {
                return None;
            }
            // a part that somebody has cannot lose them without becoming another one
            if lost.iter().any(|n| n.0 == Has) {
                return None;
            }
            self.all[i].names = fine
        }
        if self.lines.iter().any(Vec::is_empty) {
            return None;
        }
        // other names are not in the number, unless they are for the host, and a new `use` can change the order
        let (lines, host) = (self.lines.clone(), self.names_for_the_host());
        self.settle_what_has_to_be(rng);
        (self.lines == lines && self.names_for_the_host() == host).then_some(what)
    }
    /// Somebody edits the game anywhere, and everybody in it can still be named by whoever names them. Says what it was.
    pub fn edit(&mut self, rng: &mut Rng) -> Option<&'static str> {
        let here: Vec<usize> = (0..self.all.len()).filter(|i| self.is_there(*i)).collect();
        let gone: Vec<usize> = (0..self.all.len()).filter(|i| !self.is_there(*i)).collect();
        if here.is_empty() {
            return None;
        }
        let (i, f) = (here[rng.below(here.len())], rng.below(self.files.len()));
        let what = match rng.below(10) {
            0 => {
                // a folder gets another name, or the name of another one, which gets this one
                let old = self.library(f)?.to_string();
                let new = LIBRARIES[rng.below(LIBRARIES.len())];
                let path = |l: &str| format!("libraries/{l}/");
                for file in &mut self.files {
                    if file.starts_with(&path(&old)) {
                        *file = file.replace(&path(&old), &path(new))
                    } else if file.starts_with(&path(new)) {
                        *file = file.replace(&path(new), &path(&old))
                    }
                }
                "a folder has another name"
            }
            1 if !self.is_main(f) => {
                let (folder, _) = self.files[f].rsplit_once(['/']).map_or(("", ""), |(a, b)| (a, b));
                let folder = if folder.is_empty() { String::new() } else { format!("{folder}/") };
                let new = format!("{folder}{}", ["rain", "clouds", "snow", "fog"][rng.below(4)]);
                if self.files.contains(&new) {
                    return None;
                }
                self.files[f] = new;
                "a file has another name"
            }
            2 | 3 => {
                let from = self.all[i].file;
                self.lines[from].retain(|l| *l != Line::Thing(i));
                let at = rng.below(self.lines[f].len() + 1);
                self.lines[f].insert(at, Line::Thing(i));
                self.all[i].file = f;
                "somebody moves"
            }
            4 => {
                self.all[i].n = rng.below(3);
                "something else is in there"
            }
            5 => {
                self.take_out(i);
                "somebody is gone"
            }
            6 if !gone.is_empty() => {
                // as they were, or nearly so, and where they were or somewhere else
                let i = gone[rng.below(gone.len())];
                if rng.below(3) == 0 {
                    self.all[i].n = rng.below(3)
                }
                if rng.below(3) == 0 {
                    self.all[i].file = f
                }
                let file = self.all[i].file;
                self.lines[file].push(Line::Thing(i));
                "somebody is back"
            }
            7 => {
                let new = self.add(f, rng.below(5) < 2, rng)?;
                self.name_one(new, rng);
                // somebody has to reach it
                let others: Vec<usize> = here
                    .iter()
                    .copied()
                    .filter(|k| !self.ways(*k, new).is_empty() && self.can_see(self.all[*k].file, new))
                    .collect();
                if let Some(k) = others.get(rng.below(others.len().max(1))) {
                    let ways = self.ways(*k, new);
                    self.all[*k].names.push((ways[rng.below(ways.len())], new))
                }
                "somebody new"
            }
            8 => {
                self.all[i].hides ^= true;
                "somebody is private, or not any more"
            }
            _ => {
                self.other[0].retain(|_, _| rng.below(2) == 0);
                "the host has other names"
            }
        };
        let others = (0..self.all.len()).filter(|i| self.is_there(*i));
        let can_be_named =
            |i: usize| self.all[i].names.iter().all(|n| self.is_there(n.1) && self.can_see(self.all[i].file, n.1));
        let is_fine = others.clone().all(can_be_named);
        let twice = others.clone().any(|i| {
            others
                .clone()
                .any(|k| i != k && self.all[i].file == self.all[k].file && self.all[i].name == self.all[k].name)
        });
        if !is_fine || twice || !others.clone().any(|i| self.all[i].is_object) {
            return None;
        }
        for file in &mut self.lines {
            file.retain(|l| matches!(l, Line::Thing(_)) || rng.below(4) > 0)
        }
        for f in 0..self.files.len() {
            let gives: Vec<usize> = self.other[f].keys().copied().filter(|i| self.is_there(*i)).collect();
            for i in gives {
                let for_others = self.all[i].is_object
                    && self.is_main(f)
                    && (f == 0 || self.library(f) == self.library(self.all[i].file));
                if self.all[i].file == f || !self.can_see(f, i) && !for_others || !self.can_name(f, self.door(f, i)) {
                    self.other[f].remove(&i);
                }
            }
        }
        self.everybody_is_used(rng);
        // whoever is called something else here has to be in a file that is used here
        for f in 0..self.files.len() {
            let uses = self.uses(f);
            let doors: BTreeMap<usize, usize> = self.other[f].keys().map(|i| (*i, self.door(f, *i))).collect();
            self.other[f].retain(|i, _| uses.contains(&doors[i]))
        }
        self.settle_what_has_to_be(rng);
        (!self.lines.iter().any(Vec::is_empty)).then_some(what)
    }
    fn names_for_the_host(&self) -> Vec<String> {
        (0..self.all.len()).filter(|i| self.all[*i].is_object).map(|i| self.for_the_host(i).to_string()).collect()
    }
    /// Takes somebody out of the game, and nobody names them any more.
    pub fn take_out(&mut self, i: usize) {
        let file = self.all[i].file;
        self.lines[file].retain(|l| *l != Line::Thing(i));
        for o in &mut self.all {
            o.names.retain(|n| n.1 != i);
            if o.role == For::Somebody(i) {
                o.role = For::Nobody
            }
        }
        self.other.iter_mut().for_each(|o| _ = o.remove(&i))
    }

    /// An object or a part as it is written in a file. Each way to name somebody is a place of its own.
    fn code(&self, i: usize, hides: bool, called: &dyn Fn(usize) -> String) -> String {
        let o = &self.all[i];
        let word = if o.is_object { "object" } else { "part" };
        let mut out = format!("{}{word} {} {{\n    n = {}\n", if hides { "private " } else { "" }, o.name, o.n);
        for (k, (way, to)) in o.names.iter().enumerate() {
            let (x, is_object) = (called(*to), self.all[*to].is_object);
            out += &match way {
                Has => format!("    f{k}: {x}\n"),
                Keeps if is_object => format!("    f{k}: list of {x}\n"),
                Keeps => format!("    f{k}: list of {x}\n    function g{k}() {{ f{k}.add({x}(n: {k})) }}\n"),
                Link => format!("    f{k}: {x}?\n"),
                Takes => format!("    function g{k}(x: {x}) {{ x.n += {k} }}\n"),
                Makes => format!("    function g{k}() {{ make {x}(n: {k}) }}\n"),
                Counts => format!("    function g{k}() {{ n += all({x}).count }}\n"),
                Each => format!("    function g{k}() {{\n        for each x in all({x}) {{ x.n += {k} }}\n    }}\n"),
                Gives => {
                    let body = format!("        for each x in all({x}) {{ return x }}\n        return none\n");
                    format!("    function g{k}() {{\n{body}    }}\n")
                }
                Task => format!("    task g{k}(x: {x}) {{\n        wait 1s\n        n += {k}\n    }}\n"),
                Touch => format!("    on touch(x: {x}) {{ n += {k} }}\n"),
            }
        }
        if o.is_object {
            out += "    age = 0\n    body: Body(radius: 1m)\n    on update {\n        age += 1\n";
            out += "        if age == 2 { start rest() }\n    }\n";
            out += "    task rest() {\n        wait 0.1s\n        n += 100\n    }\n"
        }
        // a text that only this one says
        out + &format!("    function call() {{ cue(\"{} {}\") }}\n}}\n", o.name, o.n)
    }
    /// Who gets another name in this file, and what they are called before that. Code can use them, or else that is only for others.
    fn gives(&self, f: usize, to: usize, for_others: bool) -> String {
        let given = self.other[f].iter().filter(|(i, _)| self.is_there(**i) && self.door(f, **i) == to);
        let with = given.filter(|(i, _)| for_others || self.can_see(f, **i)).map(|(i, other)| {
            let own = if self.all[*i].file == to { &self.all[*i].name } else { self.outside(*i) };
            format!("{own} as {other}")
        });
        let with: Vec<String> = with.collect();
        if with.is_empty() { String::new() } else { format!(" with {}", with.join(", ")) }
    }
    fn text(&self, f: usize, line: &dyn Fn(usize) -> String) -> String {
        let called =
            |i: usize| self.other[f].get(&i).filter(|_| self.all[i].file != f).unwrap_or(&self.all[i].name).clone();
        let one = |l: &Line| match l {
            Line::Thing(i) => self.code(*i, self.all[*i].hides, &called),
            Line::Use(to) => format!("use {}\n", line(*to)),
        };
        self.lines[f].iter().map(one).collect()
    }
    /// The files as a host hands them over.
    pub fn files(&self) -> Files {
        let one = |f: usize| {
            let line = |to: usize| {
                let path = match self.library(to) {
                    Some(l) if self.library(f) == Some(l) => self.files[to].split_once(l).unwrap().1[1..].to_string(),
                    Some(l) => format!("library {l}"),
                    None => self.files[to].clone(),
                };
                path + &self.gives(f, to, true)
            };
            (format!("{}.jk", self.files[f]), self.text(f, &line))
        };
        Files((0..self.files.len()).map(one).collect())
    }
    /// The same people in the same files, and none of them is a library. There is one more file in front of all that, which only says
    /// what the host calls everybody. So the order can be another one.
    pub fn without_libraries(&self) -> Files {
        let path = |f: usize| if f == 0 { "game".into() } else { self.files[f].replace("libraries/", "of/") };
        let mut first = String::new();
        for f in 0..self.files.len() {
            let other = |i: &usize| self.all[*i].is_object && self.for_the_host(*i) != self.all[*i].name;
            let with = self.there(f).filter(other).map(|i| format!("{} as {}", self.all[i].name, self.for_the_host(i)));
            let with: Vec<String> = with.collect();
            let with = if with.is_empty() { String::new() } else { format!(" with {}", with.join(", ")) };
            first += &format!("use {}{with}\n", path(f))
        }
        let one = |f: usize| (format!("{}.jk", path(f)), self.text(f, &|to| path(to) + &self.gives(f, to, false)));
        Files(std::iter::once(("main.jk".into(), first)).chain((0..self.files.len()).map(one)).collect())
    }
    /// These, in this order, each in a file of their own. The main file names one after the other, so nothing is left to decide.
    pub fn one_by_one(&self, all: &[usize]) -> Files {
        let with = |i: usize, other: &str| match &self.all[i].name {
            name if name == other => format!("use one{i}\n"),
            name => format!("use one{i} with {name} as {other}\n"),
        };
        let called = |i: usize| if self.all[i].is_object { self.for_the_host(i) } else { &self.all[i].name };
        let mut out = vec![("main.jk".to_string(), all.iter().map(|i| with(*i, called(*i))).collect())];
        for i in all {
            let whom: BTreeSet<usize> = self.all[*i].names.iter().map(|n| n.1).filter(|to| to != i).collect();
            let uses: String = whom.iter().map(|to| with(*to, &format!("Its{to}"))).collect();
            let name = |to: usize| if to == *i { self.all[to].name.clone() } else { format!("Its{to}") };
            out.push((format!("one{i}.jk"), uses + &self.code(*i, false, &name)))
        }
        Files(out)
    }
    /// Who this is, by the file and the name in there.
    pub fn who(&self, file: &str, name: &str) -> usize {
        let is_it = |i: &usize| format!("{}.jk", self.files[self.all[*i].file]) == file && self.all[*i].name == name;
        (0..self.all.len()).find(|i| is_it(i) && self.is_there(*i)).unwrap_or_else(|| panic!("{name} in {file}"))
    }
}
