//! Edits both game files thousands of times while they are being played, and checks every single tick.
//!
//! The test keeps its own copy of what should happen. If a player is ever anywhere else, or a remembered value is lost,
//! counted twice or left over, that is a silent fault and the test fails.
use lua_jump_lab::world::{Reload, Sensed, World};
use volley_jump_lab::ffi::{self, Handle, Volley};

const DT: f32 = 1.0 / 60.0;
const DASH_TICKS: u32 = 9;

/// A number each player remembers. It starts at `start`, grows by `step` every tick, and pushes the player along z.
#[derive(Clone)]
struct Field {
    name: String,
    start: f32,
    step: f32,
    was: Option<String>,
}
/// The game file, as the test understands it.
#[derive(Clone)]
struct File {
    jump: f32,
    run: f32,
    gravity: f32,
    fields: Vec<Field>,
    broken: bool,
}

#[derive(Debug, PartialEq)]
enum Outcome {
    Live,
    Waiting,
    Refused(String),
}
trait Version {
    fn write(file: &File) -> String;
    fn new(file: &File) -> Self;
    fn load(&mut self, text: &str) -> Outcome;
    /// Moves Ada and Bo by one tick.
    fn tick(&mut self, at: &[[f32; 3]; 2], x: f32, jump: bool, dash: bool) -> [[f32; 3]; 2];
    fn messages(&mut self) -> Vec<String>;
}
fn put(text: &mut String, before: &str, new: &str) {
    assert_eq!(text.matches(before).count(), 1, "{before}");
    *text = text.replace(before, &format!("{new}{before}"));
}

struct VolleyGame(Volley, [Handle; 2]);
impl Version for VolleyGame {
    fn write(file: &File) -> String {
        let mut text = volley_jump_lab::BUILT_IN
            .replace("jump_speed: Speed = 7.5mps", &format!("jump_speed: Speed = {:?}mps", file.jump))
            .replace("run_speed: Speed = 6mps", &format!("run_speed: Speed = {:?}mps", file.run))
            .replace("20mps2", &format!("{:?}mps2", file.gravity));
        for f in &file.fields {
            let was = f.was.as_ref().map(|w| format!("@renamed_from({w}) ")).unwrap_or_default();
            put(&mut text, "}\n\n@on(Update)", &format!("    {was}{}: f32 = {:?}\n", f.name, f.start));
            put(
                &mut text,
                "    if input.dash.pressed",
                &format!("    p.{0} += {1:?}\n    body.move(Vec3(0.0, 0.0, 1.0) * (0.001m * p.{0}))\n", f.name, f.step),
            );
        }
        if file.broken { text.replacen("fn update(", "fn update((", 1) } else { text }
    }
    fn new(file: &File) -> Self {
        let mut v = Volley::new(&Self::write(file), 60, 64).unwrap_or_else(|e| panic!("{e:?}\n{}", Self::write(file)));
        let players = [("Ada", 0), ("Bo", 1)].map(|(name, id)| v.spawn("Player", name, id).unwrap());
        v.set_own(players[1], "jump_speed", Some(7.5));
        VolleyGame(v, players)
    }
    fn load(&mut self, text: &str) -> Outcome {
        match self.0.reload(text) {
            Ok(()) => Outcome::Live,
            Err(why) if !why.task.is_empty() => Outcome::Waiting,
            Err(why) => Outcome::Refused(why.message),
        }
    }
    fn tick(&mut self, at: &[[f32; 3]; 2], x: f32, jump: bool, dash: bool) -> [[f32; 3]; 2] {
        let press = if jump { ffi::JUMP } else { 0 } | if dash { ffi::DASH } else { 0 };
        let inputs = [0, 1].map(|i| ffi::Input {
            object: self.1[i],
            move_x: x,
            move_y: 0.0,
            flags: press | if at[i][1] <= 0.0 { ffi::ON_GROUND } else { 0 },
        });
        let mut out = [[0.0; 3]; 2];
        for m in self.0.tick(&inputs).unwrap() {
            for (total, by) in out[m.host_id as usize].iter_mut().zip([m.dx, m.dy, m.dz]) {
                *total += by;
            }
        }
        out
    }
    fn messages(&mut self) -> Vec<String> {
        self.0.messages().into_iter().map(|m| m.text).collect()
    }
}

struct LuaGame(World, [usize; 2]);
impl Version for LuaGame {
    fn write(file: &File) -> String {
        let mut text = lua_jump_lab::BUILT_IN
            .replace("jump_speed = 7.5", &format!("jump_speed = {:?}", file.jump))
            .replace("run_speed = 6", &format!("run_speed = {:?}", file.run))
            .replace("gravity = 20", &format!("gravity = {:?}", file.gravity));
        for f in &file.fields {
            put(
                &mut text,
                "    self.last_on_ground = Stopwatch()\n",
                &format!("    self.{} = {:?}\n", f.name, f.start),
            );
            put(
                &mut text,
                "    if input.dash.pressed",
                &format!(
                    "    self.{0} = self.{0} + {1:?}\n    body:move(vec(0, 0, 0.001) * self.{0})\n",
                    f.name, f.step
                ),
            );
        }
        let renamed: String =
            file.fields.iter().filter_map(|f| Some(format!("{} = \"{}\", ", f.was.as_ref()?, f.name))).collect();
        text = text.replacen("\n})\n", &format!("\n}}, {{ renamed = {{ {renamed} }} }})\n"), 1);
        if file.broken { text.replacen("function Player:update(", "function Player:update((", 1) } else { text }
    }
    fn new(file: &File) -> Self {
        let mut w = World::new(&Self::write(file), 60).unwrap_or_else(|e| panic!("{e:?}\n{}", Self::write(file)));
        let players = ["Ada", "Bo"].map(|name| w.spawn("Player", name).unwrap());
        w.set_own(players[1], "jump_speed", Some(7.5));
        LuaGame(w, players)
    }
    fn load(&mut self, text: &str) -> Outcome {
        match self.0.load(text) {
            Reload::Live(_) => Outcome::Live,
            Reload::Waiting(_) => Outcome::Waiting,
            Reload::Refused(why) => Outcome::Refused(why.message),
        }
    }
    fn tick(&mut self, at: &[[f32; 3]; 2], x: f32, jump: bool, dash: bool) -> [[f32; 3]; 2] {
        for i in [0, 1] {
            self.0.sense(self.1[i], Sensed { position: at[i], on_ground: at[i][1] <= 0.0 });
        }
        self.0.step(x, 0.0, jump, dash).unwrap();
        self.1.map(|id| self.0.moved(id).unwrap())
    }
    fn messages(&mut self) -> Vec<String> {
        self.0.messages().into_iter().map(|m| m.1).collect()
    }
}

struct Dice(u64);
impl Dice {
    fn roll(&mut self, sides: u64) -> u64 {
        self.0 = self.0 * 48271 % 2147483647;
        self.0 / 7 % sides
    }
}

/// Plays with live edits, and returns how many went in at once, went in after waiting, and were refused as broken.
fn play<V: Version>(seed: u64, edits: u32) -> [u32; 3] {
    let mut dice = Dice(seed);
    let mut file = File { jump: 7.5, run: 6.0, gravity: 20.0, fields: vec![], broken: false };
    let mut game = V::new(&file);
    let mut made = 0; // fields so far, so that no name is ever used twice
    let (mut at, mut speed) = ([[0f32; 3]; 2], [0f32; 2]);
    let mut remembered: Vec<(String, f32)> = vec![];
    let mut dash: Option<u32> = None;
    let mut next: Option<File> = None;
    let mut counts = [0; 3];
    let mut since_edit = 0;
    while counts.iter().sum::<u32>() < edits {
        // edit
        since_edit += 1;
        let first_try = next.is_none() && since_edit > 1 && dice.roll(3) > 0;
        if first_try {
            let mut f = file.clone();
            f.fields.iter_mut().for_each(|f| f.was = None);
            let one = |f: &File, d: &mut Dice| d.roll(f.fields.len() as u64) as usize;
            match dice.roll(9) {
                0 => f.jump = 6.0 + dice.roll(9) as f32 * 0.5,
                1 => f.run = 4.0 + dice.roll(9) as f32 * 0.5,
                2 => f.gravity = 15.0 + dice.roll(20) as f32 * 0.5,
                3 | 4 if f.fields.len() < 6 => {
                    made += 1;
                    let (start, step) = (dice.roll(50) as f32, dice.roll(4) as f32);
                    f.fields.push(Field { name: format!("extra{made}"), start, step, was: None });
                }
                5 if !f.fields.is_empty() => {
                    let i = one(&f, &mut dice);
                    f.fields.remove(i);
                }
                6 if !f.fields.is_empty() => {
                    made += 1;
                    let i = one(&f, &mut dice);
                    let old = std::mem::replace(&mut f.fields[i].name, format!("extra{made}"));
                    f.fields[i].was = Some(old);
                }
                7 if !f.fields.is_empty() => {
                    let i = one(&f, &mut dice);
                    // a new starting value must not touch the players who are already here
                    (f.fields[i].step, f.fields[i].start) = (dice.roll(4) as f32, dice.roll(50) as f32);
                }
                8 => f.broken = true,
                _ => {}
            }
            next = Some(f);
        }
        if let Some(f) = next.take() {
            match game.load(&V::write(&f)) {
                Outcome::Live => {
                    assert!(!f.broken, "a broken file was accepted");
                    remembered = f
                        .fields
                        .iter()
                        .map(|new| {
                            let old = remembered.iter().find(|(n, _)| *n == new.name || Some(n) == new.was.as_ref());
                            (new.name.clone(), old.map(|o| o.1).unwrap_or(new.start))
                        })
                        .collect();
                    file = f;
                    counts[!first_try as usize] += 1;
                    since_edit = 0;
                }
                Outcome::Waiting => {
                    assert!(dash.is_some(), "nothing was running, but a save had to wait");
                    next = Some(f);
                }
                Outcome::Refused(why) => {
                    assert!(f.broken, "a good file was refused: {why}\n{}", V::write(&f));
                    counts[2] += 1;
                    since_edit = 0;
                }
            }
        }

        // play one tick
        let x = [-1.0, 0.0, 1.0][dice.roll(3) as usize];
        let start_dash = dash.is_none() && dice.roll(8) == 0;
        let x = if start_dash { 1.0 } else { x };
        let jump = at.iter().all(|p| p[1] <= 0.0) && dice.roll(4) == 0;
        let moves = game.tick(&at, x, jump, start_dash);

        // what should have happened
        if start_dash {
            dash = Some(0)
        }
        let mut z = 0.0;
        for (f, (_, value)) in file.fields.iter().zip(&mut remembered) {
            *value += f.step;
            z += *value * 0.001;
        }
        let ease = |k: u32| 1.0 - (1.0 - k as f32 / DASH_TICKS as f32).powi(2);
        let dashed = dash.map_or(0.0, |k| if k < DASH_TICKS { 0.9 * (ease(k + 1) - ease(k)) } else { 0.0 });
        // the task ends on the tick after its last step
        dash = dash.map(|k| k + 1).filter(|k| *k <= DASH_TICKS);
        for i in [0, 1] {
            let own_jump = if i == 0 { file.jump } else { 7.5 };
            if at[i][1] <= 0.0 {
                speed[i] = if jump { own_jump } else { 0.0 };
            }
            let y = speed[i] * DT - file.gravity * DT * DT * 0.5;
            speed[i] -= file.gravity * DT;
            let right = [x * file.run * DT + dashed, y, z];
            let off = (0..3).map(|c| (moves[i][c] - right[c]).abs()).fold(0.0, f32::max);
            assert!(off < 1e-4, "player {i} moved {:?}, not {right:?}\n{}", moves[i], V::write(&file));
            for c in [0, 1, 2] {
                at[i][c] += moves[i][c];
            }
            at[i][1] = at[i][1].max(0.0);
        }
        let messages = game.messages();
        assert!(messages.is_empty(), "{messages:?}");
    }
    counts
}

const EDITS: u32 = 10_000;

#[test]
fn volley_survives_ten_thousand_live_edits() {
    println!("Volley: at once, after waiting, refused as broken: {:?}", play::<VolleyGame>(11, EDITS));
}
#[test]
fn lua_survives_ten_thousand_live_edits() {
    println!("Lua: at once, after waiting, refused as broken: {:?}", play::<LuaGame>(11, EDITS));
}
