//! What docs/specification.md says about the files of a game, read from their text: which file a line with `use` means, who stands
//! where in the order, whom a name can mean, what the host calls an object, and whom the game reaches. This is not how the
//! compiler does it, and it shares nothing with that.
//!
//! It only knows texts that are written as cleanly as those in the tests: everything begins in the first column and ends there.
#![allow(dead_code)] // not every test needs all of it
use juke::Files;
use std::collections::{BTreeMap, BTreeSet};

/// Somebody, by the file and the name in there.
pub type Who = (String, String);

pub fn text<'f>(f: &'f Files, file: &str) -> &'f str {
    &f.0.iter().find(|t| t.0 == file).unwrap_or_else(|| panic!("there is no {file} in {f:?}")).1
}
/// The library that a file is in.
pub fn library(file: &str) -> Option<&str> {
    file.strip_prefix("libraries/")?.split_once('/').map(|l| l.0)
}
/// A line with `use`: which file it means, and who gets which name.
pub struct Use<'f> {
    pub file: String,
    pub gives: Vec<(&'f str, &'f str)>,
}
fn used<'f>(file: &str, line: &'f str) -> Option<Use<'f>> {
    let line = line.strip_prefix("use ")?;
    let (path, with) = line.split_once(" with ").unwrap_or((line, ""));
    let gives = with.split(", ").filter_map(|w| w.split_once(" as ")).collect();
    let file = match (path.strip_prefix("library "), library(file)) {
        (Some(name), _) => format!("libraries/{name}/main.jk"),
        (_, Some(own)) => format!("libraries/{own}/{path}.jk"),
        _ => format!("{path}.jk"),
    };
    Some(Use { file, gives })
}
pub fn uses<'f>(f: &'f Files, file: &str) -> Vec<Use<'f>> {
    text(f, file).lines().filter_map(|l| used(file, l)).collect()
}
/// What a line begins: the name, whether it is an object, and whether it is private.
fn begins(line: &str) -> Option<(&str, bool, bool)> {
    let open = line.strip_prefix("private ").unwrap_or(line);
    let (word, rest) = open.split_once(' ')?;
    let is_thing = ["object", "part"].contains(&word);
    is_thing.then(|| (rest.split(' ').next().unwrap(), word == "object", open != line))
}
/// Everything in a file: the name, and whether it is private.
pub fn things_in(f: &Files, file: &str) -> Vec<(String, bool)> {
    text(f, file).lines().filter_map(begins).map(|(name, _, is_private)| (name.to_string(), is_private)).collect()
}

/// What stands in a file, from top to bottom.
enum Line {
    Thing(Who, bool),
    Use(String),
}
/// Everybody in a game in the order of the game: file, name, and whether it is an object.
///
/// A main file goes from top to bottom, and everything in a file that it names stands in the place of that line. Those that only
/// others name come after that, round by round. A library is one file in this, and its own main file goes through it in the same
/// way. What its files say about other libraries then stands in that one file.
pub fn in_order(f: &Files) -> Vec<(String, String, bool)> {
    let main = &f.0[0].0;
    let lines = |file: &str| -> Vec<Line> {
        let one = |l: &str| match begins(l) {
            Some((name, is_object, _)) => Some(Line::Thing((file.into(), name.into()), is_object)),
            None => used(file, l).map(|u| Line::Use(u.file)),
        };
        text(f, file).lines().filter_map(one).collect()
    };
    let whole = |file: &str| match library(file).filter(|l| library(main) != Some(l)) {
        Some(l) => one_after_the_other(file, &lines, &|other| library(other) == Some(l)),
        None => lines(file),
    };
    let thing = |l: Line| match l {
        Line::Thing((file, name), is_object) => (file, name, is_object),
        Line::Use(file) => panic!("{file} has no place"),
    };
    one_after_the_other(main, &whole, &|_| true).into_iter().map(thing).collect()
}
/// One list of everything behind a main file. Lines about files that have no place in there stay as they are.
fn one_after_the_other(main: &str, lines: &dyn Fn(&str) -> Vec<Line>, has_a_place: &dyn Fn(&str) -> bool) -> Vec<Line> {
    let named = |l: &Line| if let Line::Use(to) = l { Some(to.clone()).filter(|to| has_a_place(to)) } else { None };
    let own = |file: &str| lines(file).into_iter().filter(|l| named(l).is_none());
    let (mut all, mut round, mut seen) = (vec![], vec![], BTreeSet::from([main.to_string()]));
    for line in lines(main) {
        match named(&line) {
            None => all.push(line),
            Some(file) => {
                all.extend(own(&file));
                seen.insert(file.clone());
                round.push(file)
            }
        }
    }
    while !round.is_empty() {
        for file in std::mem::take(&mut round).iter().flat_map(|f| lines(f)).filter_map(|l| named(&l)) {
            if seen.insert(file.clone()) {
                all.extend(own(&file));
                round.push(file)
            }
        }
    }
    all
}

/// Everybody whom a name can mean in the code of a file. What the file says itself comes first: what is in there, and the names
/// that it gives to others. After that comes what is public in the files that it uses. What the main file calls something that its
/// code cannot use is only for the host, and in the way of everybody else.
pub fn can_mean(f: &Files, file: &str, name: &str) -> Vec<Who> {
    let own = things_in(f, file).into_iter().filter(|t| t.0 == name);
    let mut here: Vec<Who> = own.map(|t| (file.to_string(), t.0)).collect();
    let (mut used, mut is_for_the_host) = (vec![], false);
    for Use { file, gives } in uses(f, file) {
        let things = things_in(f, &file);
        // an object that is inside of a library is not in the file that the line means
        is_for_the_host |= gives.iter().any(|g| g.1 == name && things.iter().all(|t| t.0 != g.0));
        for (own, is_private) in things {
            let who = (file.clone(), own.clone());
            match gives.iter().find(|g| g.0 == own) {
                Some((_, to)) if *to == name && is_private => is_for_the_host = true,
                Some((_, to)) if *to == name => here.push(who),
                None if own == name && !is_private => used.push(who),
                _ => {}
            }
        }
    }
    if here.is_empty() && !is_for_the_host { used } else { here }
}
/// Whether code in a file could use somebody, if it named the right file.
pub fn can_use(f: &Files, file: &str, (of, name): &Who) -> bool {
    let is_private = things_in(f, of).iter().any(|t| t.0 == *name && t.1);
    let is_open = library(of) == library(file) || library(of).is_some_and(|l| *of == format!("libraries/{l}/main.jk"));
    file == of || is_open && !is_private
}
/// What the host calls each object. A library says what its objects are called outside, and the main file of the game goes by that.
pub fn for_the_host(f: &Files) -> BTreeMap<Who, String> {
    let objects = in_order(f).into_iter().filter(|t| t.2);
    let mut all: BTreeMap<Who, String> = objects.map(|(file, name, _)| ((file, name.clone()), name)).collect();
    let is_there = |file: &String| f.0.iter().any(|t| t.0 == *file);
    let libraries: BTreeSet<String> = all.keys().filter_map(|w| library(&w.0)).map(Into::into).collect();
    for main in libraries.iter().map(|l| format!("libraries/{l}/main.jk")).filter(is_there) {
        for u in uses(f, &main).iter().filter(|u| library(&u.file) == library(&main)) {
            give(&mut all, |who| (who.0 == u.file).then(|| who.1.clone()), &u.gives)
        }
    }
    let main = &f.0[0].0;
    let outside = all.clone();
    for u in uses(f, main) {
        let is_from_outside = library(&u.file) != library(main);
        give(
            &mut all,
            |who| match is_from_outside {
                // what is public in `main.jk` comes first, and that can be a part as well
                true if who.0 == u.file || things_in(f, &u.file).iter().all(|t| t.1 || t.0 != outside[who]) => {
                    (library(&who.0) == library(&u.file)).then(|| outside[who].clone())
                }
                true => None,
                false => (who.0 == u.file).then(|| who.1.clone()),
            },
            &u.gives,
        )
    }
    all
}
fn give(all: &mut BTreeMap<Who, String>, known: impl Fn(&Who) -> Option<String>, gives: &[(&str, &str)]) {
    for (who, called) in all.iter_mut() {
        if let Some((_, to)) = known(who).and_then(|name| gives.iter().find(|g| g.0 == name)) {
            *called = to.to_string()
        }
    }
}

/// Everybody who counts: everything in the game's own files, every object, and every part that one of these names, wherever that
/// is in there.
pub fn reached(f: &Files) -> BTreeSet<Who> {
    let (main, all) = (&f.0[0].0, in_order(f));
    let counts = |t: &&(String, String, bool)| t.2 || library(&t.0) == library(main);
    let mut next: Vec<Who> = all.iter().filter(counts).map(|t| (t.0.clone(), t.1.clone())).collect();
    let mut reached: BTreeSet<Who> = next.iter().cloned().collect();
    while let Some((file, name)) = next.pop() {
        for word in code_of(f, &(file.clone(), name)).split(|c: char| !c.is_ascii_alphanumeric() && c != '_') {
            if let [who] = &can_mean(f, &file, word)[..]
                && reached.insert(who.clone())
            {
                next.push(who.clone())
            }
        }
    }
    reached
}
/// The text of an object or a part, without its first line.
pub fn code_of(f: &Files, (file, name): &Who) -> String {
    let mut lines = text(f, file).lines().skip_while(|l| begins(l).is_none_or(|b| b.0 != *name));
    let first = lines.next().unwrap_or_else(|| panic!("there is no {name} in {file}"));
    if first.ends_with('}') {
        return first.split_once('{').unwrap().1.to_string();
    }
    lines.take_while(|l| !l.starts_with('}')).map(|l| format!("{l}\n")).collect()
}
