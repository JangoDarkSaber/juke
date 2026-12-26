//! The numbers a designer can change while the game runs, from game/player.ron.
use bevy::prelude::*;
use lab::{Change, GameFile, JumpSpeed, Player, Saved, ToggleOwnJumpSpeed, ms_since};
use serde::{Deserialize, Deserializer};
use std::{path::PathBuf, time::Duration};

pub const BUILT_IN: &str = include_str!("../../game/player.ron");

#[derive(Resource, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Tuning {
    pub run_speed: f32,
    pub jump_speed: f32,
    pub gravity: f32,
    pub dash_speed: f32,
    #[serde(deserialize_with = "seconds")]
    pub coyote_time: Duration,
    #[serde(deserialize_with = "seconds")]
    pub jump_buffer: Duration,
}

/// Values this character keeps when the shared default changes.
#[derive(Component, Default)]
pub struct Overrides {
    pub jump_speed: Option<f32>,
}

fn seconds<'de, D: Deserializer<'de>>(d: D) -> Result<Duration, D::Error> {
    Duration::try_from_secs_f64(f64::deserialize(d)?).map_err(serde::de::Error::custom)
}

impl Tuning {
    fn changes(&self, new: &Tuning) -> Vec<Change> {
        [
            ("run_speed", self.run_speed, new.run_speed),
            ("jump_speed", self.jump_speed, new.jump_speed),
            ("gravity", self.gravity, new.gravity),
            ("dash_speed", self.dash_speed, new.dash_speed),
            ("coyote_time", self.coyote_time.as_secs_f32(), new.coyote_time.as_secs_f32()),
            ("jump_buffer", self.jump_buffer.as_secs_f32(), new.jump_buffer.as_secs_f32()),
        ]
        .into_iter()
        .filter(|(_, from, to)| from != to)
        .map(|(name, from, to)| Change { name: name.into(), from, to })
        .collect()
    }
}

pub struct TuningPlugin {
    pub path: PathBuf,
}

impl Plugin for TuningPlugin {
    fn build(&self, app: &mut App) {
        // A broken file must not stop the game from opening: start with the built-in copy and report the problem.
        let (file, text) = GameFile::open(&self.path);
        let (tuning, file) = match text.and_then(|t| ron::from_str::<Tuning>(&t).ok()) {
            Some(tuning) => (tuning, file),
            None => (ron::from_str(BUILT_IN).expect("the built-in settings are valid"), file.retry()),
        };
        app.insert_resource(tuning)
            .insert_resource(file)
            .add_observer(own_values)
            .add_observer(toggle)
            .add_systems(PreUpdate, reload)
            .add_systems(Update, show);
    }
}

fn own_values(add: On<Add<Player>>, players: Query<&Player>, mut commands: Commands) {
    if let Ok(player) = players.get(add.entity) {
        commands.entity(add.entity).insert(Overrides { jump_speed: player.own_jump_speed });
    }
}

fn toggle(on: On<ToggleOwnJumpSpeed>, tuning: Res<Tuning>, mut overrides: Query<&mut Overrides>) {
    if let Ok(mut own) = overrides.get_mut(on.entity) {
        own.jump_speed = if own.jump_speed.is_some() { None } else { Some(tuning.jump_speed) };
    }
}

fn show(tuning: Res<Tuning>, mut players: Query<(&Overrides, &mut JumpSpeed)>) {
    for (own, mut shown) in &mut players {
        *shown = JumpSpeed { value: own.jump_speed.unwrap_or(tuning.jump_speed), own: own.jump_speed.is_some() };
    }
}

fn reload(mut file: ResMut<GameFile>, mut tuning: ResMut<Tuning>, mut saved: MessageWriter<Saved>) {
    let Some((text, when)) = file.new_text() else { return };
    match ron::from_str::<Tuning>(&text) {
        Ok(new) => {
            let changes = tuning.changes(&new);
            *tuning = new;
            saved.write(Saved::Live { ms: ms_since(when), changes });
        }
        Err(e) => {
            saved.write(Saved::Refused {
                ms: ms_since(when),
                line: e.span.start.line as u32,
                message: e.code.to_string(),
            });
        }
    }
}
