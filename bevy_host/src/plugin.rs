//! Runs a Volley world inside Bevy: fixed ticks, movement, and reloading when the file is saved.
use crate::ffi::{self, Handle, Refusal, Volley};
use bevy::prelude::*;
use std::{fs, path::PathBuf, time::SystemTime};

pub struct VolleyPlugin {
    pub path: PathBuf,
    pub fallback: &'static str,
    pub hz: u32,
}

#[derive(Component)]
pub struct VolleyObject(pub Handle);
/// Position in metres, now and one tick ago.
#[derive(Component, Default)]
pub struct Body {
    pub pos: Vec3,
    pub was: Vec3,
    pub grounded: bool,
}
/// Direction is held. Jump and dash are taken by exactly one tick, however many run in a frame.
#[derive(Resource, Default)]
pub struct Controls {
    pub direction: Vec2,
    pub jump: bool,
    pub dash: bool,
}
/// How far left or right a body may go.
#[derive(Resource)]
pub struct Limit(pub f32);
pub struct Change {
    pub name: String,
    pub from: f32,
    pub to: f32,
}
/// What happened to a save. `ms` runs from the file being written to the new code being in place.
#[derive(Message)]
pub enum Saved {
    Live { ms: f64, changes: Vec<Change> },
    Waiting(Refusal),
    Refused { ms: f64, why: Refusal },
}
#[derive(Message)]
pub struct Note {
    pub fault: bool,
    pub text: String,
}

type Stamp = (SystemTime, u64);
#[derive(Resource)]
pub struct Source {
    pub path: PathBuf,
    seen: Option<Stamp>,
    taken: Option<Stamp>,
    waiting: Option<(String, SystemTime, Refusal)>,
}

impl Plugin for VolleyPlugin {
    fn build(&self, app: &mut App) {
        // A broken file must not stop the game from opening: start with the built-in copy and report the problem.
        let volley = fs::read_to_string(&self.path).ok().and_then(|s| Volley::new(&s, self.hz, 256).ok());
        let taken = volley.is_some().then(|| stamp(&self.path)).flatten();
        let volley = volley
            .unwrap_or_else(|| Volley::new(self.fallback, self.hz, 256).expect("the built-in gameplay code compiles"));
        app.insert_non_send(volley)
            .insert_resource(Time::<Fixed>::from_hz(self.hz as f64))
            .insert_resource(Source { path: self.path.clone(), seen: taken, taken, waiting: None })
            .insert_resource(Limit(f32::INFINITY))
            .init_resource::<Controls>()
            .add_message::<Saved>()
            .add_message::<Note>()
            .add_systems(PreUpdate, watch) // never during a tick
            .add_systems(FixedUpdate, step);
    }
}

fn stamp(p: &PathBuf) -> Option<Stamp> {
    let m = fs::metadata(p).ok()?;
    Some((m.modified().ok()?, m.len()))
}

fn step(
    mut volley: NonSendMut<Volley>,
    mut controls: ResMut<Controls>,
    limit: Res<Limit>,
    mut bodies: Query<(Entity, &VolleyObject, &mut Body)>,
    mut notes: MessageWriter<Note>,
) {
    let press = if controls.jump { ffi::JUMP } else { 0 } | if controls.dash { ffi::DASH } else { 0 };
    let d = controls.direction;
    (controls.jump, controls.dash) = (false, false);
    let inputs: Vec<_> = bodies
        .iter()
        .map(|(_, o, b)| ffi::Input {
            object: o.0,
            move_x: d.x,
            move_y: d.y,
            flags: press | if b.grounded { ffi::ON_GROUND } else { 0 },
        })
        .collect();
    for (_, _, mut b) in &mut bodies {
        b.was = b.pos
    }
    let Some(moves) = volley.tick(&inputs) else {
        notes.write(Note { fault: true, text: "Volley could not run this tick".into() });
        return;
    };
    for m in moves {
        let Some((_, _, mut b)) = Entity::try_from_bits(m.host_id).and_then(|e| bodies.get_mut(e).ok()) else {
            continue;
        };
        b.pos += Vec3::new(m.dx, m.dy, m.dz);
        b.pos.x = b.pos.x.clamp(-limit.0, limit.0);
        b.grounded = b.pos.y <= 0.0;
        b.pos.y = b.pos.y.max(0.0);
    }
    for (fault, text) in volley.messages() {
        notes.write(Note { fault, text });
    }
}

fn watch(mut volley: NonSendMut<Volley>, mut source: ResMut<Source>, mut out: MessageWriter<Saved>) {
    let now = stamp(&source.path);
    // Editors often write in two steps, so act only when the file looked the same on two frames running.
    if now.is_some()
        && now == source.seen
        && now != source.taken
        && let Ok(text) = fs::read_to_string(&source.path)
        && !text.is_empty()
    {
        source.taken = now;
        source.waiting = None;
        take(&mut volley, &mut source, text, now.unwrap().0, None, &mut out);
    } else if let Some((text, when, why)) = source.waiting.take() {
        take(&mut volley, &mut source, text, when, Some(why), &mut out)
    }
    source.seen = now;
}

fn take(
    volley: &mut Volley,
    source: &mut Source,
    text: String,
    when: SystemTime,
    told: Option<Refusal>,
    out: &mut MessageWriter<Saved>,
) {
    let before = volley.tuning();
    let result = volley.reload(&text);
    let ms = when.elapsed().map(|d| d.as_secs_f64() * 1000.0).unwrap_or(0.0);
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
                out.write(Saved::Waiting(why.clone()));
            }
            source.waiting = Some((text, when, why))
        }
        Err(why) => {
            out.write(Saved::Refused { ms, why });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::time::TimeUpdateStrategy;
    const SRC: &str = include_str!("../../game/player.vol");

    struct Game {
        app: App,
        path: PathBuf,
        ada: Entity,
        bo: Entity,
        saves: Vec<Saved>,
    }
    fn game(tag: &str, hz: u32) -> Game {
        let path = std::env::temp_dir().join(format!("volley-{}-{tag}.vol", std::process::id()));
        fs::write(&path, SRC).unwrap();
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, VolleyPlugin { path: path.clone(), fallback: SRC, hz }))
            .insert_resource(TimeUpdateStrategy::FixedTimesteps(1));
        let mut add = |n: &str| {
            let e = app.world_mut().spawn(Body { grounded: true, ..default() }).id();
            let h = app.world_mut().non_send_mut::<Volley>().spawn("Player", n, e.to_bits()).unwrap();
            app.world_mut().entity_mut(e).insert(VolleyObject(h));
            e
        };
        let (ada, bo) = (add("Ada"), add("Bo"));
        let h = app.world().get::<VolleyObject>(bo).unwrap().0;
        assert!(app.world_mut().non_send_mut::<Volley>().set_own(h, "jump_speed", Some(7.5)));
        app.update();
        Game { app, path, ada, bo, saves: vec![] }
    }
    impl Game {
        fn press(&mut self, x: f32, jump: bool, dash: bool) {
            let mut c = self.app.world_mut().resource_mut::<Controls>();
            c.direction.x = x;
            c.jump |= jump;
            c.dash |= dash;
            self.app.update();
            self.saves.extend(self.app.world_mut().resource_mut::<Messages<Saved>>().drain())
        }
        fn at(&self, e: Entity) -> Vec3 {
            self.app.world().get::<Body>(e).unwrap().pos
        }
        fn jump(&mut self) -> (f32, f32) {
            let mut top = (0f32, 0f32);
            for i in 0..400 {
                self.press(0.0, i == 2, false);
                top = (top.0.max(self.at(self.ada).y), top.1.max(self.at(self.bo).y))
            }
            top
        }
        fn save(&mut self, s: &str) {
            std::thread::sleep(std::time::Duration::from_millis(15));
            fs::write(&self.path, s).unwrap()
        }
        fn saved(&mut self) -> Vec<Saved> {
            std::mem::take(&mut self.saves)
        }
    }
    impl Drop for Game {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.path);
        }
    }

    #[test]
    fn saving_the_file_changes_a_running_player_but_not_an_override() {
        let mut g = game("tune", 60);
        let (a, b) = g.jump();
        assert!((a - 1.406).abs() < 0.003 && a == b, "{a} {b}");
        g.press(1.0, false, false);
        let x = g.at(g.ada).x;
        g.save(&SRC.replace("jump_speed: Speed = 7.5mps", "jump_speed: Speed = 9mps"));
        g.press(0.0, false, false);
        g.press(0.0, false, false);
        g.press(0.0, false, false);
        let s = g.saved();
        assert!(
            matches!(&s[..], [Saved::Live { ms, changes }] if *ms < 1000.0 && changes.len() == 1 && changes[0].from == 7.5 && changes[0].to == 9.0)
        );
        assert_eq!(g.at(g.ada).x, x, "the player moved");
        let (a, b) = g.jump();
        assert!((a - 2.025).abs() < 0.003 && (b - 1.406).abs() < 0.003, "{a} {b}");
    }
    #[test]
    fn a_broken_save_changes_nothing() {
        let mut g = game("broken", 60);
        g.save(&SRC.replace("7.5mps", "9s"));
        for _ in 0..5 {
            g.press(0.0, false, false)
        }
        assert!(
            matches!(&g.saved()[..], [Saved::Refused { why, .. }] if why.line == 8 && why.message == "jump_speed needs Speed, but this is Seconds")
        );
        assert!((g.jump().0 - 1.406).abs() < 0.003);
    }
    #[test]
    fn a_save_that_breaks_a_running_dash_waits_for_it() {
        let mut g = game("wait", 60);
        let s: String = SRC
            .replace("7.5mps", "9mps")
            .replace(" + p.push", "")
            .lines()
            .filter(|l| !l.contains("push: Disp") && !l.contains("p.push"))
            .map(|l| format!("{l}\n"))
            .collect();
        g.save(&s);
        g.press(1.0, false, true);
        g.press(0.0, false, false); // dash starts before the save is picked up
        for _ in 0..30 {
            g.press(0.0, false, false)
        }
        let seen = g.saved();
        assert!(
            matches!(&seen[..], [Saved::Waiting(w), Saved::Live { .. }] if w.task == "dash" && w.message.contains("Player.push") && w.message.contains("Ada")),
            "{}",
            seen.len()
        );
        let top = g.jump();
        assert!(top.0 > 1.9 && top.1 < 1.4, "{top:?}"); // the higher jump went in with the same save
    }
    #[test]
    fn jump_and_dash_do_not_depend_on_the_tick_rate() {
        for hz in [30, 50, 60, 120, 144, 240] {
            let mut g = game(&format!("rate{hz}"), hz);
            let top = g.jump().0;
            assert!((top - 1.40625).abs() < 0.003, "{top} at {hz}");
            g.press(1.0, false, true);
            for _ in 0..hz {
                g.press(0.0, false, false)
            }
            let d = g.at(g.ada).x - 6.0 / hz as f32;
            assert!((d - 0.9).abs() < 1e-4, "{d} at {hz}");
        }
    }
    #[test]
    fn frame_rate_does_not_change_the_game() {
        let play = |per_frame: u32| {
            let mut g = game(&format!("frames{per_frame}"), 60);
            g.app.insert_resource(TimeUpdateStrategy::FixedTimesteps(per_frame));
            for i in 0..240 / per_frame {
                g.press(if i % 40 < 20 / per_frame { 1.0 } else { 0.0 }, false, false)
            }
            g.press(1.0, true, true);
            for _ in 0..120 / per_frame {
                g.press(1.0, false, false)
            }
            g.at(g.ada).y
        };
        assert_eq!(play(1), 0.0);
        assert_eq!(play(4), 0.0);
        // one press is taken by one tick, even when several ticks share a frame
        let mut g = game("edge", 60);
        g.app.insert_resource(TimeUpdateStrategy::FixedTimesteps(4));
        g.press(1.0, false, true);
        g.press(0.0, false, false);
        for _ in 0..10 {
            g.press(0.0, false, false)
        }
        let d = g.at(g.ada).x - 4.0 * 0.1;
        assert!((d - 0.9).abs() < 1e-4, "{d}");
    }
    #[test]
    fn the_same_inputs_give_the_same_state() {
        let play = |tag: &str| {
            let mut g = game(tag, 60);
            let mut r = 7u64;
            let mut out = vec![];
            for _ in 0..1200 {
                r = r * 48271 % 2147483647;
                g.press((r % 3) as f32 - 1.0, r % 41 == 0, r % 67 == 0);
                out.push((g.app.world().non_send::<Volley>().hash(), g.at(g.ada).to_array().map(f32::to_bits)))
            }
            out
        };
        assert_eq!(play("same1"), play("same2"));
    }
}
