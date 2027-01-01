//! The files of a game on the disk: the main file, and those that it and the others name with `use`.
use crate::ffi::{File, uses_in};
use bevy::prelude::*;
#[cfg(unix)]
use std::os::unix::fs::MetadataExt;
use std::{
    env::{current_dir, var_os},
    fs,
    io::{self, ErrorKind},
    path::{Path, PathBuf, absolute},
    time::SystemTime,
};

/// The game's files, watched while the game runs.
#[derive(Resource)]
pub struct GameFile {
    /// The main file. The others are found from its folder.
    pub path: PathBuf,
    folder: PathBuf,
    /// The last look at them, and what the game has.
    seen: Look,
    taken: Look,
    /// When everything was last as it was taken.
    same: SystemTime,
    #[doc(hidden)]
    pub while_reading: Option<WhileReading>,
}
/// For tests, so that they can change something at exactly this moment. It is told the name of every file right after opening it, and
/// nothing when all have been read.
#[doc(hidden)]
pub type WhileReading = Box<dyn FnMut(&str) + Send + Sync>;
/// The files of the game, and how each of them looked. Among them are those that were named and not there, and those of libraries,
/// also if only another library uses them.
#[derive(Clone, PartialEq, Default)]
struct Look {
    names: Vec<String>,
    stamps: Vec<Stamp>,
}
/// When a file was written, how long it is, and which one it is. Nothing if it is not there.
type Stamp = Option<(SystemTime, u64, Which)>;
/// Copies often keep their date. So a link can come to lead to another version whose files are exactly as old and as long. Nobody
/// has to read them to know that they are others: the system has a number for every file, and knows when it was made. That matters
/// as well, because the number of a file that is gone can go to the next one.
///
/// It does not show if somebody writes over a file and gives it its old date again. Only reading all of them every time would tell.
#[cfg(unix)]
type Which = (Option<SystemTime>, u64, u64);
/// The number is not to be had here. Where the path ends, with every link followed, says the same.
#[cfg(not(unix))]
type Which = (Option<SystemTime>, Option<PathBuf>);
impl GameFile {
    /// Opens the files and returns what is in them, if the main file can be read.
    pub fn open(path: &Path) -> (Self, Option<Vec<File>>) {
        GameFile::open_while(path, None)
    }
    #[doc(hidden)]
    pub fn open_while(path: &Path, while_reading: Option<WhileReading>) -> (Self, Option<Vec<File>>) {
        let ((folder, main), same) = (place(path), SystemTime::now());
        let (path, seen) = (path.into(), Look { names: vec![main], stamps: vec![] });
        let mut file = GameFile { path, folder, seen, taken: Look::default(), same, while_reading };
        // nothing runs yet. So if somebody is just changing something, all of it can be read again at once
        let all = (0..100).find_map(|_| file.read());
        if all.is_some() {
            file.taken = file.seen.clone()
        }
        (file, all.filter(|a| !a.is_empty()))
    }
    /// Report the files again on the next look, because what they held at the start could not be used.
    pub fn retry(mut self) -> Self {
        self.taken = Look::default();
        self
    }
    /// All files, and since when they are new, once per save. Editors often write in two steps, so everything must look the same
    /// twice running, and still when all of it has been read.
    pub fn new_files(&mut self) -> Option<(Vec<File>, SystemTime)> {
        let is_settled = self.look();
        if self.seen == self.taken {
            self.same = SystemTime::now();
            return None;
        }
        if !is_settled || self.seen.stamps.first()?.is_none() {
            return None;
        }
        let before = self.seen.clone();
        let all = self.read()?;
        if self.seen != before {
            // other files belong to the game now, and those have to look the same twice as well
            return None;
        }
        self.taken = before;
        if all.first()?.1.is_empty() {
            self.taken = Look::default();
            return None;
        }
        // if it is only a link that leads somewhere else now, all of them can be old
        Some((all, self.taken.stamps.iter().flatten().map(|s| s.0).max()?.max(self.same)))
    }
    /// Looks at all of them, and says whether they are as they were the last time.
    fn look(&mut self) -> bool {
        let at = self.seen.names.iter().map(|n| self.folder.join(n));
        let now: Vec<Stamp> = at.map(|at| stamp(&at, fs::metadata(&at))).collect();
        let before = std::mem::replace(&mut self.seen.stamps, now);
        before == self.seen.stamps
    }
    /// Reads all files. It gives them back if every one of them is still the same after the last has been read. Otherwise, one can be
    /// from before a change and the next from after it, and nobody has ever written those two for each other.
    fn read(&mut self) -> Option<Vec<File>> {
        self.seen.names.truncate(1);
        self.seen.stamps.clear();
        let mut all = vec![];
        while let Some(name) = self.seen.names.get(self.seen.stamps.len()).cloned() {
            let at = self.folder.join(&name);
            let open = fs::File::open(&at);
            self.tell(&name);
            // this is about the file that has been opened, wherever its path leads to by now. And if there was none, that stays so,
            // also if it comes back before the last look
            self.seen.stamps.push(match &open {
                Ok(f) => stamp(&at, f.metadata()),
                Err(e) if e.kind() == ErrorKind::NotFound => None,
                Err(_) => stamp(&at, fs::metadata(&at)),
            });
            let text = open.and_then(io::read_to_string).ok();
            if let Some(text) = text.filter(|_| name == self.seen.names[0] || !is_called_otherwise(&self.folder, &name))
            {
                let file = (name, text);
                let names = &mut self.seen.names;
                names.extend(uses_in(&file).into_iter().filter(|n| !names.contains(n)).collect::<Vec<_>>());
                all.push(file)
            }
        }
        self.tell("");
        self.look().then_some(all)
    }
    fn tell(&mut self, name: &str) {
        if let Some(tell) = &mut self.while_reading {
            tell(name)
        }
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
/// Whether a file is only found because the disk does not care about small and capital letters. The game would only work there. If
/// there is none of this name at all, it has gone away just now, and then the last look notices that.
fn is_called_otherwise(folder: &Path, name: &str) -> bool {
    let mut at = Path::new(".").join(folder);
    name.split('/').any(|n| {
        let all: Vec<_> = fs::read_dir(&at).into_iter().flatten().flatten().map(|e| e.file_name()).collect();
        at.push(n);
        all.iter().all(|e| e != n) && all.iter().any(|e| e.eq_ignore_ascii_case(n))
    })
}
fn stamp(at: &Path, known: io::Result<fs::Metadata>) -> Stamp {
    let m = known.ok()?;
    Some((m.modified().ok()?, m.len(), which(at, &m)))
}
#[cfg(unix)]
fn which(_: &Path, m: &fs::Metadata) -> Which {
    (m.created().ok(), m.dev(), m.ino())
}
#[cfg(not(unix))]
fn which(at: &Path, m: &fs::Metadata) -> Which {
    (m.created().ok(), at.canonicalize().ok())
}
pub(crate) fn ms_since(t: SystemTime) -> f64 {
    t.elapsed().map(|d| d.as_secs_f64() * 1000.0).unwrap_or(0.0)
}
