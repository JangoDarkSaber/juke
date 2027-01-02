//! What a game's own Bevy code meets: what the player presses, and what there is to tell.
use crate::{
    GameFile, Juke,
    ffi::{File, Refusal},
    files::ms_since,
};
use bevy::prelude::*;
use std::time::SystemTime;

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
/// What happened to a save. `ms` runs from the file being written, or a link being changed, to the change being in place. The wait
/// ([`QUIET`](crate::QUIET)) is a part of that.
#[derive(Message)]
pub enum Saved {
    Live {
        ms: f64,
        changes: Vec<Change>,
    },
    Waiting(String),
    /// `file` is empty if the game is in one file.
    Refused {
        ms: f64,
        file: String,
        line: u32,
        message: String,
    },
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

/// A save that only running code is blocking: its files, when they were written, and what it is waiting for. It goes in later, unless
/// somebody has begun to write newer ones by then.
#[derive(Resource, Default)]
pub(crate) struct Held(Option<(Vec<File>, SystemTime, Refusal)>);

/// Takes in the game after one of its files was saved. It knows nothing about the game.
pub(crate) fn watch(
    mut juke: NonSendMut<Juke>,
    mut file: ResMut<GameFile>,
    mut held: ResMut<Held>,
    mut out: MessageWriter<Saved>,
) {
    let (files, when, told) = match file.new_files() {
        Some((t, w)) => (t, w, None),
        // if these are no longer the files, it stays out, even if nobody knows yet whether the new ones are finished
        None => match held.0.take_if(|_| file.is_taken()) {
            Some((t, w, why)) => (t, w, Some(why)),
            None => return,
        },
    };
    held.0 = None;
    if files.is_empty() {
        // somebody has written the main file, and it cannot be read. So far, nobody is told
        return;
    }
    let before = juke.tuning();
    let result = juke.reload_files(&files);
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
            held.0 = Some((files, when, why))
        }
        Err(why) => {
            out.write(Saved::Refused { ms, file: why.file, line: why.line, message: why.message });
        }
    }
}
