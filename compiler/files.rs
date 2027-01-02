//! A game can be written in several files. Here they become one list of objects and parts again, so nothing that comes after
//! this has to know about files. Lines go on counting from one file to the next, and `Lines` knows where each of them begins.
//! libraries.rs knows which file `use` means and the order of everything, and names.rs finds out whom the names in each file mean.
use crate::libraries::{self, FOLDER, Layout, Step, from};
use crate::names::{Names, Read, Scopes, settle};
use crate::room::with_room;
use crate::syntax::{At, Error, Res, Text, Thing, Top, fail, file, used};
use std::collections::BTreeMap;
use std::env::{current_dir, var_os};
use std::path::{Path, PathBuf, absolute};

/// The files of a game, each with its name and its text: `enemies.jk`, `enemies/wolf.jk` if it is in a folder, or
/// `libraries/weather/main.jk` if it is in a library. The first one is the main file. The order of the others means nothing. Files
/// that nobody names with `use` do not belong to the game.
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
    /// Reads the main file from the disk, and all that are named from there on. They are looked for in its folder, or from `place`
    /// if it is in a library. One that is not there is left out, and the compiler says where it is named.
    pub fn read(main: &Path) -> Result<Files, String> {
        let text = |at: &Path| std::fs::read_to_string(at).map_err(|e| format!("cannot read {}: {e}", at.display()));
        let (folder, name) = place(main);
        let mut all = Files(vec![(name, text(main)?)]);
        let mut i = 0;
        while let Some((file, from)) = all.0.get(i) {
            for name in uses_in(file, from) {
                if all.0.iter().all(|f| f.0 != name) && is_there(&folder, &name) {
                    let text = text(&folder.join(&name))?;
                    all.0.push((name, text))
                }
            }
            i += 1
        }
        Ok(all)
    }
}
/// The folder that all files of a game are looked for in, and what its main file is called from there. That is the folder that it
/// is in. But somebody can also look at a library by itself, and it has to find the same others as in a game. So if that is the
/// folder of one, as for `libraries/weather/main.jk`, it is the one around `libraries`.
///
/// The plugin for Bevy only knows the C interface, so it has the same once more. Its tests compare what both find.
pub fn place(main: &Path) -> (PathBuf, String) {
    let folder = main.parent().unwrap_or(Path::new(""));
    let name = main.file_name().unwrap_or_default().to_string_lossy();
    let way = absolute(here().join(folder)).unwrap_or_default();
    match named(folder).or_else(|| named(&way)).or_else(|| named(&last_named(&way)?)) {
        Some((root, library)) => (root, format!("{FOLDER}{library}/{name}")),
        None => (folder.into(), name.into()),
    }
}
/// If this is the name of a library: the folder around `libraries`, and what the library is called in there.
fn named(folder: &Path) -> Option<(PathBuf, String)> {
    let (libraries, name) = (folder.parent()?, folder.file_name()?.to_str()?);
    libraries.ends_with("libraries").then_some((libraries.parent()?.into(), name.into()))
}
/// What the library is called that this way ends in. It can be a link to a folder somewhere else, and then it counts where the link
/// is. Around the other folder, there can be other libraries. So it is the last one that somebody has named on the way, if it ends
/// there. In between, it can go somewhere else and come back, as in `libraries/weather/clouds/../main.jk`. If nobody has named it,
/// it counts where it is.
fn last_named(way: &Path) -> Option<PathBuf> {
    // every folder on the way: what it is called, where it is, and how many of the last names in there somebody has written
    let mut been: Vec<(PathBuf, PathBuf, usize)> = vec![];
    for at in way.ancestors().collect::<Vec<_>>().into_iter().rev() {
        let is = at.canonicalize().ok()?;
        let (name, written) = match (been.last(), at.file_name()) {
            (None, _) => (at.into(), 0),
            (Some((name, _, written)), Some(next)) => (name.join(next), written + 1),
            // `..` leads back to one of them. But behind a link, it leads to a folder that only the system has a name for
            _ => match been.iter().rfind(|b| b.1 == is) {
                Some((name, _, written)) => (name.clone(), *written),
                None => (is.clone(), 0),
            },
        };
        been.push((name, is, written))
    }
    let end = been.last()?.1.clone();
    let ends = been.into_iter().filter(|(name, is, _)| *is == end && named(name).is_some());
    ends.max_by_key(|(_, _, written)| *written > 1).map(|(name, ..)| name)
}
/// The folder that we are in, by the way that somebody has taken there. If that goes through a link, the system only says where it
/// leads to, but the shell still knows the way. It can also speak of another folder, if somebody else has started us.
fn here() -> PathBuf {
    let here = current_dir().unwrap_or_default();
    let shell = PathBuf::from(var_os("PWD").unwrap_or_default());
    let is_here = shell.is_absolute() && shell.canonicalize().is_ok_and(|s| here.canonicalize().is_ok_and(|h| s == h));
    if is_here { shell } else { here }
}
/// The files that this one names with `use`, such as `enemies.jk`. This is for whoever has to find them before the game can be
/// compiled, so it also works if there is a mistake somewhere else in the file.
pub fn uses(text: &str) -> Vec<String> {
    uses_in("", text)
}
/// The same for a file that can be in a library. Paths begin in the folder of that library there, so this also has to know what
/// the file is called.
pub fn uses_in(file: &str, text: &str) -> Vec<String> {
    let named = text.lines().filter(|l| l.trim_start().starts_with("use")).filter_map(used);
    named.map(|path| format!("{}.jk", from(file, &path))).collect()
}
/// The same as a name, which is what a file has to be called before others can use it.
pub(crate) fn as_name(file: &str) -> String {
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
    /// The same file, by its place in this list.
    pub(crate) fn which(&self, line: u32) -> usize {
        self.0.partition_point(|f| f.1 < line).saturating_sub(1)
    }
    pub fn place(&self, e: Error) -> Error {
        let (file, line) = self.find(e.at.line);
        Error { file: file.into(), at: At { line, ..e.at }, ..e }
    }
}

/// Whom a file uses, and where it says so.
pub(crate) type Uses = Vec<(usize, At)>;
/// Everything in the game, in the order in which it counts, and where each file begins.
pub fn together(files: &Files) -> Res<(Vec<Thing>, Lines)> {
    with_room(|| in_order(files, true)).map(|g| (g.tree, g.lines))
}
/// A game as it has been read.
pub(crate) struct Game {
    pub tree: Vec<Thing>,
    pub lines: Lines,
    pub names: Names,
    pub scopes: Scopes,
}
pub(crate) fn in_order(files: &Files, is_game: bool) -> Res<Game> {
    let mut lines = Lines::default();
    match gather(files, is_game, &mut lines) {
        Ok((tree, (names, scopes))) => Ok(Game { tree, lines, names, scopes }),
        Err(e) => Err(lines.place(e)),
    }
}
fn gather(files: &Files, is_game: bool, lines: &mut Lines) -> Res<(Vec<Thing>, (Names, Scopes))> {
    let path = |i: usize| files.0[i].0.strip_suffix(".jk").unwrap_or(&files.0[i].0);
    // if a host hands over two of the same name, the first one counts
    let by_path: BTreeMap<&str, usize> = (0..files.0.len()).rev().map(|i| (path(i), i)).collect();
    // Everybody is read in the order in which they are found: the main file, those that it names, those that they name, and so on.
    // From here on, a file is its place among these. `things` has what is in each
    let (mut found, mut place) = (vec![0], BTreeMap::from([(0, 0)]));
    let (mut read, mut things): (Vec<Read>, Vec<Vec<Option<Thing>>>) = (vec![], vec![]);
    let mut before = 0;
    while let Some(&i) = found.get(read.len()).filter(|i| **i < files.0.len()) {
        let (name, text) = &files.0[i];
        lines.0.push((name.clone(), before));
        let Text { all, named, mut aliases } = file(text, before)?;
        aliases.iter_mut().for_each(|a| a.of = from(name, &a.of).into());
        let first = At { line: before + 1, col: 1 };
        if i > 0 && all.is_empty() {
            // half-saved files look like this
            return fail("there is nothing in this file", first);
        }
        let (mut uses, mut steps, mut own): (Uses, _, _) = (vec![], vec![], vec![]);
        for top in all {
            let (to, at) = match top {
                Top::Use(to, at) => (to, at),
                Top::Thing(t) => {
                    steps.push(Step::Thing);
                    own.push(Some(t));
                    continue;
                }
            };
            let Some(j) = by_path.get(&*from(name, &to)).copied() else {
                return fail(is_missing(name, &to), at);
            };
            if j == i {
                return fail("a file knows what is in it, so it does not use itself", at);
            }
            // only a library has its folder in front here
            let library = libraries::of(&to);
            if let Some(l) = library.filter(|_| library == libraries::of(name)) {
                let how = "so it names the others in there one by one, as in use main";
                return fail(format!("this file is in the library {l} itself, {how}"), at);
            }
            let it = library.map_or(to.to_string(), |l| format!("the library {l}"));
            let to = *place.entry(j).or_insert_with(|| {
                found.push(j);
                found.len() - 1
            });
            if uses.iter().any(|u| u.0 == to) {
                return fail(format!("this file uses {it} already"), at);
            }
            uses.push((to, at));
            steps.push(Step::Uses(to))
        }
        before += text.lines().count().max(1) as u32;
        read.push(Read { file: name, path: path(i), first, named, aliases, uses, steps });
        things.push(own)
    }
    libraries::no_circles(&read)?;
    let order = if read.is_empty() { vec![] } else { Layout { read: &read, more: None }.order() };
    let take = |(f, n): (usize, usize)| things[f][n].take().expect("everything has one place");
    let mut tree: Vec<Thing> = order.into_iter().map(take).collect();
    let home: Vec<usize> = tree.iter().map(|t| lines.which(t.at.line)).collect();
    let names = settle(&read, &home, &mut tree, is_game)?;
    Ok((tree, names))
}
/// A file names another one, and the host has not handed that over.
fn is_missing(file: &str, to: &str) -> String {
    let there = from(file, to);
    match (libraries::of(to), libraries::of(file)) {
        (Some(library), _) => format!("there is no library called {library}. Its main file would be {there}.jk"),
        (_, Some(_)) => {
            format!("there is no file called {there}.jk. A library only finds its own files and other libraries")
        }
        _ => format!("there is no file called {to}.jk"),
    }
}
