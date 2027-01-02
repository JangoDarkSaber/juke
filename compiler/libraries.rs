//! A library is a folder with a `main.jk`. From outside, it is like one file: others can use what is public in there, and it has
//! one place in the order of a game. What is in its other files is for the library alone.
//!
//! What the host calls a file says which library it is in, as in `libraries/weather/clouds.jk`. Where a library really is, nobody
//! here knows, and nothing depends on it.
use crate::names::Read;
use crate::syntax::{Res, fail};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// What is in this folder can only be used as a library.
pub(crate) const FOLDER: &str = "libraries/";

/// The library that a file is in: `weather` for `libraries/weather/clouds.jk`. The files of a game are in none.
pub(crate) fn of(file: &str) -> Option<&str> {
    file.strip_prefix(FOLDER)?.split_once('/').map(|(name, _)| name)
}
/// The library that a file opens for others, if it is the `main.jk` of one.
pub(crate) fn opens(file: &str) -> Option<&str> {
    of(file).filter(|name| ["main", "main.jk"].contains(&&file[FOLDER.len() + name.len() + 1..]))
}
/// Which file `use` means, as the host calls it. A file looks for others from the folder of its library, or from that of the main
/// file if it is in none. Libraries are all in one place, whoever uses them.
pub(crate) fn from(file: &str, path: &str) -> String {
    match of(file) {
        Some(name) if !path.starts_with(FOLDER) => format!("{FOLDER}{name}/{path}"),
        _ => path.into(),
    }
}
/// What to write behind `use` in one file to name another one: `crops`, `library weather`, or `clouds` inside of a library.
pub(crate) fn line(file: &str, path: &str) -> String {
    match of(path) {
        Some(name) if of(file) == Some(name) => path[FOLDER.len() + name.len() + 1..].into(),
        Some(name) => format!("library {name}"),
        None => path.into(),
    }
}
/// The `main.jk` of a library, among the files that have been read.
pub(crate) fn main_of(read: &[Read], library: &str) -> Option<usize> {
    read.iter().position(|r| opens(r.file) == Some(library))
}
/// Whether code in one file can use what is public in another one.
pub(crate) fn can_use(from: &str, file: &str) -> bool {
    of(from) == of(file) || opens(file).is_some()
}

/// What stands in a file, from top to bottom: something of its own, or a line that names another file.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Step {
    Thing,
    Uses(usize),
}
/// What is in a file, or in everything that counts as one.
enum Has {
    /// Which file it is in, and which of the things in there it is.
    Thing(usize, usize),
    /// Somebody who has a place here.
    Goes(usize),
    /// Another library. Only the files of one library have their places here.
    Names(usize),
}
/// The files of a game and what each of them names, or how that would be if one of them also named another one at its end.
pub(crate) struct Layout<'r> {
    pub read: &'r [Read<'r>],
    pub more: Option<(usize, usize)>,
}
impl Layout<'_> {
    /// The order in which everything counts, as docs/specification.md says it: which file it is in, and which of the things in
    /// there it is. The main file goes from top to bottom, and everything in a file that it names stands at that place. Those that
    /// only others name come behind all of that, breadth-first.
    ///
    /// **For this, a library is one file.** Inside of it, its own main file decides in the same way, and what its files say about
    /// other libraries counts as if it stood in that one file. So a library can be divided, and no game notices.
    pub fn order(&self) -> Vec<(usize, usize)> {
        let all = breadth_first(0, &|f| self.inside(f)).1;
        all.into_iter().filter_map(|x| if let Has::Thing(f, n) = x { Some((f, n)) } else { None }).collect()
    }
    /// Everybody who has a place next to this main file, in the order in which they are found: for a game its own files and every
    /// library, which is its main file here, and for a library its own files.
    pub fn found(&self, main: usize) -> Vec<usize> {
        breadth_first(main, &|f| if main == 0 { self.inside(f) } else { self.alone(f) }).0
    }
    /// How many of them the main file names itself. They come first.
    pub fn names(&self, main: usize) -> usize {
        let has_a_place = |to: usize| main == 0 || self.library(to) == self.library(main);
        self.read[main].uses.iter().filter(|u| has_a_place(u.0)).count()
    }
    fn library(&self, f: usize) -> Option<&str> {
        of(self.read[f].file)
    }
    fn alone(&self, f: usize) -> Vec<Has> {
        let mut things = 0..;
        let one = |step: Step| match step {
            Step::Thing => Has::Thing(f, things.next().expect("there is no last number")),
            Step::Uses(to) if self.library(to) == self.library(f) => Has::Goes(to),
            Step::Uses(to) => Has::Names(to),
        };
        let more = self.more.filter(|m| m.0 == f).map(|m| Step::Uses(m.1));
        self.read[f].steps.iter().copied().chain(more).map(one).collect()
    }
    /// The files next to the main file count one by one. That is so for a library as well, if somebody looks at it by itself.
    fn inside(&self, f: usize) -> Vec<Has> {
        let is_one = self.library(f) != self.library(0);
        let all = if is_one { breadth_first(f, &|f| self.alone(f)).1 } else { self.alone(f) };
        all.into_iter().map(|x| if let Has::Names(to) = x { Has::Goes(to) } else { x }).collect()
    }
}
/// Everybody who is found from the first one on, and everything in there.
fn breadth_first(first: usize, inside: &dyn Fn(usize) -> Vec<Has>) -> (Vec<usize>, Vec<Has>) {
    let (mut found, mut seen, mut all) = (vec![first], BTreeSet::from([first]), vec![inside(first)]);
    let mut next = 0;
    while next < all.len() {
        for i in 0..all[next].len() {
            if let Has::Goes(to) = all[next][i]
                && seen.insert(to)
            {
                found.push(to);
                all.push(inside(to))
            }
        }
        next += 1
    }
    let mut rest: BTreeMap<usize, Vec<Has>> = found.iter().copied().zip(all).collect();
    let own = |all: Vec<Has>| all.into_iter().filter(|x| !matches!(x, Has::Goes(_)));
    let mut things = vec![];
    for x in rest.remove(&first).into_iter().flatten() {
        match x {
            Has::Goes(to) => things.extend(rest.remove(&to).into_iter().flat_map(own)),
            x => things.push(x),
        }
    }
    things.extend(found.iter().filter_map(|f| rest.remove(f)).flat_map(own));
    (found, things)
}

/// Which other libraries each one uses, in the order in which its files name them.
fn needs<'r>(read: &'r [Read]) -> BTreeMap<&'r str, Vec<&'r str>> {
    let mut all: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for r in read {
        let Some(library) = of(r.file) else { continue };
        let others = r.uses.iter().filter_map(|u| of(read[u.0].file)).filter(|l| *l != library);
        all.entry(library).or_default().extend(others)
    }
    all
}
/// Why one file cannot use another one: that is in a library that needs the one of this file already. Gives back both, and whoever
/// is between, as short as possible.
pub(crate) fn needs_this<'r>(read: &'r [Read], file: &str, other: &'r str) -> Option<Vec<&'r str>> {
    let (here, there) = (of(file)?, of(other).filter(|l| of(file) != Some(l))?);
    let needs = needs(read);
    let (mut ways, mut seen) = (VecDeque::from([vec![there]]), BTreeSet::from([there]));
    while let Some(way) = ways.pop_front() {
        let last = way[way.len() - 1];
        if last == here {
            return Some(way);
        }
        for l in needs.get(last).into_iter().flatten().filter(|l| seen.insert(l)) {
            ways.push_back([&way[..], &[*l]].concat())
        }
    }
    None
}
/// `rain uses wind, and wind uses weather`.
pub(crate) fn who_uses_whom(way: &[&str]) -> String {
    let steps: Vec<String> = way.windows(2).map(|two| format!("{} uses {}", two[0], two[1])).collect();
    let (last, others) = steps.split_last().expect("there are two at least");
    if others.is_empty() { last.clone() } else { format!("{}, and {last}", others.join(", ")) }
}
/// Libraries cannot need each other. Then each can be looked at, moved and changed by itself. The first line that is in a circle is
/// the one that is wrong.
pub(crate) fn no_circles(read: &[Read]) -> Res<()> {
    let needs = needs(read);
    let mut who_needs: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (library, needed) in &needs {
        needed.iter().for_each(|l| who_needs.entry(l).or_default().push(library))
    }
    // whoever needs nobody, or only those who are fine, is fine. This has how many of them everybody still waits for
    let mut left: BTreeMap<&str, usize> = needs.iter().map(|(library, needed)| (*library, needed.len())).collect();
    let mut fine: Vec<&str> = left.iter().filter(|(_, n)| **n == 0).map(|(library, _)| *library).collect();
    while let Some(library) = fine.pop() {
        left.remove(library);
        for user in who_needs.get(library).into_iter().flatten() {
            let waits = left.get_mut(user).expect("it waits for this one");
            *waits -= 1;
            if *waits == 0 {
                fine.push(user)
            }
        }
    }
    for r in read.iter().filter(|r| of(r.file).is_some_and(|l| left.contains_key(l))) {
        for (used, at) in &r.uses {
            let Some(back) = needs_this(read, r.file, read[*used].file) else { continue };
            let all = [&back[back.len() - 1..], &back].concat();
            let why = "Libraries cannot use each other in a circle, because those that need each other are one";
            return fail(format!("{}. {why}", who_uses_whom(&all)), *at);
        }
    }
    Ok(())
}
