//! When tasks end, and what they leave behind. These tests start tasks from outside, because gameplay code
//! has no way yet to find another object. docs/principles.md has the rules.
use super::*;

const GAME: &str = r#"play module test
struct Guard {
    body: Handle<CharacterBody>
    eyes_glow: Flag
    is_open: bool = false
    lines: f32 = 0.0
}
struct Player {
    body: Handle<CharacterBody>
    health: f32 = 100.0
    stunned: Flag
    speed: Boost
}
async fn attack(guard_handle: Handle<Guard>, player_handle: Handle<Player>) {
    needs(player_handle)
    var guard = guard_handle.get() else { return }
    var player = player_handle.get() else { return }
    guard.eyes_glow.hold()
    player.stunned.hold()
    player.speed.hold("slow", 0.5)
    await sleep(WIND_UP)
    var later_player = player_handle.get() else { return }
    later_player.health -= 10.0
}
async fn weak_attack(guard_handle: Handle<Guard>, player_handle: Handle<Player>) {
    var player = player_handle.get() else { return }
    player.stunned.hold()
    player.speed.hold("slow", 0.8)
    player.speed.add("mud", 0.9, WIND_UP * 2.0)
    await sleep(WIND_UP)
}
async fn broken_attack(guard_handle: Handle<Guard>, player_handle: Handle<Player>) {
    needs(player_handle)
    var guard = guard_handle.get() else { return }
    var player = player_handle.get() else { return }
    guard.eyes_glow.hold()
    player.stunned.hold()
    player.speed.hold("slow", 0.25)
    await sleep(WIND_UP)
    await sleep(WIND_UP * 100000000.0)
}
async fn give_up(guard_handle: Handle<Guard>, player_handle: Handle<Player>) {
    var player = player_handle.get() else { return }
    player.stunned.hold()
    await sleep(WIND_UP)
    stop_left(guard_handle)
    var guard = guard_handle.get() else { return }
    guard.lines += 1.0
}
fn stop_left(guard_handle: Handle<Guard>) {
    guard_handle.stop("left")
    var guard = guard_handle.get() else { return }
    guard.lines += 10.0
}
async fn attack_again(guard_handle: Handle<Guard>, player_handle: Handle<Player>) {
    var guard = guard_handle.get() else { return }
    guard.eyes_glow.hold()
    await sleep(WIND_UP)
    let next = weak_attack(guard_handle, player_handle)
    if guard_handle.replace("right", next).is_err() { log.warn("Attack failed") }
    var later_guard = guard_handle.get() else { return }
    later_guard.lines += 1.0
}
async fn open_for(guard_handle: Handle<Guard>, player_handle: Handle<Player>) {
    var guard = guard_handle.get() else { return }
    guard.is_open = true
    await sleep(WIND_UP)
    var later_guard = guard_handle.get() else { return }
    later_guard.is_open = false
}
async fn watch(guard_handle: Handle<Guard>, player_handle: Handle<Player>) {
    await sleep(WIND_UP)
    var guard = guard_handle.get() else { return }
    var player = player_handle.get() else { return }
    guard.is_open = player.stunned.is_on()
    guard.lines = player.speed.amount()
}
async fn long_slow(guard_handle: Handle<Guard>, player_handle: Handle<Player>) {
    var player = player_handle.get() else { return }
    player.speed.add("slow", 0.5, 5s)
}
async fn short_slow(guard_handle: Handle<Guard>, player_handle: Handle<Player>) {
    var player = player_handle.get() else { return }
    player.speed.add("slow", 0.5, 1s)
}
"#;
fn game(wind_up: &str) -> String {
    GAME.replace("WIND_UP", wind_up)
}
fn world(max_tasks: usize) -> World {
    World::new(&game("1s"), 60, max_tasks).unwrap_or_else(|e| panic!("line {}: {}", e.at.line, e.message))
}
impl World {
    fn go(&mut self, task: &str, key: &str, guard: Handle, player: Handle) -> bool {
        let given = vec![Val::Handle(guard), Val::Handle(player)];
        self.start(guard, Some(key.into()), &Rc::new((self.prog.fns[task].clone(), self.prog.clone(), given)))
    }
    fn run(&mut self, ticks: u32) {
        for _ in 0..ticks {
            assert!(self.tick(std::iter::empty()))
        }
    }
    fn value(&self, h: Handle, n: &str) -> &Val {
        let Some(Slot::Val(v)) = self.object(h).expect("object").field(n) else { panic!("{n}") };
        v
    }
    fn number(&self, h: Handle, n: &str) -> f32 {
        let Val::Num(v) = self.value(h, n) else { panic!("{n} is not a number") };
        *v
    }
    fn is_on(&self, h: Handle, n: &str) -> bool {
        match self.value(h, n) {
            Val::Flag(all) => all.iter().any(|t| self.holds(*t)),
            Val::Bool(b) => *b,
            v => panic!("{n} is {v:?}"),
        }
    }
    fn speed(&self, player: Handle) -> f32 {
        let Val::Boost(all) = self.value(player, "speed") else { panic!("speed") };
        self.amount(all)
    }
    fn said(&mut self) -> Vec<String> {
        self.messages.drain(..).map(|m| m.text).collect()
    }
    fn why(&mut self) -> Vec<String> {
        self.endings.drain(..).map(|m| m.text).collect()
    }
}

struct Scene {
    w: World,
    guard: Handle,
    other: Handle,
    ada: Handle,
}
/// Half a second into an attack that takes one.
fn scene(task: &str) -> Scene {
    let mut w = world(16);
    let guard = w.spawn("Guard", "Guard", 0).unwrap();
    let other = w.spawn("Guard", "Second guard", 1).unwrap();
    let ada = w.spawn("Player", "Ada", 2).unwrap();
    assert!(w.go(task, "attack", guard, ada));
    w.run(30);
    Scene { w, guard, other, ada }
}

#[test]
fn every_way_to_end_ends_what_the_task_held() {
    type End = fn(&mut Scene);
    let ways: [(&str, &str, End, &str, f32); 6] = [
        ("it finished", "attack", |s| s.w.run(31), "", 90.0),
        ("it was stopped", "attack", |s| s.w.stop(s.guard, &"attack".into()), "it was told to", 100.0),
        (
            "something took its place",
            "attack",
            |s| {
                assert!(s.w.go("open_for", "attack", s.guard, s.ada));
                s.w.run(1)
            },
            "open_for took its place",
            100.0,
        ),
        ("its owner was destroyed", "attack", |s| assert!(s.w.despawn(s.guard)), "Guard is gone", 100.0),
        ("someone it needs was destroyed", "attack", |s| assert!(s.w.despawn(s.ada)), "Ada is gone", 100.0),
        (
            "an error ended it",
            "broken_attack",
            |s| s.w.run(31),
            "an error at line 40: This duration is too long",
            100.0,
        ),
    ];
    for (way, task, end, why, health) in ways {
        let mut s = scene(task);
        assert!(s.w.is_on(s.guard, "eyes_glow") && s.w.is_on(s.ada, "stunned") && s.w.speed(s.ada) < 1.0, "{way}");
        assert!(s.w.why().is_empty(), "{way}");
        end(&mut s);
        // At once, and also after all the time it could have taken
        for later in [0, 90] {
            s.w.run(later);
            if s.w.exists(s.guard) {
                assert!(!s.w.is_on(s.guard, "eyes_glow"), "{way}")
            }
            if s.w.exists(s.ada) {
                assert!(!s.w.is_on(s.ada, "stunned"), "{way}");
                assert_eq!((s.w.speed(s.ada), s.w.number(s.ada, "health")), (1.0, health), "{way}");
            }
        }
        assert_eq!(s.w.live_tasks(), 0, "{way}");
        let expected = if why.is_empty() { vec![] } else { vec![format!("{task} on Guard stopped: {why}")] };
        assert_eq!(s.w.why(), expected, "{way}");
    }
}

/// What a stunned player can do is asked before tasks run, so without this rule every new stun would let one key through.
#[test]
fn an_effect_that_is_renewed_has_no_gap() {
    let mut s = scene("attack");
    for _ in 0..5 {
        // twice, so that the one in the middle never has a turn
        assert!(s.w.go("attack", "attack", s.guard, s.ada) && s.w.go("attack", "attack", s.guard, s.ada));
        assert!(s.w.is_on(s.ada, "stunned") && s.w.speed(s.ada) == 0.5, "before the first turn of the new one");
        s.w.run(1);
        assert!(s.w.is_on(s.ada, "stunned") && s.w.speed(s.ada) == 0.5, "after it");
        assert!(s.w.replaced.is_empty());
        s.w.run(20)
    }
    // the last one has 40 of its 60 ticks left, and then it is really over
    s.w.run(39);
    assert!(s.w.is_on(s.ada, "stunned"));
    s.w.run(1);
    assert!(!s.w.is_on(s.ada, "stunned") && s.w.speed(s.ada) == 1.0);

    // stopped, or left alone in the world, before its first turn
    for end in [|s: &mut Scene| s.w.stop(s.guard, &"attack".into()), |s: &mut Scene| assert!(s.w.despawn(s.guard))] {
        let mut s = scene("attack");
        assert!(s.w.go("attack", "attack", s.guard, s.ada));
        end(&mut s);
        assert!(!s.w.is_on(s.ada, "stunned") && s.w.speed(s.ada) == 1.0 && s.w.replaced.is_empty());
        assert_eq!(s.w.why()[0], "attack on Guard stopped: it was started again");
    }
}

#[test]
fn a_live_edit_lets_a_running_task_finish_what_it_holds() {
    let mut s = scene("attack");
    s.w.reload(&game("0.2s")).unwrap_or_else(|r| panic!("{}", r.message));
    assert!(s.w.is_on(s.ada, "stunned") && s.w.speed(s.ada) == 0.5, "it keeps the time it started with");
    s.w.run(31);
    assert!(!s.w.is_on(s.ada, "stunned") && s.w.number(s.ada, "health") == 90.0);
    assert!(s.w.go("attack", "attack", s.guard, s.ada));
    s.w.run(14);
    assert!(!s.w.is_on(s.ada, "stunned") && s.w.number(s.ada, "health") == 80.0, "the next one is short");

    let mut s = scene("attack");
    let uses = ["    stunned: Flag\n", "    player.stunned.hold()\n", "    guard.is_open = player.stunned.is_on()\n"];
    let without = uses.iter().fold(game("1s"), |code, line| code.replace(line, ""));
    let why = s.w.reload(&without).unwrap_err().message;
    assert!(why.contains("Player.stunned is still used by \"attack\", which is running on Guard"), "{why}");
    assert!(s.w.is_on(s.ada, "stunned"), "a refused edit changes nothing");
    s.w.run(31);
    s.w.reload(&without).unwrap_or_else(|r| panic!("{}", r.message));
}

/// The same fields everywhere, and a task that is in the middle of something else.
#[test]
fn the_hash_sees_what_a_waiting_task_is_in_the_middle_of() {
    let make = |task: &str, who: usize| {
        let mut w = world(8);
        let guards = [w.spawn("Guard", "G", 0).unwrap(), w.spawn("Guard", "H", 1).unwrap()];
        let players = [w.spawn("Player", "Ada", 2).unwrap(), w.spawn("Player", "Bo", 3).unwrap()];
        assert!(w.go(task, "left", guards[who / 2], players[who % 2]));
        w.run(1);
        w.hash()
    };
    let same = make("watch", 0);
    assert_eq!(same, make("watch", 0));
    assert_ne!(same, make("watch", 1), "another player in a local");
    assert_ne!(same, make("watch", 2), "another guard has the task");
}

/// Two worlds that look the same go different ways later if their limits or the values in their code differ.
#[test]
fn the_hash_sees_limits_and_values_that_nobody_uses_yet() {
    let code = include_str!("../../../game/player.vol");
    let faster = code.replace("7.5mps", "9mps");
    assert_ne!(code, faster);
    let hash = |src: &str, hz, tasks| World::new(src, hz, tasks).unwrap_or_else(|e| panic!("{}", e.message)).hash();
    let same = hash(code, 60, 2);
    assert_eq!(same, hash(code, 60, 2));
    assert_ne!(same, hash(code, 60, 1), "room for fewer tasks");
    assert_ne!(same, hash(code, 30, 2), "fewer ticks in a second");
    assert_ne!(same, hash(&faster, 60, 2), "another default");
}

/// The door that stayed open forever when every argument counted as a need.
#[test]
fn handing_someone_to_a_task_does_not_tie_the_task_to_them() {
    let mut s = scene("open_for");
    assert!(s.w.is_on(s.guard, "is_open"));
    assert!(s.w.despawn(s.ada));
    s.w.run(31);
    assert!(!s.w.is_on(s.guard, "is_open"));
    assert!(s.w.why().is_empty());
}

#[test]
fn a_task_that_needs_someone_who_is_gone_ends_on_that_line() {
    let mut s = scene("open_for");
    assert!(s.w.despawn(s.ada));
    let bo = s.w.spawn("Player", "Bo", 3).unwrap();
    assert_eq!(bo.slot, s.ada.slot, "Bo has Ada's old place in memory");
    assert!(s.w.go("attack", "other", s.guard, s.ada));
    s.w.run(1);
    assert_eq!(s.w.why(), ["attack on Guard stopped: what it needs is gone"]);
    assert!(!s.w.is_on(s.guard, "eyes_glow") && !s.w.is_on(bo, "stunned"));

    // someone who takes the place of Ada in mid-attack is not hit, and has nothing of hers
    let mut s = scene("attack");
    assert!(s.w.despawn(s.ada));
    let bo = s.w.spawn("Player", "Bo", 3).unwrap();
    s.w.run(60);
    assert_eq!((s.w.number(bo, "health"), s.w.speed(bo), s.w.is_on(bo, "stunned")), (100.0, 1.0, false));
}

#[test]
fn effects_that_overlap_do_not_end_each_other() {
    let mut s = scene("attack");
    assert!(s.w.go("weak_attack", "attack", s.other, s.ada));
    s.w.run(1);
    assert_eq!(s.w.speed(s.ada), 0.5 * 0.9, "of two slows only the strongest counts, and mud is something else");
    s.w.run(30);
    assert!(s.w.is_on(s.ada, "stunned"), "the first guard is done and the second is not");
    assert_eq!(s.w.speed(s.ada), 0.8 * 0.9);
    s.w.run(30);
    assert!(!s.w.is_on(s.ada, "stunned"));
    assert_eq!(s.w.speed(s.ada), 0.9, "mud was added for a time, so it does not end with the attack");

    for order in [["long_slow", "short_slow"], ["short_slow", "long_slow"]] {
        let mut s = scene("open_for");
        for (key, slow) in ["one", "two"].iter().zip(order) {
            assert!(s.w.go(slow, key, s.other, s.ada));
            s.w.run(1);
        }
        s.w.run(120);
        assert_eq!(s.w.speed(s.ada), 0.5, "the short slow does not cut the long one off");
        s.w.run(200);
        assert_eq!(s.w.speed(s.ada), 1.0);
    }
}

#[test]
fn a_task_that_ends_itself_does_not_run_another_line() {
    let mut s = scene("open_for");
    for (key, lines) in [("left", 0.0), ("right", 11.0)] {
        assert!(s.w.go("give_up", key, s.guard, s.ada));
        s.w.run(61);
        assert_eq!(s.w.number(s.guard, "lines"), lines, "{key}");
        assert!(!s.w.is_on(s.ada, "stunned"));
    }
    let mut s = scene("open_for");
    for (key, lines) in [("right", 0.0), ("left", 1.0)] {
        assert!(s.w.go("attack_again", key, s.guard, s.ada));
        s.w.run(62);
        assert_eq!(s.w.number(s.guard, "lines"), lines, "{key}");
        assert!(s.w.is_on(s.ada, "stunned"), "the one that took its place is running");
        s.w.run(61);
    }
    assert!(s.w.why().is_empty(), "the line that ended it is explanation enough");
}

#[test]
fn a_task_that_just_finished_was_not_stopped() {
    let mut s = scene("open_for");
    assert!(s.w.go("weak_attack", "left", s.guard, s.ada));
    assert!(s.w.go("give_up", "other", s.guard, s.ada)); // stops "left" in the tick in which that one finishes
    s.w.run(61);
    assert_eq!(s.w.number(s.guard, "lines"), 11.0);
    assert!(s.w.why().is_empty());

    // and what it held is over for the next task in that tick already
    let mut s = scene("open_for");
    assert!(s.w.go("give_up", "other", s.guard, s.ada) && s.w.go("watch", "watch", s.other, s.ada));
    s.w.run(61);
    assert!(!s.w.is_on(s.other, "is_open") && s.w.number(s.other, "lines") == 1.0);
}

#[test]
fn a_start_that_is_refused_leaves_the_old_task_alone() {
    let mut w = world(1);
    let guard = w.spawn("Guard", "Guard", 0).unwrap();
    let ada = w.spawn("Player", "Ada", 1).unwrap();
    assert!(w.go("attack", "attack", guard, ada));
    w.run(1);
    assert!(!w.go("attack", "other", guard, ada));
    assert!(w.is_on(ada, "stunned") && w.why().is_empty());
}

struct Rng(u64);
impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % n
    }
}
const TASKS: [&str; 6] = ["attack", "weak_attack", "broken_attack", "give_up", "attack_again", "open_for"];
/// A task in the model below. Gone tasks are taken out of the list, so there is nothing to tidy up here either.
#[derive(Clone, Debug)]
struct Running {
    id: u64,
    task: &'static str,
    guard: usize,
    key: usize,
    player: Handle,
    lasts: u64,
    /// None until its first line has run.
    wakes: Option<u64>,
    /// The task it replaced, until then, and who that one had to do with.
    before: Option<(&'static str, Handle)>,
}

/// What goes on for a moment if this task is replaced now.
fn held(m: &Running) -> Option<(&'static str, Handle)> {
    if m.wakes.is_some() { Some((m.task, m.player)) } else { m.before }
}

/// Random games against a model that is written straight from the rules, with nothing in common but the rules.
#[test]
fn random_games_leave_nothing_behind() {
    let events: u32 = std::env::var("EVENTS").ok().and_then(|n| n.parse().ok()).unwrap_or(200_000);
    let keys = ["left", "right", "attack"];
    let times = [("0.2s", 12u64), ("0.5s", 30)];
    let mut r = Rng(0x5eed_cafe_f00d_0001);
    let (mut early, mut checks, mut left) = (0, 0u64, events);
    while left > 0 {
        let (mut version, mut next_id) = (0, 0);
        let mut w = World::new(&game(times[0].0), 60, 4096).unwrap();
        let mut guards: Vec<_> = (0..3).map(|i| w.spawn("Guard", ["A", "B", "C"][i], 0).unwrap()).collect();
        let mut players: Vec<_> = (0..2).map(|i| w.spawn("Player", ["X", "Y"][i], 0).unwrap()).collect();
        let mut lines = [0.0; 3];
        let mut model: Vec<Running> = vec![];
        let mut mud: Vec<(Handle, u64)> = vec![];
        for _ in 0..500 {
            left = left.saturating_sub(1);
            let mut why = vec![];
            let mut end = |model: &mut Vec<Running>, which: &dyn Fn(&Running) -> bool, reason: &str| {
                for m in model.extract_if(.., |m| which(m)) {
                    why.push(format!("{} on {} stopped: {reason}", m.task, ["A", "B", "C"][m.guard]))
                }
            };
            match r.below(20) {
                0..6 => {
                    let (guard, key, player) = (r.below(3), r.below(3), players[r.below(2)]);
                    let task = TASKS[r.below(6)];
                    assert!(w.go(task, keys[key], guards[guard], player));
                    let same = |m: &Running| (m.guard, m.key) == (guard, key);
                    let before = model.iter().find(|m| same(m)).and_then(held);
                    end(&mut model, &|m| same(m) && m.task == task, "it was started again");
                    end(&mut model, &same, &format!("{task} took its place"));
                    let lasts = times[version].1;
                    model.push(Running { id: next_id, task, guard, key, player, lasts, wakes: None, before });
                    next_id += 1
                }
                6 | 7 => {
                    let (guard, key) = (r.below(3), r.below(3));
                    w.stop(guards[guard], &keys[key].into());
                    end(&mut model, &|m| (m.guard, m.key) == (guard, key), "it was told to")
                }
                8 => {
                    let i = r.below(3);
                    assert!(w.despawn(guards[i]));
                    end(&mut model, &|m| m.guard == i, &format!("{} is gone", ["A", "B", "C"][i]));
                    guards[i] = w.spawn("Guard", ["A", "B", "C"][i], 0).unwrap();
                    lines[i] = 0.0
                }
                9 => {
                    let i = r.below(2);
                    let gone = players[i];
                    assert!(w.despawn(gone));
                    let needs = |m: &Running| ["attack", "broken_attack"].contains(&m.task) && m.wakes.is_some();
                    end(&mut model, &|m| m.player == gone && needs(m), &format!("{} is gone", ["X", "Y"][i]));
                    players[i] = w.spawn("Player", ["X", "Y"][i], 0).unwrap()
                }
                10 => {
                    version = 1 - version;
                    w.reload(&game(times[version].0)).unwrap_or_else(|r| panic!("{}", r.message))
                }
                _ => {
                    w.run(1);
                    let now = w.tick_no;
                    for id in model.iter().map(|m| m.id).collect::<Vec<_>>() {
                        // an earlier task in this tick may have ended it
                        let Some(i) = model.iter().position(|m| m.id == id) else { continue };
                        let m = model[i].clone();
                        let there = players.contains(&m.player);
                        let on = ["A", "B", "C"][m.guard];
                        match m.wakes {
                            None if there || ["attack_again", "open_for"].contains(&m.task) => {
                                (model[i].wakes, model[i].before) = (Some(now + m.lasts), None);
                                if m.task == "weak_attack" {
                                    mud.push((m.player, now + 2 * m.lasts))
                                }
                            }
                            None => {
                                model.remove(i);
                                if ["attack", "broken_attack"].contains(&m.task) {
                                    why.push(format!("{} on {on} stopped: what it needs is gone", m.task))
                                }
                            }
                            Some(wakes) if wakes > now => {}
                            Some(_) => {
                                model.remove(i);
                                match m.task {
                                    "broken_attack" => why.push(format!(
                                        "broken_attack on {on} stopped: an error at line 40: This duration is too long"
                                    )),
                                    "give_up" if m.key == 0 => {}
                                    "give_up" => {
                                        lines[m.guard] += 11.0;
                                        for m in model.extract_if(.., |o| o.guard == m.guard && o.key == 0) {
                                            why.push(format!("{} on {on} stopped: it was told to", m.task))
                                        }
                                    }
                                    "attack_again" => {
                                        let mut before = if m.key == 1 { held(&m) } else { None };
                                        for m in model.extract_if(.., |o| o.guard == m.guard && o.key == 1) {
                                            let again = "it was started again";
                                            let by = if m.task == "weak_attack" {
                                                again
                                            } else {
                                                "weak_attack took its place"
                                            };
                                            why.push(format!("{} on {on} stopped: {by}", m.task));
                                            before = held(&m)
                                        }
                                        if m.key != 1 {
                                            lines[m.guard] += 1.0
                                        }
                                        model.push(Running {
                                            id: next_id,
                                            task: "weak_attack",
                                            key: 1,
                                            wakes: None,
                                            before,
                                            ..m
                                        });
                                        next_id += 1
                                    }
                                    _ => {}
                                }
                            }
                        }
                    }
                }
            }
            early += why.len();
            assert_eq!(w.why(), why);
            assert_eq!(w.live_tasks(), model.len());
            let holds = |m: &Running, tasks: &[&str], player: Option<Handle>| {
                held(m).is_some_and(|h| tasks.contains(&h.0) && player.is_none_or(|p| p == h.1))
            };
            for (i, g) in guards.iter().enumerate() {
                let bright = ["attack", "broken_attack", "attack_again"];
                let glows = model.iter().any(|m| m.guard == i && holds(m, &bright, None));
                assert_eq!((w.is_on(*g, "eyes_glow"), w.number(*g, "lines")), (glows, lines[i]));
            }
            for p in &players {
                let on = |tasks: &[&str]| model.iter().any(|m| holds(m, tasks, Some(*p)));
                let slow = [("broken_attack", 0.25), ("attack", 0.5), ("weak_attack", 0.8)];
                let slow = slow.iter().find(|s| on(&[s.0])).map_or(1.0, |s| s.1);
                let mud = if mud.iter().any(|m| m.0 == *p && w.tick_no < m.1) { 0.9 } else { 1.0 };
                assert!((w.speed(*p) - slow * mud).abs() < 1e-6, "{} {slow} {mud}", w.speed(*p));
                assert_eq!(w.is_on(*p, "stunned"), on(&["attack", "weak_attack", "broken_attack", "give_up"]));
                checks += 1
            }
        }
        w.said();
    }
    println!("{events} events, {checks} checks, {early} early endings, all as the rules say");
}
