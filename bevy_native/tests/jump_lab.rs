//! The jump lab in Bevy with native Volley. The plugin is the one that the reference runtime has, file for file, and
//! these are its tests, with the code in the new form.
use lab::{Saved, testing::Game};
use volley_bevy_native::{BUILT_IN, JumpLabPlugin, ffi::Volley};

fn game(source: &str) -> Game {
    Game::new(60, source, |path| JumpLabPlugin { path })
}
fn replaced(from: &str, to: &str) -> String {
    assert_eq!(BUILT_IN.matches(from).count(), 1, "{from}");
    BUILT_IN.replace(from, to)
}

#[test]
fn jump_and_dash_do_not_depend_on_the_tick_rate() {
    for hz in [30, 50, 60, 120, 144, 240] {
        let mut g = Game::new(hz, BUILT_IN, |path| JumpLabPlugin { path });
        let top = g.jump().0;
        assert!((top - 1.40625).abs() < 0.003, "jumped {top} at {hz} Hz");
        g.press(1.0, false, true);
        g.wait(hz);
        let dashed = g.at(g.ada).x - 6.0 / hz as f32;
        assert!((dashed - 0.9).abs() < 1e-3, "dashed {dashed} at {hz} Hz");
    }
}

#[test]
fn a_new_default_reaches_ada_in_play_but_not_bo() {
    let mut g = game(BUILT_IN);
    let (ada, bo) = g.jump();
    assert!((ada - 1.406).abs() < 0.003 && ada == bo, "{ada} {bo}");
    g.save(&replaced("7.5m/s", "9m/s"));
    g.wait(3);
    assert!(
        matches!(&g.saved()[..], [Saved::Live { ms, changes }] if *ms < 5000.0 && changes.len() == 1 && changes[0].name == "jump_speed" && changes[0].to == 9.0)
    );
    let (ada, bo) = g.jump();
    assert!((ada - 2.025).abs() < 0.003 && (bo - 1.406).abs() < 0.003, "{ada} {bo}");
}

#[test]
fn a_broken_save_changes_nothing() {
    let mut g = game(BUILT_IN);
    let wrong = replaced("body.velocity.y = jump_speed", "body.velocity.y = coyote_time");
    let line = wrong.lines().position(|l| l.contains("body.velocity.y")).unwrap() as u32 + 1;
    g.save(&wrong);
    g.wait(5);
    match &g.saved()[..] {
        [Saved::Refused { line: at, message, .. }] => {
            assert_eq!((*at, &message[..]), (line, "body.velocity.y needs a speed, but this is a time"))
        }
        _ => panic!(),
    }
    assert!((g.jump().0 - 1.406).abs() < 0.003);
}

#[test]
fn a_save_that_breaks_a_running_dash_waits_for_it() {
    let mut g = game(BUILT_IN);
    let without_setting = replaced("7.5m/s", "9m/s")
        .replace("        dash_distance = 0.9m\n", "")
        .replace("direction * dash_distance", "direction * 0.9m");
    g.save(&without_setting);
    g.press(1.0, false, true); // the dash starts before the save is picked up
    g.wait(31);
    assert!(
        matches!(&g.saved()[..], [Saved::Waiting(why), Saved::Live { .. }] if why.contains("dash") && why.contains("Player.dash_distance") && why.contains("Ada"))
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
    let mut g = game("object oops {");
    g.wait(3);
    assert!(matches!(&g.saved()[..], [Saved::Refused { .. }]));
    assert!((g.jump().0 - 1.406).abs() < 0.003);
}
