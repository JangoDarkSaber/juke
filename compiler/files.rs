//! A game can be written in several files. Here they become one list of objects and parts again, so nothing that comes after
//! this has to know about files. Lines go on counting from one file to the next, and `Lines` knows where each of them begins.
use crate::room::with_room;
use crate::syntax::{At, Error, Name, Res, Text, Thing, Top, fail, file};
use std::collections::BTreeMap;
use std::path::Path;

/// The files of a game, each with its name and its text: `enemies.jk`, or `enemies/wolf.jk` if it is in a folder. The first one
/// is the main file. Files that nobody names with `use` do not belong to the game.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Files(pub Vec<(String, String)>);
/// A game in one file, which needs no name.
impl From<&str> for Files {
    fn from(text: &str) -> Files {
        Files(vec![(String::new(), text.into())])
    }
}
impl From<&String> for Files {
    fn from(text: &String) -> Files {
        text.as_str().into()
    }
}
impl From<&Files> for Files {
    fn from(files: &Files) -> Files {
        files.clone()
    }
}
impl Files {
    /// Reads the main file from the disk, and all that are named from there on. They are looked for in its folder. One that is
    /// not there is left out, and the compiler says where it is named.
    pub fn read(main: &Path) -> Result<Files, String> {
        let folder = main.parent().unwrap_or(Path::new(""));
        let text = |name: &str| {
            std::fs::read_to_string(folder.join(name))
                .map_err(|e| format!("cannot read {}: {e}", folder.join(name).display()))
        };
        let name = main.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let mut all = Files(vec![(name.clone(), text(&name)?)]);
        let mut i = 0;
        while let Some((_, from)) = all.0.get(i) {
            for name in uses(from) {
                if all.0.iter().all(|f| f.0 != name) && is_there(folder, &name) {
                    let text = text(&name)?;
                    all.0.push((name, text))
                }
            }
            i += 1
        }
        Ok(all)
    }
}
/// The files that this one names with `use`, such as `enemies.jk`. This is for whoever has to find them before the game can be
/// compiled, so it also works if there is a mistake somewhere else in the file.
pub fn uses(text: &str) -> Vec<String> {
    let path = |line: &str| {
        let rest = line.split("//").next()?.trim_start().strip_prefix("use")?;
        let path: Vec<&str> = rest.split('/').map(str::trim).collect();
        let is_path = path.iter().all(|n| !n.is_empty() && as_name(n) == **n);
        (rest.starts_with(char::is_whitespace) && is_path).then(|| format!("{}.jk", path.join("/")))
    };
    text.lines().filter_map(path).collect()
}
/// The same as a name, which is what a file has to be called before others can use it.
fn as_name(file: &str) -> String {
    let first = if file.starts_with(|c: char| c.is_ascii_digit()) { "_" } else { "" };
    first.chars().chain(file.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })).collect()
}
/// Whether there is a file that is called exactly like this. Some disks do not care about small and capital letters. The game
/// would work there, and nowhere else.
fn is_there(folder: &Path, name: &str) -> bool {
    let mut at = folder.to_path_buf();
    name.split('/').all(|n| {
        let here = if at.as_os_str().is_empty() { Path::new(".") } else { &at };
        let found = std::fs::read_dir(here).is_ok_and(|all| all.flatten().any(|e| e.file_name() == *n));
        at.push(n);
        found
    })
}

/// Where each file begins: its name, and how many lines there are in the files before it.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Lines(pub Vec<(String, u32)>);
impl Lines {
    /// The file that this line is in, and which of its lines it is.
    pub fn find(&self, line: u32) -> (&str, u32) {
        let (name, before) = self.0.iter().rfind(|f| f.1 < line).map_or(("", 0), |f| (f.0.as_str(), f.1));
        (name, line - before)
    }
    pub fn place(&self, e: Error) -> Error {
        let (file, line) = self.find(e.at.line);
        Error { file: file.into(), at: At { line, ..e.at }, ..e }
    }
}

/// Everything in the game, in the order in which it counts, and where each file begins.
pub fn together(files: &Files) -> Res<(Vec<Thing>, Lines)> {
    with_room(|| in_order(files))
}
pub(crate) fn in_order(files: &Files) -> Res<(Vec<Thing>, Lines)> {
    let mut lines = Lines::default();
    match gather(files, &mut lines) {
        Ok(tree) => Ok((tree, lines)),
        Err(e) => Err(lines.place(e)),
    }
}
fn gather(files: &Files, lines: &mut Lines) -> Res<Vec<Thing>> {
    let path = |i: usize| files.0[i].0.strip_suffix(".jk").unwrap_or(&files.0[i].0);
    // Breadth-first, as docs/specification.md says it: the main file, those that it names, those that they name, and so on.
    // Each has its place where it is named first. `read` has whom each of them uses
    let (mut found, mut read): (Vec<usize>, Vec<(Text, Vec<usize>)>) = (vec![0], vec![]);
    let mut before = 0;
    while let Some(&i) = found.get(read.len()).filter(|i| **i < files.0.len()) {
        let (name, text) = &files.0[i];
        lines.0.push((name.clone(), before));
        let all = file(text, before)?;
        let mut uses = vec![];
        for top in &all.all {
            let Top::Use(to, at) = top else { continue };
            let Some(j) = (0..files.0.len()).find(|j| path(*j) == &**to) else {
                return fail(format!("there is no file called {to}.jk"), *at);
            };
            if j == i {
                return fail("a file knows what is in it, so it does not use itself", *at);
            }
            if uses.contains(&j) {
                return fail(format!("this file uses {to} already"), *at);
            }
            uses.push(j);
            if !found.contains(&j) {
                found.push(j)
            }
        }
        if i > 0 && all.all.is_empty() {
            // half-saved files look like this
            return fail("there is nothing in this file", At { line: before + 1, col: 1 });
        }
        before += text.lines().count().max(1) as u32;
        read.push((all, uses))
    }
    // which file everybody is in
    let mut home: BTreeMap<Name, usize> = BTreeMap::new();
    for (i, (all, _)) in found.iter().zip(&read) {
        for top in &all.all {
            if let Top::Thing(t) = top
                && let Some(other) = home.insert(t.name.clone(), *i).filter(|o| o != i)
            {
                let (name, other) = (&t.name, path(other));
                return fail(
                    format!("there is a {name} in {other}.jk already, and every name in a game is there once"),
                    t.at,
                );
            }
        }
    }
    for (i, (all, uses)) in found.iter().zip(&read) {
        for (name, at) in &all.named {
            if let Some(h) = home.get(name).filter(|h| *h != i && !uses.contains(h)) {
                let (other, fine) = (path(*h), as_name(path(*h)));
                // the main file can have any name, because nobody has to name it. The others are here because of a `use`
                let how = if *h > 0 || fine == other {
                    format!("Write \"use {other}\" at the top of this file to use it here")
                } else {
                    format!("Call that file {fine}.jk, and write \"use {fine}\" at the top of this one")
                };
                return fail(format!("{name} is in {other}.jk. {how}"), *at);
            }
        }
    }
    // The main file decides the order: what it names counts as if it stood there. Whom only other files name comes last, in
    // the order from above
    let mut rest: Vec<Option<Vec<Top>>> = read.into_iter().map(|(all, _)| Some(all.all)).collect();
    let mut tree = vec![];
    let main = rest.first_mut().and_then(Option::take).unwrap_or_default();
    let named = |to: &Name| found.iter().position(|i| path(*i) == &**to).expect("a file that was read");
    let things = |all: Vec<Top>| all.into_iter().filter_map(|t| if let Top::Thing(t) = t { Some(t) } else { None });
    for top in main {
        match top {
            Top::Thing(t) => tree.push(t),
            Top::Use(to, _) => tree.extend(rest[named(&to)].take().into_iter().flat_map(things)),
        }
    }
    tree.extend(rest.into_iter().flatten().flat_map(things));
    Ok(tree)
}
