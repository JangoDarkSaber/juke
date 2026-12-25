//! The Volley, Rust and Lua versions must behave the same. Every check here plays all three.
use lab::{Body, Saved, testing::Game};
use lua_jump_lab::LuaPlugin;
use rust_jump_lab::RustPlugin;
use volley_jump_lab::VolleyPlugin;

const VOLLEY: &str = volley_jump_lab::BUILT_IN;
/// The same player, written before Volley had a library.
const LONG_VOLLEY: &str = include_str!("../../browser/player.vol");
const RUST: &str = rust_jump_lab::BUILT_IN;
const LUA: &str = lua_jump_lab::BUILT_IN;

fn volley(hz: u32) -> Game {
    Game::new(hz, VOLLEY, |path| VolleyPlugin { path })
}
fn rust(hz: u32) -> Game {
    Game::new(hz, RUST, |path| RustPlugin { path })
}
fn lua(hz: u32) -> Game {
    Game::new(hz, LUA, |path| LuaPlugin { path })
}
fn all(hz: u32) -> [(&'static str, Game); 3] {
    [("Volley", volley(hz)), ("Rust", rust(hz)), ("Lua", lua(hz))]
}

/// All games get the same random controls. Positions must stay within a tenth of a millimetre on every tick.
///
/// Gravity is 19 here because at 20 a jump lasts exactly 45 ticks. Rounding then decides which tick it lands on,
/// and Lua, which counts with more digits than the other two, can land one tick later.
#[test]
fn random_play_matches_tick_for_tick() {
    let game = |hz, name| match name {
        "Volley" => Game::new(hz, &VOLLEY.replace("20mps2", "19mps2"), |path| VolleyPlugin { path }),
        "Rust" => Game::new(hz, &RUST.replace("20.0", "19.0"), |path| RustPlugin { path }),
        _ => Game::new(hz, &LUA.replace("gravity = 20", "gravity = 19"), |path| LuaPlugin { path }),
    };
    for (seed, hz) in [(1u64, 60), (2, 60), (3, 50), (4, 120), (5, 144)] {
        for name in ["Rust", "Lua"] {
            let (mut v, mut g, mut n, mut furthest) = (game(hz, "Volley"), game(hz, name), seed, 0f32);
            for tick in 0..6000 {
                n = n * 48271 % 2147483647;
                let (x, jump, dash) = ([-1.0, 0.0, 0.0, 1.0, 0.5, -0.25][(n % 6) as usize], n % 23 == 0, n % 31 == 0);
                v.press(x, jump, dash);
                g.press(x, jump, dash);
                for (who, a, b) in [("Ada", v.at(v.ada), g.at(g.ada)), ("Bo", v.at(v.bo), g.at(g.bo))] {
                    furthest = furthest.max(a.distance(b));
                    assert!(
                        a.distance(b) < 1e-3 && (a.y - b.y).abs() < 1e-4,
                        "{who} at tick {tick}, {hz} Hz, seed {seed}: Volley {a}, {name} {b}"
                    );
                }
            }
            println!("{hz} Hz, seed {seed}: {name} at most {furthest:.6} m from Volley");
        }
    }
}

/// The library must do exactly what the longer code did. Not almost: every bit of every position.
#[test]
fn the_library_changes_nothing_about_how_volley_plays() {
    let long = LONG_VOLLEY.replace("speed * duration * 0.5", "0.9m"); // which is not quite 0.9 when worked out
    for (seed, hz) in [(6u64, 60), (7, 30), (8, 50), (9, 144), (10, 240)] {
        let (mut a, mut b, mut n) = (volley(hz), Game::new(hz, &long, |path| VolleyPlugin { path }), seed);
        for tick in 0..4000 {
            n = n * 48271 % 2147483647;
            let (x, jump, dash) = ([-1.0, 0.0, 0.0, 1.0, 0.5, -0.25][(n % 6) as usize], n % 23 == 0, n % 31 == 0);
            a.press(x, jump, dash);
            b.press(x, jump, dash);
            assert_eq!((a.at(a.ada), a.at(a.bo)), (b.at(b.ada), b.at(b.bo)), "tick {tick}, {hz} Hz");
        }
    }
}

#[test]
fn jump_and_dash_do_not_depend_on_the_tick_rate() {
    for hz in [30, 50, 60, 120, 144, 240] {
        for (name, mut g) in all(hz) {
            let top = g.jump().0;
            assert!((top - 1.40625).abs() < 0.003, "{name}: jumped {top} at {hz} Hz");
            g.press(1.0, false, true);
            g.wait(hz);
            let dashed = g.at(g.ada).x - 6.0 / hz as f32;
            assert!((dashed - 0.9).abs() < 1e-3, "{name}: dashed {dashed} at {hz} Hz");
        }
    }
}

#[test]
fn a_new_default_reaches_ada_in_play_but_not_bo() {
    for (name, mut g) in all(60) {
        let (ada, bo) = g.jump();
        assert!((ada - 1.406).abs() < 0.003 && ada == bo, "{name}: {ada} {bo}");
        g.press(1.0, false, false);
        let before = g.at(g.ada);
        let text = match name {
            "Volley" => VOLLEY.replace("jump_speed: Speed = 7.5mps", "jump_speed: Speed = 9mps"),
            "Rust" => RUST.replace("jump_speed: 7.5", "jump_speed: 9.0"),
            _ => LUA.replace("jump_speed = 7.5", "jump_speed = 9"),
        };
        g.save(&text);
        g.wait(3);
        assert!(
            matches!(&g.saved()[..], [Saved::Live { ms, changes }] if *ms < 1000.0 && changes.len() == 1 && changes[0].name == "jump_speed" && changes[0].to == 9.0),
            "{name}"
        );
        assert_eq!(g.at(g.ada), before, "{name}: the player moved");
        let (ada, bo) = g.jump();
        assert!((ada - 2.025).abs() < 0.003 && (bo - 1.406).abs() < 0.003, "{name}: {ada} {bo}");
    }
}

#[test]
fn a_broken_save_changes_nothing() {
    for (name, mut g) in all(60) {
        g.save(&match name {
            "Volley" => VOLLEY.replace("7.5mps", "fast"),
            "Rust" => RUST.replace("7.5", "fast"),
            _ => LUA.replace("7.5", "fast"),
        });
        g.wait(5);
        assert!(matches!(&g.saved()[..], [Saved::Refused { line, .. }] if *line > 0), "{name}");
        assert!((g.jump().0 - 1.406).abs() < 0.003, "{name}");
    }
}

#[test]
fn one_press_is_one_dash_even_when_ticks_share_a_frame() {
    for (name, mut g) in all(60) {
        g.ticks_per_frame(4);
        g.press(1.0, false, true);
        g.wait(12);
        let dashed = g.at(g.ada).x - 4.0 * 0.1;
        assert!((dashed - 0.9).abs() < 1e-3, "{name}: {dashed}");
    }
}

#[test]
fn removing_a_player_mid_dash_is_safe() {
    for (name, mut g) in all(60) {
        g.press(1.0, false, true);
        let ada = g.ada;
        g.app.world_mut().despawn(ada);
        g.wait(30);
        assert!(g.at(g.bo).x > 0.9, "{name}: Bo should finish his dash");
    }
}

/// Ticks after walking off a ledge during which a jump still works.
fn late_jump_ticks(new: fn(u32) -> Game, hz: u32) -> u32 {
    (1..)
        .find(|late| {
            let mut g = new(hz);
            g.wait(2);
            let ada = g.ada;
            let mut e = g.app.world_mut().entity_mut(ada);
            let mut body = e.get_mut::<Body>().unwrap();
            (body.pos.y, body.grounded) = (50.0, false);
            g.wait(late - 1);
            let before = g.at(ada).y;
            g.press(0.0, true, false);
            g.at(ada).y < before
        })
        .unwrap()
        - 1
}

/// Adding up decimal or rounded times used to cost the player the last tick: Volley at 30 and 240 Hz, Rust at 60 and 240 Hz.
/// The Lua library counts whole ticks instead.
#[test]
fn late_jumps_get_the_full_allowance_at_every_tick_rate() {
    for (hz, right) in [(30, 3), (50, 5), (60, 6), (120, 12), (144, 14), (240, 24)] {
        assert_eq!(
            [late_jump_ticks(volley, hz), late_jump_ticks(rust, hz), late_jump_ticks(lua, hz)],
            [right; 3],
            "Volley, Rust and Lua at {hz} Hz"
        );
    }
}
