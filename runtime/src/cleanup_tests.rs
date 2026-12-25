//! Experiment: can a library tidy up and cancel, without changing the language? See docs/experiments/cleanup.md.
//! A guard stuns a player for a while. The same effect is written in three ways, and ended in every way there is.
use crate::vm::{Handle, Val, World};
use std::{collections::VecDeque, rc::Rc};

const GAME: &str = r#"play module test
struct Guard {
    body: Handle<CharacterBody>
    eyes_glow: Flag
}
struct Player {
    body: Handle<CharacterBody>
    by_hand: bool = false
    with_code: bool = false
    with_flag: Flag
}
async fn stun(guard_handle: Handle<Guard>, player_handle: Handle<Player>) {
    var guard = guard_handle.get() else { return }
    var player = player_handle.get() else { return }
    guard.eyes_glow.hold()

    player.by_hand = true
    player.with_code = true
    on_stop(wake(player_handle))
    player.with_flag.hold()
    await sleep(STUN_TIME)

    var later_player = player_handle.get() else { return }
    later_player.by_hand = false
}
async fn wake(player_handle: Handle<Player>) {
    var player = player_handle.get() else { return }
    player.with_code = false
}
async fn broken_stun(guard_handle: Handle<Guard>, player_handle: Handle<Player>) {
    var player = player_handle.get() else { return }
    player.by_hand = true
    player.with_code = true
    on_stop(wake(player_handle))
    player.with_flag.hold()
    await sleep(STUN_TIME)
    await sleep(STUN_TIME * 100000000.0)
}
async fn something_else(guard_handle: Handle<Guard>, player_handle: Handle<Player>) {
    await sleep(0.1s)
}
"#;
fn game(stun_time: &str) -> String {
    GAME.replace("STUN_TIME", stun_time)
}
fn world(source: &str) -> World {
    World::new(source, 60, 4096).unwrap_or_else(|e| panic!("line {}: {}", e.at.line, e.message))
}
fn refused(source: &str) -> String {
    World::new(source, 60, 16).err().expect("refused").message
}
fn action(
    w: &World,
    name: &str,
    given: &[Handle],
) -> Rc<(Rc<crate::compile::Fun>, Rc<crate::compile::Prog>, Vec<Val>)> {
    Rc::new((w.prog.fns[name].clone(), w.prog.clone(), given.iter().map(|h| Val::Handle(*h)).collect()))
}
fn run(w: &mut World, ticks: u32) {
    for _ in 0..ticks {
        assert!(w.tick(std::iter::empty()));
    }
}
/// What the three ways say about a player: by hand, with cleanup code, with a flag.
fn stunned(w: &World, player: Handle) -> [bool; 3] {
    let bool_of = |n| matches!(w.value(player, n), Some(Val::Bool(true)));
    [bool_of("by_hand"), bool_of("with_code"), w.is_on(player, "with_flag")]
}
fn endings(w: &mut World) -> Vec<String> {
    std::mem::take(&mut w.endings).into_iter().map(|m| m.text).collect()
}

struct Scene {
    w: World,
    guard: Handle,
    other: Handle,
    ada: Handle,
}
/// Half a second into a stun that lasts one second.
fn scene(how: &str) -> Scene {
    let mut w = world(&game("1s"));
    let guard = w.spawn("Guard", "Guard", 0).unwrap();
    let other = w.spawn("Guard", "Second guard", 1).unwrap();
    let ada = w.spawn("Player", "Ada", 2).unwrap();
    let stun = action(&w, how, &[guard, ada]);
    w.start_tied(guard, &"stun".into(), &stun);
    run(&mut w, 30);
    assert_eq!(stunned(&w, ada), [true; 3]);
    Scene { w, guard, other, ada }
}

#[test]
fn every_way_to_end() {
    let mut s = scene("stun");
    run(&mut s.w, 31);
    assert_eq!(stunned(&s.w, s.ada), [false; 3], "it finished");
    assert!(endings(&mut s.w).is_empty(), "finishing needs no explanation");

    let mut s = scene("stun");
    s.w.stop(s.guard, &"stun".into());
    assert_eq!(stunned(&s.w, s.ada), [true, false, false], "it was told to stop");
    assert_eq!(endings(&mut s.w), ["stun on Guard stopped: it was told to"]);

    let mut s = scene("stun");
    let next = action(&s.w, "something_else", &[s.guard, s.ada]);
    s.w.start_tied(s.guard, &"stun".into(), &next);
    assert_eq!(stunned(&s.w, s.ada), [true, false, false], "something else took its place");
    assert_eq!(endings(&mut s.w), ["stun on Guard stopped: it was started again"]);

    let mut s = scene("stun");
    assert!(s.w.despawn(s.guard));
    assert_eq!(stunned(&s.w, s.ada), [true, false, false], "the guard was destroyed");
    assert_eq!(endings(&mut s.w), ["stun on Guard stopped: Guard is gone"]);

    let mut s = scene("broken_stun");
    run(&mut s.w, 31);
    assert_eq!(stunned(&s.w, s.ada), [true, false, false], "an error ended it");
    assert!(s.w.messages.back().unwrap().text.contains("too long"));

    let mut s = scene("stun");
    assert!(s.w.is_on(s.guard, "eyes_glow"));
    assert!(s.w.despawn(s.ada));
    assert!(!s.w.is_on(s.guard, "eyes_glow"), "the player left");
    assert_eq!(endings(&mut s.w), ["stun on Guard stopped: Ada is gone"]);
}

#[test]
fn starting_over_keeps_it_on_and_starts_the_time_again() {
    let mut s = scene("stun");
    let again = action(&s.w, "stun", &[s.guard, s.ada]);
    s.w.start_tied(s.guard, &"stun".into(), &again);
    run(&mut s.w, 59);
    assert_eq!(stunned(&s.w, s.ada), [true; 3]);
    run(&mut s.w, 2);
    assert_eq!(stunned(&s.w, s.ada), [false; 3]);
}

/// Cleanup code switches the effect off although the second guard still needs it. A flag counts who holds it.
#[test]
fn two_functions_with_the_same_effect() {
    let mut s = scene("stun");
    let second = action(&s.w, "stun", &[s.other, s.ada]);
    s.w.start_tied(s.other, &"stun".into(), &second);
    run(&mut s.w, 35);
    assert_eq!(stunned(&s.w, s.ada), [false, false, true]);
    run(&mut s.w, 30);
    assert_eq!(stunned(&s.w, s.ada), [false; 3]);
}

/// The price of stopping by itself: work that should have been finished is left half done.
#[test]
fn a_door_that_is_given_the_player_stays_open_when_the_player_leaves() {
    let source = r#"play module test
struct Door {
    body: Handle<CharacterBody>
    is_open: bool = false
}
struct Player { body: Handle<CharacterBody> }
async fn open_for(door_handle: Handle<Door>, player_handle: Handle<Player>) {
    var door = door_handle.get() else { return }
    door.is_open = true
    await sleep(1s)
    var later_door = door_handle.get() else { return }
    later_door.is_open = false
}
"#;
    for (tied, stays_open) in [(true, true), (false, false)] {
        let mut w = world(source);
        let door = w.spawn("Door", "Door", 0).unwrap();
        let ada = w.spawn("Player", "Ada", 1).unwrap();
        let open = action(&w, "open_for", &[door, ada]);
        if tied {
            w.start_tied(door, &"open".into(), &open)
        } else {
            assert!(w.start(door, Some("open".into()), &open))
        }
        run(&mut w, 10);
        w.despawn(ada);
        run(&mut w, 100);
        assert_eq!(matches!(w.value(door, "is_open"), Some(Val::Bool(true))), stays_open);
        assert_eq!(endings(&mut w).len(), tied as usize, "the library says why it stopped");
    }
}

#[test]
fn cleanup_code_needs_rules_of_its_own() {
    let bad = |body: &str, more: &str| {
        refused(&format!(
            "play module test\nstruct Guard {{\n body: Handle<CharacterBody>\n glow: Flag\n}}\n{more}\nasync fn a(me: Handle<Guard>) {{\n{body}\n}}\n"
        ))
    };
    assert_eq!(
        bad("on_stop(slow(me))", "async fn slow(me: Handle<Guard>) {\n if true { await sleep(1s) }\n}"),
        "slow waits, so it cannot be used to tidy up"
    );
    let outside = "struct P {\n body: Handle<CharacterBody>\n f: Flag\n}\n@on(Update)\nfn u(me: Handle<P>, input: Input, dt: Seconds) {\n var p = me.get() else { return }\n p.f.hold()\n}";
    assert_eq!(
        bad("await sleep(1s)", outside),
        "hold lasts until the function ends, so it only works inside an async fn"
    );

    // Cleanup that starts the same thing again would never end, so it may not start anything
    let mut w = world(
        r#"play module test
struct Guard {
    body: Handle<CharacterBody>
    rounds: f32 = 0.0
}
async fn patrol(me: Handle<Guard>) {
    var guard = me.get() else { return }
    guard.rounds += 1.0
    on_stop(again(me))
    await sleep(1s)
}
async fn again(me: Handle<Guard>) {
    me.start("patrol", patrol(me))
}
"#,
    );
    let guard = w.spawn("Guard", "Guard", 0).unwrap();
    for _ in 0..5 {
        let patrol = action(&w, "patrol", &[guard]);
        w.start_tied(guard, &"patrol".into(), &patrol);
        run(&mut w, 1);
        assert_eq!(w.live_tasks(), 1);
    }
    assert_eq!(w.messages.len(), 4);
    assert_eq!(w.messages[0].text, "patrol did not start: code that tidies up cannot start anything");
}

#[test]
fn an_effect_lasts_through_a_live_edit() {
    let mut s = scene("stun");
    s.w.reload(&game("0.2s")).unwrap_or_else(|r| panic!("{}", r.message));
    assert_eq!(stunned(&s.w, s.ada), [true; 3], "the stun that is running keeps its old time");
    run(&mut s.w, 31);
    assert_eq!(stunned(&s.w, s.ada), [false; 3]);
    let mut s = scene("stun");
    let without = game("1s").replace("    with_flag: Flag\n", "").replace("    player.with_flag.hold()\n", "");
    let why = s.w.reload(&without).expect_err("still used").message;
    assert!(why.contains("Player.with_flag is still used by"), "{why}");
}

// Random games against a small model that knows only one rule: an effect is on while a function that wants it is running.

struct Rng(u64);
impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % n
    }
}
#[derive(Clone, Copy)]
struct Running {
    guard: Handle,
    key: usize,
    player: Handle,
    tied: bool,
    breaks: bool,
    lasts: u64,
    /// None until its first line has run.
    ends: Option<u64>,
}

#[test]
fn random_games() {
    let events = std::env::var("EVENTS").ok().and_then(|n| n.parse().ok()).unwrap_or(200_000);
    let keys = ["left", "right"];
    let times = [("0.2s", 12u64), ("0.5s", 30)];
    let (mut wrong, mut checks) = ([0u64; 3], 0u64);
    let mut r = Rng(0x5eed_cafe_f00d_0001);
    let mut left = events;
    while left > 0 {
        let mut version = 0;
        let mut w = world(&game(times[version].0));
        let mut guards: Vec<_> = (0..3).map(|i| w.spawn("Guard", "Guard", i).unwrap()).collect();
        let mut players: Vec<_> = (0..2).map(|i| w.spawn("Player", "Player", i).unwrap()).collect();
        let mut model: VecDeque<Running> = VecDeque::new();
        for _ in 0..500 {
            left -= 1;
            let early = match r.below(20) {
                0..5 => {
                    let (guard, key, player) = (guards[r.below(3)], r.below(2), players[r.below(2)]);
                    let (tied, breaks) = (r.below(4) > 0, r.below(5) == 0);
                    let a = action(&w, if breaks { "broken_stun" } else { "stun" }, &[guard, player]);
                    if tied {
                        w.start_tied(guard, &keys[key].into(), &a)
                    } else {
                        assert!(w.start(guard, Some(keys[key].into()), &a))
                    }
                    let before = model.len();
                    model.retain(|m| (m.guard, m.key) != (guard, key));
                    let early = before - model.len();
                    model.push_back(Running { guard, key, player, tied, breaks, lasts: times[version].1, ends: None });
                    early
                }
                5 | 6 => {
                    let (guard, key) = (guards[r.below(3)], r.below(2));
                    w.stop(guard, &keys[key].into());
                    let before = model.len();
                    model.retain(|m| (m.guard, m.key) != (guard, key));
                    before - model.len()
                }
                7 => {
                    let i = r.below(5);
                    let gone = if i < 3 { guards[i] } else { players[i - 3] };
                    assert!(w.despawn(gone));
                    let before = model.len();
                    model.retain(|m| m.guard != gone && !(m.tied && m.player == gone));
                    if i < 3 {
                        guards[i] = w.spawn("Guard", "Guard", 0).unwrap()
                    } else {
                        players[i - 3] = w.spawn("Player", "Player", 0).unwrap()
                    }
                    before - model.len()
                }
                8 => {
                    version = 1 - version;
                    w.reload(&game(times[version].0)).unwrap_or_else(|r| panic!("{}", r.message));
                    0
                }
                _ => {
                    run(&mut w, 1);
                    model.retain_mut(|m| match m.ends {
                        None => {
                            m.ends = Some(w.tick_no + m.lasts);
                            players.contains(&m.player) // the plain start still runs, and gives up at once
                        }
                        Some(ends) => ends > w.tick_no,
                    });
                    0
                }
            };
            assert_eq!(endings(&mut w).len(), early, "every early stop is explained, and nothing else is");
            assert_eq!(w.live_tasks(), model.len());
            for p in &players {
                let wanted = model.iter().any(|m| m.player == *p && m.ends.is_some());
                let got = stunned(&w, *p);
                assert_eq!(got[2], wanted, "the flag is always right");
                checks += 1;
                for (n, g) in wrong.iter_mut().zip(got) {
                    *n += (g != wanted) as u64
                }
            }
            for g in &guards {
                let wanted = model.iter().any(|m| m.guard == *g && m.ends.is_some() && !m.breaks);
                assert_eq!(w.is_on(*g, "eyes_glow"), wanted);
            }
        }
    }
    let share = wrong.map(|n| format!("{:.1}%", n as f64 / checks as f64 * 100.0));
    println!(
        "{events} events, {checks} checks. Wrong by hand {}, with cleanup code {}, with a flag {}",
        share[0], share[1], share[2]
    );
    assert!(wrong[0] > 0 && wrong[1] > 0 && wrong[2] == 0);
}

/// The guard from the reading test, without a line that switches the glow off and without a check that the start worked.
#[test]
fn the_guard_with_library_calls() {
    let source = r#"play module test
struct Guard {
    body: Handle<CharacterBody>
    eyes_glow: Flag
}
struct Player {
    body: Handle<CharacterBody>
    health: f32 = 100.0
}
async fn attack(guard_handle: Handle<Guard>, player_handle: Handle<Player>) {
    var guard = guard_handle.get() else { return }
    guard.eyes_glow.hold()
    await sleep(1s)

    var player = player_handle.get() else { return }
    player.health -= 10.0
}
"#;
    // who leaves half way: nobody, the player, the guard
    for (leaves, health, glows) in [(None, Some(90.0), false), (Some(1), None, false), (Some(0), Some(100.0), false)] {
        let mut w = world(source);
        let both = [w.spawn("Guard", "Guard", 0).unwrap(), w.spawn("Player", "Ada", 1).unwrap()];
        let attack = action(&w, "attack", &both);
        w.start_tied(both[0], &"attack".into(), &attack);
        run(&mut w, 30);
        assert!(w.is_on(both[0], "eyes_glow"));
        if let Some(i) = leaves {
            w.despawn(both[i]);
            assert_eq!(w.is_on(both[0], "eyes_glow"), glows, "it ends at once");
        }
        run(&mut w, 60);
        assert_eq!(w.is_on(both[0], "eyes_glow"), glows);
        let left = w.value(both[1], "health").map(|v| if let Val::Num(n) = v { n } else { panic!() });
        assert_eq!(left, health);
    }
}
