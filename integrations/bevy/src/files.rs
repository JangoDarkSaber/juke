//! The files of a game on the disk: the main file, and those that it and the others name with `use`.
use crate::ffi::{File, uses_in};
use bevy::prelude::*;
use std::{
    env::{current_dir, var_os},
    fs,
    path::{Component, Path, PathBuf, absolute},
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
/// This is what `juke check` does, because both have to find the same files. It is in compiler/files.rs, and a test compares them.
fn place(main: &Path) -> (PathBuf, String) {
    let folder = main.parent().unwrap_or(Path::new(""));
    let name = main.file_name().unwrap_or_default().to_string_lossy();
    let in_library = way_to(folder).and_then(|way| {
        let library = way.file_name()?.to_str()?;
        // two names go away. If `..` stood behind them instead, it would go by where a link leads to
        let is_written = folder.ends_with(Path::new("libraries").join(library));
        let root = if is_written { folder } else { &way }.parent()?.parent()?;
        way.parent()?.ends_with("libraries").then(|| (root.into(), format!("libraries/{library}/{name}")))
    });
    in_library.unwrap_or_else(|| (folder.into(), name.into()))
}
/// The whole way to a folder, as somebody has written it. A library can be a link, and then it counts where the link is, not where
/// it leads to. Only `..` goes by that, so what stands before one has to be looked up.
fn way_to(folder: &Path) -> Option<PathBuf> {
    let way = absolute(here().join(folder)).ok()?;
    let all: Vec<Component> = way.components().collect();
    let Some(up) = all.iter().rposition(|c| *c == Component::ParentDir) else { return Some(way) };
    let (before, after) = all.split_at(up + 1);
    Some(before.iter().collect::<PathBuf>().canonicalize().ok()?.join(after.iter().collect::<PathBuf>()))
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
