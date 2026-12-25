//! Runs a Volley world inside Bevy: fixed ticks, movement, and reloading when the file is saved.
use crate::ffi::{self, Handle, Refusal, Volley};
use bevy::prelude::*;
use lab::*;
use std::{path::PathBuf, time::SystemTime};

pub const BUILT_IN: &str = include_str!("../../game/player.vol");
const JUMP_SPEED: &str = "jump_speed";
/// Enough for every player in the speed test to dash at once.
const MAX_TASKS: u32 = 16384;

pub struct VolleyPlugin {
    pub path: PathBuf,
}
#[derive(Component)]
struct VolleyObject(Handle);
/// A save that only running code is blocking: its text, when it was written, and what it is waiting for.
#[derive(Resource, Default)]
struct Held(Option<(String, SystemTime, Refusal)>);

impl Plugin for VolleyPlugin {
    fn build(&self, app: &mut App) {
        let hz = app.world().resource::<Time<Fixed>>().timestep().as_secs_f64().recip().round() as u32;
        // A broken file must not stop the game from opening: start with the built-in copy and report the problem.
        let (file, text) = GameFile::open(&self.path);
        let (volley, file) = match text.and_then(|t| Volley::new(&t, hz, MAX_TASKS).ok()) {
            Some(v) => (v, file),
            None => (Volley::new(BUILT_IN, hz, MAX_TASKS).expect("the built-in gameplay code compiles"), file.retry()),
        };
        app.insert_non_send(volley)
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

fn join(add: On<Add<Player>>, mut commands: Commands, players: Query<&Player>, mut volley: NonSendMut<Volley>) {
    let p = players.get(add.entity).expect("just added");
    let Some(h) = volley.spawn("Player", p.name, add.entity.to_bits()) else {
        error!("the gameplay code does not define Player");
        return;
    };
    if p.own_jump_speed.is_some() {
        volley.set_own(h, JUMP_SPEED, p.own_jump_speed);
    }
    commands.entity(add.entity).insert(VolleyObject(h));
}
fn leave(gone: On<Remove<VolleyObject>>, objects: Query<&VolleyObject>, mut volley: NonSendMut<Volley>) {
    if let Ok(o) = objects.get(gone.entity) {
        volley.despawn(o.0);
    }
}
fn toggle(on: On<ToggleOwnJumpSpeed>, objects: Query<&VolleyObject>, mut volley: NonSendMut<Volley>) {
    if let Ok(o) = objects.get(on.entity)
        && let Some((v, own)) = volley.tuned(o.0, JUMP_SPEED)
    {
        volley.set_own(o.0, JUMP_SPEED, (!own).then_some(v));
    }
}
fn show(volley: NonSend<Volley>, mut q: Query<(&VolleyObject, &mut JumpSpeed)>) {
    for (o, mut s) in &mut q {
        if let Some((value, own)) = volley.tuned(o.0, JUMP_SPEED) {
            *s = JumpSpeed { value, own }
        }
    }
}

fn step(
    mut volley: NonSendMut<Volley>,
    controls: Res<Controls>,
    limit: Res<Limit>,
    mut bodies: Query<(&VolleyObject, &mut Body)>,
    mut notes: MessageWriter<Note>,
    mut told: Local<Vec<String>>,
) {
    let press = if controls.jump { ffi::JUMP } else { 0 } | if controls.dash { ffi::DASH } else { 0 };
    let d = controls.direction;
    let inputs: Vec<_> = bodies
        .iter()
        .map(|(o, b)| ffi::Input {
            object: o.0,
            move_x: d.x,
            move_y: d.y,
            flags: press | if b.grounded { ffi::ON_GROUND } else { 0 },
        })
        .collect();
    let Some(moves) = volley.tick(&inputs) else {
        notes.write(Note { fault: true, text: "Volley could not run this tick".into() });
        return;
    };
    for m in moves {
        if let Some((_, mut b)) = Entity::try_from_bits(m.host_id).and_then(|e| bodies.get_mut(e).ok()) {
            b.travel(Vec3::new(m.dx, m.dy, m.dz), &limit)
        }
    }
    for (fault, text) in volley.messages() {
        notes.write(Note { fault, text });
    }
    // Volley ends tasks without being asked, so the terminal says which and why. A fault is on the screen already,
    // and what happens in every tick is said once.
    let endings: Vec<_> = volley.endings().into_iter().filter(|e| !e.0).map(|e| e.1).collect();
    for text in endings.iter().filter(|e| !told.contains(e)) {
        info!("{text}")
    }
    *told = endings
}

fn watch(
    mut volley: NonSendMut<Volley>,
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
    let before = volley.tuning();
    let result = volley.reload(&text);
    let ms = ms_since(when);
    match result {
        Ok(()) => {
            let changes = volley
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

#[cfg(test)]
mod tests {
    use super::*;
    use lab::testing::Game;

    fn game(source: &str) -> Game {
        Game::new(60, source, |path| VolleyPlugin { path })
    }

    #[test]
    fn a_broken_save_changes_nothing() {
        let mut g = game(BUILT_IN);
        g.save(&BUILT_IN.replace("7.5mps", "9s"));
        g.wait(5);
        assert!(
            matches!(&g.saved()[..], [Saved::Refused { line: 6, message, .. }] if message == "jump_speed needs Speed, but this is Seconds")
        );
        assert!((g.jump().0 - 1.406).abs() < 0.003);
    }

    #[test]
    fn a_save_that_breaks_a_running_dash_waits_for_it() {
        let mut g = game(BUILT_IN);
        let without_setting = BUILT_IN
            .replace("7.5mps", "9mps")
            .replace("    dash_distance: Distance = 0.9m\n", "")
            .replace("p.tuning.dash_distance", "0.9m");
        g.save(&without_setting);
        g.press(1.0, false, true); // the dash starts before the save is picked up
        g.wait(31);
        assert!(
            matches!(&g.saved()[..], [Saved::Waiting(why), Saved::Live { .. }] if why.contains("dash") && why.contains("Tuning.dash_distance") && why.contains("Ada"))
        );
        let (ada, bo) = g.jump();
        assert!(ada > 1.9 && bo < 1.5, "{ada} {bo}"); // the higher jump went in with the same save
    }

    #[test]
    fn the_same_inputs_give_the_same_state() {
        let play = || {
            let mut g = game(BUILT_IN);
            let mut r = 7u64;
            (0..1200)
                .map(|_| {
                    r = r * 48271 % 2147483647;
                    g.press((r % 3) as f32 - 1.0, r % 41 == 0, r % 67 == 0);
                    (g.app.world().non_send::<Volley>().hash(), g.at(g.ada).to_array().map(f32::to_bits))
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(play(), play());
    }

    #[test]
    fn a_player_who_leaves_takes_their_dash_along() {
        let mut g = game(BUILT_IN);
        g.press(1.0, false, true);
        assert_eq!(g.app.world().non_send::<Volley>().live_tasks(), 2);
        let ada = g.ada;
        g.app.world_mut().despawn(ada);
        assert_eq!(g.app.world().non_send::<Volley>().live_tasks(), 1);
    }

    #[test]
    fn a_broken_file_does_not_stop_the_game_from_opening() {
        let mut g = game("play module oops {");
        g.wait(3);
        assert!(matches!(&g.saved()[..], [Saved::Refused { .. }]));
        assert!((g.jump().0 - 1.406).abs() < 0.003);
    }
}
