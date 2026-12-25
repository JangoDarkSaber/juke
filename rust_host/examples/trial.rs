//! cargo trial <volley|rust|lua> <task number>
//! Plays the tester's version without a window and says what works and what does not.
//! With --live at the end, Volley and Lua start from the original game and take in the tester's file while it runs.
use bevy::prelude::Plugin;
use lab::{Saved, testing::Game};
use std::{
    fs,
    path::{Path, PathBuf},
    process::ExitCode,
};

const TICK: f32 = 1.0 / 60.0;
const RUN: f32 = 6.0 * TICK;
const DASH: f32 = 0.9;

struct Check<'a> {
    new: &'a dyn Fn() -> Game,
    failed: u32,
}
impl Check<'_> {
    fn expect(&mut self, what: &str, ok: bool, saw: impl std::fmt::Display) {
        println!(
            "{} {what}{}",
            if ok { "  ok   " } else { "  FAIL " },
            if ok { String::new() } else { format!(" (saw {saw})") }
        );
        self.failed += !ok as u32;
    }
    fn game(&self) -> Game {
        let mut g = (self.new)();
        g.wait(2);
        g
    }
    /// Changes must not break what already worked.
    fn still_works(&mut self) {
        let mut g = self.game();
        let top = ada_top(&mut g, 60, |i| (0.0, i == 0, false));
        self.expect("An ordinary jump still reaches 1.41 m", close(top, 1.406, 0.01), top);
        g.wait(120);
        let d = moved(&mut g, 30, |i| ((i == 0) as u8 as f32, false, i == 0)) - RUN;
        self.expect("A dash still covers 0.90 m", close(d, DASH, 0.01), d);
    }
}
fn close(a: f32, b: f32, by: f32) -> bool {
    (a - b).abs() <= by
}
/// How far Ada travels sideways while the script plays.
fn moved(g: &mut Game, ticks: u32, script: impl Fn(u32) -> (f32, bool, bool)) -> f32 {
    let from = g.at(g.ada).x;
    for i in 0..ticks {
        let (x, j, d) = script(i);
        g.press(x, j, d)
    }
    g.at(g.ada).x - from
}
fn ada_top(g: &mut Game, ticks: u32, script: impl Fn(u32) -> (f32, bool, bool)) -> f32 {
    let mut top = 0f32;
    for i in 0..ticks {
        let (x, j, d) = script(i);
        g.press(x, j, d);
        top = top.max(g.at(g.ada).y)
    }
    top
}

fn check(task: u32, c: &mut Check) {
    match task {
        1 => {
            let (ada, bo) = c.game().jump();
            c.expect("Ada reaches the star at 1.80 m", ada >= 1.8, ada);
            c.expect("Bo still jumps 1.41 m", close(bo, 1.406, 0.01), bo);
        }
        2 => {
            c.still_works();
            let mut g = c.game();
            let top = ada_top(&mut g, 150, |i| (0.0, i == 0 || i == 20, false));
            c.expect("A second press in the air jumps again, to about 2.8 m", close(top, 2.8, 0.15), top);
            let mut g = c.game();
            let top = ada_top(&mut g, 200, |i| (0.0, i == 0 || i == 20 || i == 40, false));
            c.expect("A third press in the air does nothing", close(top, 2.8, 0.15), top);
            g.wait(60);
            let top = ada_top(&mut g, 150, |i| (0.0, i == 0 || i == 20, false));
            c.expect("Landing gives the extra jump back", close(top, 2.8, 0.15), top);
        }
        3 => {
            c.still_works();
            let mut g = c.game();
            let d = moved(&mut g, 55, |i| ((i == 0 || i == 20) as u8 as f32, false, i == 0 || i == 20)) - 2.0 * RUN;
            c.expect("A second dash after 0.33 s does nothing", close(d, DASH, 0.02), d);
            let mut g = c.game();
            let d = moved(&mut g, 100, |i| ((i == 0 || i == 66) as u8 as f32, false, i == 0 || i == 66)) - 2.0 * RUN;
            c.expect("A second dash after 1.1 s works", close(d, 2.0 * DASH, 0.02), d);
            let mut g = c.game();
            let d = moved(&mut g, 100, |i| {
                ((i == 0 || i == 40 || i == 66) as u8 as f32, false, i == 0 || i == 40 || i == 66)
            }) - 3.0 * RUN;
            c.expect("A refused press does not restart the wait", close(d, 2.0 * DASH, 0.02), d);
        }
        4 => {
            // a normal jump lands after 0.75 s, on tick 45
            let mut g = c.game();
            let d = moved(&mut g, 60, |i| ((i == 41) as u8 as f32, i == 0, i == 41)) - RUN;
            c.expect("Landing stops a dash that is under way", d > 0.2 && d < 0.75, d);
            let mut g = c.game();
            g.press(0.0, true, false);
            while g.at(g.ada).y > 0.0 {
                g.press(0.0, false, false)
            }
            g.press(0.0, false, false);
            let d = moved(&mut g, 24, |i| (1.0, false, i == 5));
            c.expect("No running or dashing for the next 0.4 s", d < 2.0 * RUN, d);
            let top = ada_top(&mut g, 2, |_| (0.0, true, false));
            c.expect("No jumping either", top == 0.0, top);
            g.wait(12);
            let d = moved(&mut g, 30, |_| (1.0, false, false));
            c.expect("Running works again after 0.5 s", close(d, 30.0 * RUN, 2.0 * RUN), d);
            let mut g = c.game();
            let d = moved(&mut g, 30, |i| ((i == 0) as u8 as f32, false, i == 0)) - RUN;
            c.expect("A dash on the ground still covers 0.90 m", close(d, DASH, 0.01), d);
        }
        5 => {
            c.still_works();
            let dash = |g: &mut Game| {
                g.press(1.0, false, true);
                g.wait(11)
            };
            let speed = |g: &mut Game| moved(g, 6, |_| (1.0, false, false)) / 6.0 / TICK;
            let mut g = c.game();
            dash(&mut g);
            let v = speed(&mut g);
            c.expect("Running is 9 m/s just after a dash", close(v, 9.0, 0.1), v);
            g.wait(84);
            let v = speed(&mut g);
            c.expect("Still 9 m/s after 1.5 s", close(v, 9.0, 0.1), v);
            g.wait(40);
            let v = speed(&mut g);
            c.expect("Back to 6 m/s after 2.3 s", close(v, 6.0, 0.1), v);
            let mut g = c.game();
            dash(&mut g);
            g.wait(78);
            dash(&mut g);
            g.wait(84);
            let v = speed(&mut g);
            c.expect("Dashing again starts the two seconds over", close(v, 9.0, 0.1), v);
            g.wait(60);
            let v = speed(&mut g);
            c.expect("And it still ends", close(v, 6.0, 0.1), v);
        }
        6 => {
            c.still_works();
            let press =
                |n: u32| move |i: u32| ((i % 20 == 0 && i / 20 < n) as u8 as f32, false, i % 20 == 0 && i / 20 < n);
            let mut g = c.game();
            let d = moved(&mut g, 60, press(3)) - 3.0 * RUN;
            c.expect("Three dashes work", close(d, 3.0 * DASH, 0.03), d);
            let d = moved(&mut g, 40, press(2)) - 2.0 * RUN;
            c.expect("The fourth and fifth do nothing", close(d, 0.0, 0.03), d);
            g.press(0.0, true, false);
            g.wait(60);
            let d = moved(&mut g, 80, press(4)) - 4.0 * RUN;
            c.expect("Jumping gives three more", close(d, 3.0 * DASH, 0.03), d);
        }
        _ => {
            c.still_works();
            let mut g = c.game();
            let (ada, bo) = g.jump();
            c.expect(
                "Ada and Bo both jump 1.41 m",
                close(ada, 1.406, 0.01) && close(bo, 1.406, 0.01),
                format!("{ada} and {bo}"),
            );
        }
    }
}

fn start<P: Plugin>(original: &str, text: &str, live: bool, gameplay: impl FnOnce(PathBuf) -> P) -> Game {
    let mut g = Game::new(60, if live { original } else { text }, gameplay);
    if live && original != text {
        g.wait(10);
        g.save(text);
        while g.saved_so_far() == 0 {
            g.wait(1)
        }
    }
    g
}

fn main() -> ExitCode {
    let (flags, args): (Vec<_>, Vec<_>) = std::env::args().skip(1).partition(|a| a.starts_with("--"));
    let live = flags.iter().any(|f| f == "--live");
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let (Some(version), Some(task)) =
        (args.first(), args.get(1).and_then(|t| t.parse().ok()).filter(|t| (1..=7).contains(t)))
    else {
        eprintln!("Use: cargo trial <volley|rust|lua> <1 to 7>");
        return ExitCode::from(2);
    };
    let new: Box<dyn Fn() -> Game> = match version.as_str() {
        "volley" => {
            let file = args.get(2).map(Into::into).unwrap_or(root.join("game/player.vol"));
            let text = fs::read_to_string(&file).expect("could not read the game file");
            Box::new(move || {
                start(volley_jump_lab::BUILT_IN, &text, live, |path| volley_jump_lab::VolleyPlugin { path })
            })
        }
        "rust" => {
            let text = fs::read_to_string(root.join("game/player.ron")).expect("could not read game/player.ron");
            Box::new(move || Game::new(60, &text, |path| rust_jump_lab::RustPlugin { path }))
        }
        "lua" => {
            let file = args.get(2).map(Into::into).unwrap_or(root.join("game/player.lua"));
            let text = fs::read_to_string(&file).expect("could not read the game file");
            Box::new(move || start(lua_jump_lab::BUILT_IN, &text, live, |path| lua_jump_lab::LuaPlugin { path }))
        }
        _ => {
            eprintln!("The version is volley, rust or lua");
            return ExitCode::from(2);
        }
    };
    // a file the game refused would otherwise be checked as the built-in version
    let mut g = new();
    g.wait(3);
    if let Some(Saved::Refused { line, message, .. }) = g.saved().into_iter().next() {
        println!("  FAIL  The game does not accept this file. Line {line}: {message}");
        return ExitCode::FAILURE;
    }
    drop(g);
    let mut c = Check { new: &new, failed: 0 };
    check(task, &mut c);
    if c.failed == 0 {
        println!("Task {task} is done.");
        ExitCode::SUCCESS
    } else {
        println!("Task {task} is not done yet.");
        ExitCode::FAILURE
    }
}
