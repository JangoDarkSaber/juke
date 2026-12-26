//! The jump lab in Bevy: saving while it runs, and what happens when something is wrong.
use lab::{Saved, testing::Game};
use volley_jump_lab::{BUILT_IN, VolleyPlugin, ffi::Volley};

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
