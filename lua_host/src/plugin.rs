//! Runs the Lua world inside Bevy: fixed ticks, movement, and reloading when the file is saved.
use crate::world::{Reload, Sensed, World, short};
use bevy::prelude::*;
use lab::*;
use std::{path::PathBuf, time::SystemTime};

pub const BUILT_IN: &str = include_str!("../../game/player.lua");
const JUMP_SPEED: &str = "jump_speed";

pub struct LuaPlugin {
    pub path: PathBuf,
}
#[derive(Component)]
struct LuaObject(usize);
/// A save that only running code is blocking: its text, when it was written, and what it is waiting for.
#[derive(Resource, Default)]
struct Held(Option<(String, SystemTime, String)>);

impl Plugin for LuaPlugin {
    fn build(&self, app: &mut App) {
        let hz = app.world().resource::<Time<Fixed>>().timestep().as_secs_f64().recip().round() as u32;
        // A broken file must not stop the game from opening: start with the built-in copy and report the problem.
        let (file, text) = GameFile::open(&self.path);
        let (lua, file) = match text.and_then(|t| World::new(&t, hz).ok()) {
            Some(world) => (world, file),
            None => (World::new(BUILT_IN, hz).expect("the built-in gameplay code loads"), file.retry()),
        };
        app.insert_non_send(lua)
            .insert_resource(file)
            .init_resource::<Held>()
            .add_observer(join)
            .add_observer(leave)
            .add_observer(toggle)
            .add_systems(PreUpdate, watch) // never during a tick
            .add_systems(FixedUpdate, step)
            .add_systems(Update, show);
    }
}

fn join(add: On<Add<Player>>, mut commands: Commands, players: Query<&Player>, mut lua: NonSendMut<World>) {
    let p = players.get(add.entity).expect("just added");
    let id = match lua.spawn("Player", p.name) {
        Ok(id) => id,
        Err(why) => {
            error!("{why}");
            return;
        }
    };
    if p.own_jump_speed.is_some() {
        lua.set_own(id, JUMP_SPEED, p.own_jump_speed);
    }
    commands.entity(add.entity).insert(LuaObject(id));
}
fn leave(gone: On<Remove<LuaObject>>, objects: Query<&LuaObject>, mut lua: NonSendMut<World>) {
    if let Ok(o) = objects.get(gone.entity) {
        lua.remove(o.0);
    }
}
fn toggle(on: On<ToggleOwnJumpSpeed>, objects: Query<&LuaObject>, mut lua: NonSendMut<World>) {
    if let Ok(o) = objects.get(on.entity)
        && let Some((value, own)) = lua.tuned(o.0, JUMP_SPEED)
    {
        lua.set_own(o.0, JUMP_SPEED, (!own).then_some(value));
    }
}
fn show(lua: NonSend<World>, mut q: Query<(&LuaObject, &mut JumpSpeed)>) {
    for (o, mut s) in &mut q {
        if let Some((value, own)) = lua.tuned(o.0, JUMP_SPEED) {
            *s = JumpSpeed { value, own }
        }
    }
}

fn step(
    mut lua: NonSendMut<World>,
    controls: Res<Controls>,
    limit: Res<Limit>,
    mut bodies: Query<(&LuaObject, &mut Body)>,
    mut notes: MessageWriter<Note>,
) {
    for (o, body) in &bodies {
        lua.sense(o.0, Sensed { position: body.pos.to_array(), on_ground: body.grounded });
    }
    let d = controls.direction;
    if let Err(e) = lua.step(d.x, d.y, controls.jump, controls.dash) {
        notes.write(Note { fault: true, undone: false, text: e.to_string() });
        return;
    }
    for (o, mut body) in &mut bodies {
        if let Some(by) = lua.moved(o.0) {
            body.travel(by.into(), &limit);
        }
    }
    for (fault, text) in lua.messages() {
        if fault {
            error!("{text}");
        }
        notes.write(Note { fault, undone: false, text: short(&text) });
    }
}

fn watch(
    mut lua: NonSendMut<World>,
    mut file: ResMut<GameFile>,
    mut held: ResMut<Held>,
    mut out: MessageWriter<Saved>,
) {
    let (text, when, told) = match file.new_text() {
        Some((text, when)) => (text, when, None),
        None => match held.0.take() {
            Some((text, when, why)) => (text, when, Some(why)),
            None => return,
        },
    };
    held.0 = None;
    match lua.load(&text) {
        Reload::Live(changes) => {
            let changes = changes.into_iter().map(|c| Change { name: c.name, from: c.from, to: c.to }).collect();
            out.write(Saved::Live { ms: ms_since(when), changes });
        }
        // Only running code is in the way: keep the save and try again next frame, telling the player once.
        Reload::Waiting(why) => {
            if told.as_ref() != Some(&why) {
                out.write(Saved::Waiting(why.clone()));
            }
            held.0 = Some((text, when, why));
        }
        Reload::Refused(why) => {
            out.write(Saved::Refused { ms: ms_since(when), line: why.line, message: why.message });
        }
    }
}
