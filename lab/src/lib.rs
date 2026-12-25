//! What both versions of the jump lab share. Neither version may change anything in here for its own benefit.
//!
//! A gameplay version adds its own components when a [`Player`] appears, moves each [`Body`] in `FixedUpdate`,
//! keeps [`JumpSpeed`] current so it can be shown, answers [`ToggleOwnJumpSpeed`], and reports saves with [`Saved`].
pub mod testing;
pub mod visuals;
use bevy::prelude::*;
use std::{
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

/// One character. `own_jump_speed` is a value this character keeps when the shared default changes.
#[derive(Component)]
#[require(Body, JumpSpeed)]
pub struct Player {
    pub name: &'static str,
    pub own_jump_speed: Option<f32>,
}
/// The two characters in the lab.
pub const PLAYERS: [Player; 2] =
    [Player { name: "Ada", own_jump_speed: None }, Player { name: "Bo", own_jump_speed: Some(7.5) }];

/// Position in metres, now and one tick ago.
#[derive(Component)]
pub struct Body {
    pub pos: Vec3,
    pub was: Vec3,
    pub grounded: bool,
}
impl Default for Body {
    fn default() -> Self {
        Body { pos: Vec3::ZERO, was: Vec3::ZERO, grounded: true }
    }
}
impl Body {
    /// The lab's whole physics engine: move, then stop at the floor and the edges of the screen.
    pub fn travel(&mut self, by: Vec3, limit: &Limit) {
        self.pos += by;
        self.pos.x = self.pos.x.clamp(-limit.0, limit.0);
        self.grounded = self.pos.y <= 0.0;
        self.pos.y = self.pos.y.max(0.0);
    }
}
/// How far left or right a body may go.
#[derive(Resource)]
pub struct Limit(pub f32);
/// Direction is held. Jump and dash are seen by exactly one tick, however many run in a frame.
#[derive(Resource, Default)]
pub struct Controls {
    pub direction: Vec2,
    pub jump: bool,
    pub dash: bool,
}

/// The jump speed a character is using, for display.
#[derive(Component, Default)]
pub struct JumpSpeed {
    pub value: f32,
    pub own: bool,
}
/// Give this character its own jump speed, or return it to the shared default.
#[derive(EntityEvent)]
pub struct ToggleOwnJumpSpeed {
    pub entity: Entity,
}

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

pub struct LabPlugin {
    pub hz: u32,
}
impl Plugin for LabPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Time::<Fixed>::from_hz(self.hz as f64))
            .insert_resource(Limit(f32::INFINITY))
            .init_resource::<Controls>()
            .add_message::<Saved>()
            .add_message::<Note>()
            .add_systems(FixedFirst, |mut bodies: Query<&mut Body>| {
                for mut b in &mut bodies {
                    b.was = b.pos
                }
            })
            .add_systems(FixedLast, |mut c: ResMut<Controls>| (c.jump, c.dash) = (false, false));
    }
}

/// The file a designer edits, watched while the game runs.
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
    /// The new text and when it was written, once per save. Editors often write in two steps, so the file must look the same twice running.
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
pub fn ms_since(t: SystemTime) -> f64 {
    t.elapsed().map(|d| d.as_secs_f64() * 1000.0).unwrap_or(0.0)
}

/// Changes one number in a game file and saves it, as a designer would. Works for `name: Type = 7.5mps`, `name: 7.5,` and `name = 7.5,`.
pub fn nudge(path: &Path, field: &str, by: f32) -> Result<(), String> {
    let text = fs::read_to_string(path).map_err(|e| format!("Could not read {}: {e}", path.display()))?;
    let lost = || format!("Could not find a number for {field} in {}", path.display());
    let (start, line) = text
        .split_inclusive('\n')
        .scan(0, |at, l| {
            let s = *at;
            *at += l.len();
            Some((s, l))
        })
        .find(|(_, l)| l.trim_start().strip_prefix(field).is_some_and(|r| r.trim_start().starts_with([':', '='])))
        .ok_or_else(lost)?;
    let from = start + line.find('=').or_else(|| line.find(':')).ok_or_else(lost)? + 1;
    let from = from + text[from..].len() - text[from..].trim_start().len();
    let len = text[from..].find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(0);
    let v: f32 = text[from..from + len].parse().map_err(|_| lost())?;
    fs::write(path, format!("{}{:?}{}", &text[..from], (v + by).max(0.0), &text[from + len..]))
        .map_err(|e| format!("Could not save {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    #[test]
    fn nudge_changes_only_the_number() {
        let p = std::env::temp_dir().join(format!("lab-nudge-{}", std::process::id()));
        for (before, after) in [
            ("a: 1\n    jump_speed: Speed = 7.5mps\nb", "a: 1\n    jump_speed: Speed = 8.0mps\nb"),
            ("(\r\n  jump_speed: 7.5, // note\r\n)", "(\r\n  jump_speed: 8.0, // note\r\n)"),
            ("{\n  jump_speed = 7.5,  -- note\n}", "{\n  jump_speed = 8.0,  -- note\n}"),
        ] {
            std::fs::write(&p, before).unwrap();
            super::nudge(&p, "jump_speed", 0.5).unwrap();
            assert_eq!(std::fs::read_to_string(&p).unwrap(), after);
        }
        assert!(super::nudge(&p, "gravity", 1.0).is_err());
        std::fs::remove_file(p).unwrap();
    }
}
