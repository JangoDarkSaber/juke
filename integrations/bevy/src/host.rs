//! What a game's own Bevy code meets: what the player presses, the file that is watched, and what there is to tell.
use crate::{Juke, ffi::Refusal};
use bevy::prelude::*;
use std::{
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

/// Direction is held. Jump and dash are seen by exactly one tick, however many run in a frame.
#[derive(Resource, Default)]
pub struct Controls {
    pub direction: Vec2,
    pub jump: bool,
    pub dash: bool,
}
/// A tuning value that has changed with a save.
pub struct Change {
    pub name: String,
    pub from: f32,
    pub to: f32,
}
/// What happened to a save. `ms` runs from the file being written to the change being in place.
#[derive(Message)]
pub enum Saved {
    Live { ms: f64, changes: Vec<Change> },
    Waiting(String),
    Refused { ms: f64, line: u32, message: String },
}
/// A message or error from the gameplay code.
#[derive(Message)]
pub struct Note {
    pub fault: bool,
    /// The step that said it has failed later, so what it tells about has not happened.
    pub undone: bool,
    pub text: String,
}
impl Note {
    /// As it is shown to whoever makes the game.
    pub fn shown(&self) -> String {
        if self.undone { format!("{} (undone, because this step failed)", self.text) } else { self.text.clone() }
    }
}

/// What every host needs, whatever the game is. It has to be added before the game.
pub struct HostPlugin {
    /// Ticks in a second.
    pub hz: u32,
}
impl Plugin for HostPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Time::<Fixed>::from_hz(self.hz as f64))
            .init_resource::<Controls>()
            .add_message::<Saved>()
            .add_message::<Note>()
            .add_systems(FixedLast, |mut c: ResMut<Controls>| (c.jump, c.dash) = (false, false));
    }
}

/// The game's file, watched while the game runs.
#[derive(Resource)]
pub struct GameFile {
    pub path: PathBuf,
    seen: Option<Stamp>,
    taken: Option<Stamp>,
}
type Stamp = (SystemTime, u64);
impl GameFile {
    /// Opens the file and returns its text, if it can be read.
    pub fn open(path: &Path) -> (Self, Option<String>) {
        let taken = stamp(path);
        (GameFile { path: path.into(), seen: taken, taken }, fs::read_to_string(path).ok())
    }
    /// Report the file again on the next look, because what it held at the start could not be used.
    pub fn retry(mut self) -> Self {
        self.taken = None;
        self
    }
    /// The new text and when it was written, once per save. Editors often write in two steps, so the file must look the
    /// same twice running.
    pub fn new_text(&mut self) -> Option<(String, SystemTime)> {
        let now = stamp(&self.path);
        let settled = now.is_some() && now == self.seen && now != self.taken;
        self.seen = now;
        let text = settled.then(|| fs::read_to_string(&self.path).ok()).flatten().filter(|t| !t.is_empty())?;
        self.taken = now;
        Some((text, now?.0))
    }
}
fn stamp(p: &Path) -> Option<Stamp> {
    let m = fs::metadata(p).ok()?;
    Some((m.modified().ok()?, m.len()))
}
fn ms_since(t: SystemTime) -> f64 {
    t.elapsed().map(|d| d.as_secs_f64() * 1000.0).unwrap_or(0.0)
}

/// A save that only running code is blocking: its text, when it was written, and what it is waiting for.
#[derive(Resource, Default)]
pub(crate) struct Held(Option<(String, SystemTime, Refusal)>);

/// Takes in the file after it was saved. It knows nothing about the game.
pub(crate) fn watch(
    mut juke: NonSendMut<Juke>,
    mut file: ResMut<GameFile>,
    mut held: ResMut<Held>,
    mut out: MessageWriter<Saved>,
) {
    let (text, when, told) = match file.new_text() {
        Some((t, w)) => (t, w, None),
        None => match held.0.take() {
            Some((t, w, why)) => (t, w, Some(why)),
            None => return,
        },
    };
    held.0 = None;
    let before = juke.tuning();
    let result = juke.reload(&text);
    let ms = ms_since(when);
    match result {
        Ok(()) => {
            let changes = juke
                .tuning()
                .into_iter()
                .filter_map(|t| {
                    let old = before.iter().find(|b| b.name == t.name && b.ty == t.ty)?;
                    (old.value != t.value).then_some(Change { from: old.value, to: t.value, name: t.name })
                })
                .collect();
            out.write(Saved::Live { ms, changes });
        }
        // Only running code is in the way: keep the save and try again next frame, telling the player once.
        Err(why) if !why.task.is_empty() => {
            if told.as_ref() != Some(&why) {
                out.write(Saved::Waiting(
                    why.message.replace("Save again when it finishes", "This will go in when it finishes."),
                ));
            }
            held.0 = Some((text, when, why))
        }
        Err(why) => {
            out.write(Saved::Refused { ms, line: why.line, message: why.message });
        }
    }
}
