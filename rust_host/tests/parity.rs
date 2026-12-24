//! The Volley and Rust versions must behave the same. Every check here plays both.
use lab::{Body, Saved, testing::Game};
use rust_jump_lab::RustPlugin;
use volley_jump_lab::VolleyPlugin;

const VOLLEY: &str = volley_jump_lab::BUILT_IN;
const RUST: &str = rust_jump_lab::BUILT_IN;

fn volley(hz: u32) -> Game {
    Game::new(hz, VOLLEY, |path| VolleyPlugin { path })
}
fn rust(hz: u32) -> Game {
    Game::new(hz, RUST, |path| RustPlugin { path })
}
fn both(hz: u32) -> [(&'static str, Game); 2] {
    [("Volley", volley(hz)), ("Rust", rust(hz))]
}

/// Both games get the same random controls. Positions must stay within a tenth of a millimetre on every tick.
#[test]
fn random_play_matches_tick_for_tick() {
    for (seed, hz) in [(1u64, 60), (2, 60), (3, 50), (4, 120), (5, 144)] {
        let (mut v, mut r, mut n) = (volley(hz), rust(hz), seed);
        let mut furthest = 0f32;
        for tick in 0..6000 {
            n = n * 48271 % 2147483647;
            let (x, jump, dash) = ([-1.0, 0.0, 0.0, 1.0, 0.5, -0.25][(n % 6) as usize], n % 23 == 0, n % 31 == 0);
            v.press(x, jump, dash);
            r.press(x, jump, dash);
            for (who, a, b) in [("Ada", v.at(v.ada), r.at(r.ada)), ("Bo", v.at(v.bo), r.at(r.bo))] {
                furthest = furthest.max(a.distance(b));
                assert!(
                    a.distance(b) < 1e-3 && (a.y - b.y).abs() < 1e-4,
                    "{who} at tick {tick}, {hz} Hz, seed {seed}: Volley {a}, Rust {b}"
                );
            }
        }
        println!("{hz} Hz, seed {seed}: furthest apart {:.6} m", furthest);
    }
}

#[test]
fn jump_and_dash_do_not_depend_on_the_tick_rate() {
    for hz in [30, 50, 60, 120, 144, 240] {
        for (name, mut g) in both(hz) {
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
    for (name, mut g) in both(60) {
        let (ada, bo) = g.jump();
        assert!((ada - 1.406).abs() < 0.003 && ada == bo, "{name}: {ada} {bo}");
        g.press(1.0, false, false);
        let before = g.at(g.ada);
        let text = if name == "Volley" {
            VOLLEY.replace("jump_speed: Speed = 7.5mps", "jump_speed: Speed = 9mps")
        } else {
            RUST.replace("jump_speed: 7.5", "jump_speed: 9.0")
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
    for (name, mut g) in both(60) {
        g.save(&if name == "Volley" { VOLLEY.replace("7.5mps", "fast") } else { RUST.replace("7.5", "fast") });
        g.wait(5);
        assert!(matches!(&g.saved()[..], [Saved::Refused { line, .. }] if *line > 0), "{name}");
        assert!((g.jump().0 - 1.406).abs() < 0.003, "{name}");
    }
}

#[test]
fn one_press_is_one_dash_even_when_ticks_share_a_frame() {
    for (name, mut g) in both(60) {
        g.ticks_per_frame(4);
        g.press(1.0, false, true);
        g.wait(12);
        let dashed = g.at(g.ada).x - 4.0 * 0.1;
        assert!((dashed - 0.9).abs() < 1e-3, "{name}: {dashed}");
    }
}

#[test]
fn removing_a_player_mid_dash_is_safe() {
    for (name, mut g) in both(60) {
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
#[test]
fn late_jumps_get_the_full_allowance_at_every_tick_rate() {
    for (hz, right) in [(30, 3), (50, 5), (60, 6), (120, 12), (144, 14), (240, 24)] {
        assert_eq!(
            (late_jump_ticks(volley, hz), late_jump_ticks(rust, hz)),
            (right, right),
            "Volley and Rust at {hz} Hz"
        );
    }
}
