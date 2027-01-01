//! The files of a game on the disk: the main file, and those that it and the others name with `use`.
use crate::ffi::{File, uses_in};
use bevy::prelude::*;
use std::{
    env::{current_dir, var_os},
    fs,
    path::{Path, PathBuf, absolute},
    time::SystemTime,
};

/// The game's files, watched while the game runs.
#[derive(Resource)]
pub struct GameFile {
    /// The main file. The others are found from its folder.
    pub path: PathBuf,
    folder: PathBuf,
    /// Every file that was read the last time, and those that were named and not there. That includes the files of libraries, also
    /// if only another library uses them.
    names: Vec<String>,
    seen: Vec<Stamp>,
    taken: Vec<Stamp>,
}
/// When it was written, and how long it is. Nothing if it is not there.
type Stamp = Option<(SystemTime, u64)>;
impl GameFile {
    /// Opens the files and returns what is in them, if the main file can be read.
    pub fn open(path: &Path) -> (Self, Option<Vec<File>>) {
        let (folder, main) = place(path);
        let mut file = GameFile { path: path.into(), folder, names: vec![main], seen: vec![], taken: vec![] };
        let all = file.read();
        (file, all)
    }
    /// Report the files again on the next look, because what they held at the start could not be used.
    pub fn retry(mut self) -> Self {
        self.taken.clear();
        self
    }
    /// All files, and when the last of them was written, once per save. Editors often write in two steps, so everything must
    /// look the same twice running.
    pub fn new_files(&mut self) -> Option<(Vec<File>, SystemTime)> {
        let now: Vec<Stamp> = self.names.iter().map(|n| stamp(&self.folder.join(n))).collect();
        let settled = now.first()?.is_some() && now == self.seen && now != self.taken;
        self.seen = now;
        if !settled {
            return None;
        }
        let all = self.read()?;
        if all[0].1.is_empty() {
            self.taken.clear();
            return None;
        }
        Some((all, self.taken.iter().flatten().map(|s| s.0).max()?))
    }
    fn read(&mut self) -> Option<Vec<File>> {
        self.names.truncate(1);
        let (mut all, mut stamps) = (vec![], vec![]);
        while let Some(name) = self.names.get(stamps.len()).cloned() {
            let at = self.folder.join(&name);
            // before it is read, so that nothing is missed that somebody writes meanwhile
            stamps.push(stamp(&at));
            if let Some(text) =
                fs::read_to_string(&at).ok().filter(|_| stamps.len() == 1 || is_there(&self.folder, &name))
            {
                let file = (name, text);
                self.names.extend(uses_in(&file).into_iter().filter(|n| !self.names.contains(n)).collect::<Vec<_>>());
                all.push(file)
            }
        }
        (self.seen, self.taken) = (stamps.clone(), stamps);
        self.taken[0].is_some().then_some(all).filter(|a| a.first().is_some_and(|f| f.0 == self.names[0]))
    }
}
/// The folder that all files are looked for in, and what the main file is called from there. That is its own folder. If it is the
/// one of a library, as for a demo in `libraries/weather/demo.jk`, it is the folder around `libraries`.
///
/// This is what `juke check` does, because both have to find the same files. It is in compiler/files.rs, and the tests try the same
/// paths with both.
fn place(main: &Path) -> (PathBuf, String) {
    let folder = main.parent().unwrap_or(Path::new(""));
    let name = main.file_name().unwrap_or_default().to_string_lossy();
    let way = absolute(here().join(folder)).unwrap_or_default();
    match named(folder).or_else(|| named(&way)).or_else(|| named(&last_named(&way)?)) {
        Some((root, library)) => (root, format!("libraries/{library}/{name}")),
        None => (folder.into(), name.into()),
    }
}
/// If this is the name of a library: the folder around `libraries`, and what the library is called in there.
fn named(folder: &Path) -> Option<(PathBuf, String)> {
    let (libraries, name) = (folder.parent()?, folder.file_name()?.to_str()?);
    libraries.ends_with("libraries").then_some((libraries.parent()?.into(), name.into()))
}
/// What the library is called that this way ends in. It can be a link, and then it counts where the link is, not where it leads to.
/// So it is the last one that somebody has named on the way, if it ends there, whatever is in between. If nobody has named it, it
/// counts where it is.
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
/// The folder that we are in, by the way that somebody has taken there. If that goes through a link, only the shell still knows it.
fn here() -> PathBuf {
    let here = current_dir().unwrap_or_default();
    let shell = PathBuf::from(var_os("PWD").unwrap_or_default());
    let is_here = shell.is_absolute() && shell.canonicalize().is_ok_and(|s| here.canonicalize().is_ok_and(|h| s == h));
    if is_here { shell } else { here }
}
/// Whether there is a file that is called exactly like this. Some disks do not care about small and capital letters, and the game
/// would only work there.
fn is_there(folder: &Path, name: &str) -> bool {
    let mut at = Path::new(".").join(folder);
    name.split('/').all(|n| {
        let found = fs::read_dir(&at).is_ok_and(|all| all.flatten().any(|e| e.file_name() == *n));
        at.push(n);
        found
    })
}
fn stamp(p: &Path) -> Stamp {
    let m = fs::metadata(p).ok()?;
    Some((m.modified().ok()?, m.len()))
}
pub(crate) fn ms_since(t: SystemTime) -> f64 {
    t.elapsed().map(|d| d.as_secs_f64() * 1000.0).unwrap_or(0.0)
}
