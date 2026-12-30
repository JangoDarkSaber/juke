//! The files of a game on the disk: the main file, and those that it and the others name with `use`.
use crate::ffi::{File, uses};
use bevy::prelude::*;
use std::{
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

/// The game's files, watched while the game runs.
#[derive(Resource)]
pub struct GameFile {
    /// The main file. The others are found from its folder.
    pub path: PathBuf,
    /// Every file that was read the last time, and those that were named and not there.
    names: Vec<String>,
    seen: Vec<Stamp>,
    taken: Vec<Stamp>,
}
/// When it was written, and how long it is. Nothing if it is not there.
type Stamp = Option<(SystemTime, u64)>;
impl GameFile {
    /// Opens the files and returns what is in them, if the main file can be read.
    pub fn open(path: &Path) -> (Self, Option<Vec<File>>) {
        let mut file = GameFile { path: path.into(), names: vec![], seen: vec![], taken: vec![] };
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
        let now: Vec<Stamp> = self.names.iter().map(|n| stamp(&self.path.with_file_name(n))).collect();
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
        self.names = vec![self.path.file_name()?.to_string_lossy().into_owned()];
        let (mut all, mut stamps) = (vec![], vec![]);
        while let Some(name) = self.names.get(stamps.len()).cloned() {
            let at = self.path.with_file_name(&name);
            // before it is read, so that nothing is missed that somebody writes meanwhile
            stamps.push(stamp(&at));
            if let Some(text) =
                fs::read_to_string(&at).ok().filter(|_| stamps.len() == 1 || is_there(&self.path, &name))
            {
                self.names.extend(uses(&text).into_iter().filter(|n| !self.names.contains(n)).collect::<Vec<_>>());
                all.push((name, text))
            }
        }
        (self.seen, self.taken) = (stamps.clone(), stamps);
        self.taken[0].is_some().then_some(all).filter(|a| a.first().is_some_and(|f| f.0 == self.names[0]))
    }
}
/// Whether there is a file that is called exactly like this. Some disks do not care about small and capital letters, and the game
/// would only work there.
fn is_there(main: &Path, name: &str) -> bool {
    let mut at = main.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new(".")).to_path_buf();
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
