//! The files of a game on the disk: the main file, and those that it and the others name with `use`.
use crate::ffi::{File, uses_in};
use crate::stamp::{self, Stamp};
use bevy::prelude::*;
use std::{
    env::{current_dir, var_os},
    fs,
    io::{self, ErrorKind},
    path::{Path, PathBuf, absolute},
    time::{Duration, Instant, SystemTime},
};

/// For how long none of its files may have changed before a running game takes them in. This makes it unlikely that it gets half of a
/// file, and does not rule it out. [Saving while the game runs](crate#saving-while-the-game-runs) says more.
pub const QUIET: Duration = Duration::from_millis(50);
/// The game's files, watched while the game runs.
#[derive(Resource)]
pub struct GameFile {
    /// The main file. The others are found from its folder.
    pub path: PathBuf,
    folder: PathBuf,
    /// The files as they were at the last look, and when they were handed over. The main file is the first one.
    seen: Vec<Watched>,
    taken: Vec<Watched>,
    /// When everything was last as it was taken.
    same: SystemTime,
    #[doc(hidden)]
    pub while_reading: Option<WhileReading>,
    /// For tests, which say what time it is.
    #[doc(hidden)]
    pub clock: Option<Instant>,
}
/// For tests, so that they can change something at exactly this moment. It is told the name of every file right after opening it, and
/// nothing when all have been read.
#[doc(hidden)]
pub type WhileReading = Box<dyn FnMut(&str) + Send + Sync>;
/// A file of the game, or of a library, also if only another library uses it. It can also have been named and not be there.
#[derive(Clone)]
struct Watched {
    name: String,
    stamp: Stamp,
    /// When a look last found something else here than the one before.
    changed: Instant,
    /// Whether it has been read since then, and which files it named when somebody last read it.
    is_read: bool,
    uses: Vec<String>,
}
impl GameFile {
    /// Opens the files and returns what is in them, if the main file can be read.
    pub fn open(path: &Path) -> (Self, Option<Vec<File>>) {
        GameFile::open_while(path, None)
    }
    #[doc(hidden)]
    pub fn open_while(path: &Path, while_reading: Option<WhileReading>) -> (Self, Option<Vec<File>>) {
        let ((folder, name), same) = (place(path), SystemTime::now());
        let main = Watched { name, stamp: None, changed: Instant::now(), is_read: false, uses: vec![] };
        let (path, seen) = (path.into(), vec![main]);
        let mut file = GameFile { path, folder, seen, taken: vec![], same, while_reading, clock: None };
        // nothing runs yet. So it waits for nobody, and if somebody is just changing something, all of it can be read again at once
        let all = (0..100).find_map(|_| file.read(Duration::ZERO));
        if all.is_some() {
            file.taken = file.seen.clone()
        }
        (file, all.filter(|a| !a.is_empty()))
    }
    /// Report the files again as if they were new, because what they held at the start could not be used.
    pub fn retry(mut self) -> Self {
        self.taken.clear();
        self
    }
    /// All files, and since when they are new, once per save: when nothing has changed in any of them for [`QUIET`], and everything is
    /// still the same after all of it has been read. If the main file is there and cannot be read, there are none.
    pub fn new_files(&mut self) -> Option<(Vec<File>, SystemTime)> {
        self.look();
        if self.is_taken() {
            self.same = SystemTime::now();
            return None;
        }
        let now = self.now();
        let waits = |f: &Watched| now - f.changed < QUIET;
        // an empty main file is one that somebody has only begun to write, however long that takes
        let main = &self.seen[0];
        if main.stamp.as_ref()?.1 == 0 || waits(main) {
            return None;
        }
        // The game may no longer have one that still changes. Only those can tell that have changed themselves and are left alone by now
        if self.seen.iter().any(waits) && !self.seen.iter().any(|f| !f.is_read && !waits(f)) {
            return None;
        }
        let all = self.read(QUIET)?;
        if self.seen.iter().any(waits) {
            // it still has it. Or there are files that are new to the game, and nobody knows yet whether those are left alone
            return None;
        }
        self.taken = self.seen.clone();
        // if it is only a link that leads somewhere else now, all of them can be old
        Some((all, self.taken.iter().filter_map(|f| Some(f.stamp.as_ref()?.0)).max()?.max(self.same)))
    }
    /// Whether the files are those that were handed over last.
    pub(crate) fn is_taken(&self) -> bool {
        let is_same = |(now, then): (&Watched, &Watched)| now.name == then.name && now.stamp == then.stamp;
        self.seen.len() == self.taken.len() && self.seen.iter().zip(&self.taken).all(is_same)
    }
    fn now(&self) -> Instant {
        self.clock.unwrap_or_else(Instant::now)
    }
    /// Looks at all of them, and says whether they are as they were the last time. Those that are not have to be left alone from now on.
    fn look(&mut self) -> bool {
        let mut is_same = true;
        for i in 0..self.seen.len() {
            let file = &self.seen[i];
            // some disks do not care about capital letters. So if it was not there before, its name has to be right as well
            let was_there = i == 0 || file.stamp.is_some();
            let stamp = stamp::at(&self.folder.join(&file.name));
            let stamp = stamp.filter(|_| was_there || is_there(&self.folder, &file.name));
            if stamp != file.stamp {
                let changed = self.now();
                let file = &mut self.seen[i];
                (file.stamp, file.changed, file.is_read) = (stamp, changed, false);
                is_same = false
            }
        }
        is_same
    }
    /// Reads the files from the main file on, and finds out which ones the game has now. It gives them back if every one of them is still
    /// the same after the last has been read. Otherwise, one can be from before a change and the next from after it, and nobody has ever
    /// written those two for each other.
    ///
    /// Those that have changed within this time stay closed, because somebody can still be writing them. They are missing in what it
    /// gives back, and until they have been read, they name whom they named before.
    fn read(&mut self, wait: Duration) -> Option<Vec<File>> {
        let (before, now) = (std::mem::take(&mut self.seen), self.now());
        let (mut names, mut all) = (vec![before[0].name.clone()], vec![]);
        while let Some(name) = names.get(self.seen.len()).cloned() {
            let known = before.iter().find(|f| f.name == name);
            let file = if let Some(file) = known.filter(|f| now - f.changed < wait) {
                file.clone()
            } else {
                let at = self.folder.join(&name);
                let open = fs::File::open(&at);
                self.tell(&name);
                let is_there = self.seen.is_empty() || is_there(&self.folder, &name);
                let stamp = match &open {
                    Ok(file) if is_there => stamp::of(file),
                    // if it was not there, that stays so, also if it comes back before the last look
                    Ok(_) => None,
                    Err(e) if e.kind() == ErrorKind::NotFound => None,
                    Err(_) => stamp::at(&at),
                };
                // nobody has watched it yet, or it has changed since the last look
                let changed = known.filter(|f| f.stamp == stamp).map_or_else(|| self.now(), |f| f.changed);
                let text = open.and_then(io::read_to_string).ok().filter(|_| is_there);
                all.extend(text.map(|t| (name.clone(), t)));
                let uses = all.last().filter(|f| f.0 == name).map(uses_in).unwrap_or_default();
                Watched { name, stamp, changed, is_read: true, uses }
            };
            names.extend(file.uses.iter().filter(|n| !names.contains(n)).cloned().collect::<Vec<_>>());
            self.seen.push(file)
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
pub(crate) fn ms_since(t: SystemTime) -> f64 {
    t.elapsed().map(|d| d.as_secs_f64() * 1000.0).unwrap_or(0.0)
}
