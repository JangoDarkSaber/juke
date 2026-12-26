//! The reference runtime's own tests, in the new form of the language: what the library promises (from
//! history/bevy_host/tests/library.rs), and when tasks end and what they leave behind (from
//! history/runtime/src/vm/tests.rs). Its random games are not here, because history/runtime/src/vm/native.rs plays random
//! games in both at once.
use juke::{Input, Link, Options, Value, World, check::check};

const BASE: &str = "
object Player {
    tuning { size = 1m }
    body: Body
    input: Input
    clock: Stopwatch
    pause: Countdown
    boost: Boost
    busy: Flag
    shown = 0
    on update {
        shown = 0
        // UPDATE
    }
    // MORE
}
";
fn code(update: &str, more: &str) -> String {
    BASE.replace("// UPDATE", update).replace("// MORE", more)
}
fn world(src: &str, hz: u32) -> World {
    World::new(src, Options { hz, max_tasks: 8, ..Default::default() })
        .unwrap_or_else(|e| panic!("line {}: {}", e.line, e.message))
}
const JUMP: u32 = 1;
const DASH: u32 = 2;
struct Play {
    w: World,
    ada: Link,
    at: f32,
}
impl Play {
    fn new(update: &str, more: &str) -> Play {
        let mut w = world(&code(update, more), 60);
        let ada = w.spawn("Player", "Ada", 0).unwrap();
        Play { w, ada, at: 0.0 }
    }
    /// One tick. Returns how far Ada moved.
    fn tick(&mut self, x: f32, keys: u32) -> f32 {
        assert!(self.w.tick(&[Input::new(self.ada, x, 0.0, true, keys & JUMP != 0, keys & DASH != 0)]));
        let by = self.w.moves().iter().map(|m| m.d[0]).sum();
        self.at += by;
        by
    }
    /// One tick. Returns what the code put into `shown`.
    fn shown(&mut self, keys: u32) -> f32 {
        self.tick(0.0, keys);
        number(&self.w, self.ada, "shown")
    }
}
fn number(w: &World, who: Link, field: &str) -> f32 {
    let Some(Value::Num(v)) = w.get(who, field) else { panic!("{field}") };
    v
}
fn said(w: &mut World) -> Vec<String> {
    std::iter::from_fn(|| w.next_message()).map(|m| m.text).collect()
}
fn why(w: &mut World) -> Vec<String> {
    std::iter::from_fn(|| w.next_ending()).map(|m| m.text).collect()
}
fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-4
}

#[test]
fn a_stopwatch_counts_from_the_last_restart_and_starts_as_never() {
    let mut p = Play::new(
        "if input.jump.pressed { clock.restart() }
         if input.dash.pressed { clock.clear() }
         if clock.within(0.1s) { shown = 1 }",
        "",
    );
    let mut on = |keys| p.shown(keys) == 1.0;
    assert!(!on(0));
    assert!(on(JUMP));
    assert_eq!((0..8).map(|_| on(0)).collect::<Vec<_>>(), [true, true, true, true, true, true, false, false]);
    assert!(on(JUMP));
    assert!(!on(DASH));
}

#[test]
fn a_countdown_starts_finished_and_ends_on_time() {
    let mut p = Play::new("if input.jump.pressed { pause.start(0.5s) }\nif pause.finished() { shown = 1 }", "");
    assert_eq!(p.shown(0), 1.0);
    assert_eq!(p.shown(JUMP), 0.0);
    assert_eq!((0..40).take_while(|_| p.shown(0) == 0.0).count(), 29);
}

#[test]
fn boosts_multiply_and_the_same_name_never_counts_twice() {
    let mut p = Play::new(
        "if input.jump.pressed { boost.add(\"dash\", 1.5, 1s) }
         if input.dash.pressed { boost.add(\"potion\", 2, 0.5s) }
         body.run(input.direction * 60m/s * boost.amount())",
        "",
    );
    let mut speed = |keys| p.tick(1.0, keys);
    assert!(near(speed(0), 1.0));
    assert!(near(speed(JUMP), 1.5));
    assert!(near(speed(JUMP), 1.5)); // again, so it lasts longer and is not stronger
    assert!(near(speed(DASH), 3.0));
    let later: Vec<f32> = (0..70).map(|_| speed(0)).collect();
    assert!(near(later[28], 3.0) && near(later[29], 1.5)); // the potion ends by itself
    assert!(near(later[57], 1.5) && near(later[58], 1.0));
}

#[test]
fn a_weak_or_short_boost_never_hides_a_strong_or_long_one() {
    let mut p = Play::new(
        "if input.jump.pressed { boost.add(\"slow\", 0.5, 1s) }
         if input.dash.pressed { boost.add(\"slow\", 0.8, 2s) }
         body.run(input.direction * 60m/s * boost.amount())",
        "",
    );
    assert!(near(p.tick(1.0, JUMP), 0.5));
    assert!(near(p.tick(1.0, DASH), 0.5)); // weaker, so nothing to notice yet
    let later: Vec<f32> = (0..125).map(|_| p.tick(1.0, 0)).collect();
    assert!(near(later[57], 0.5) && near(later[58], 0.8)); // the strong one is over, and the long one is not
    assert!(near(later[118], 0.8) && near(later[119], 1.0));
}

#[test]
fn what_a_task_holds_ends_with_the_task() {
    let mut p = Play::new(
        "if input.dash.pressed { start rest() }
        if input.jump.pressed { stop rest }
        let speed = 60m/s * boost.amount()
        if busy.is_on() { speed = 0m/s }
        body.run(input.direction * speed)",
        "task rest() {
            boost.hold(\"tired\", 0.25)
            wait 0.1s
            boost.hold(\"tired\", 0.5)
            busy.hold()
            wait 0.1s
        }",
    );
    let moved = |p: &mut Play, keys| p.tick(1.0, keys);
    assert!(near(moved(&mut p, 0), 1.0));
    // updates run before tasks, so what a task does shows in the next tick
    assert!(near(moved(&mut p, DASH), 1.0));
    let row: Vec<f32> = (0..14).map(|_| moved(&mut p, 0)).collect();
    assert_eq!(row, [vec![0.25; 6], vec![0.0; 6], vec![1.0; 2]].concat());
    assert!(why(&mut p.w).is_empty());

    // stopped half way
    moved(&mut p, DASH);
    assert!(near(moved(&mut p, 0), 0.25));
    assert!(near(moved(&mut p, JUMP), 1.0)); // at once, for the next line already
    assert!(near(moved(&mut p, 0), 1.0));
    // started over: there is no gap, and the second one starts at its beginning
    moved(&mut p, DASH);
    for _ in 0..5 {
        assert!(near(moved(&mut p, 0), 0.25));
    }
    assert!(near(moved(&mut p, DASH), 0.25));
    for _ in 0..5 {
        assert!(near(moved(&mut p, 0), 0.25));
    }
    assert!(p.w.despawn(p.ada));
    let all = ["it was told to", "it was started again", "Ada is gone"];
    assert_eq!(why(&mut p.w), all.map(|why| format!("rest on Ada stopped: {why}")));
}

#[test]
fn a_fault_that_keeps_happening_is_told_once() {
    let update = "if input.dash.pressed { pause.start(1s / 0) }";
    let mut p = Play::new(update, "");
    for _ in 0..100 {
        p.tick(0.0, DASH);
    }
    let fault = ["Player.update stopped at line 13: This duration is too long"];
    assert_eq!(said(&mut p.w), fault);
    // it is news again when it comes back, or after an edit
    for _ in 0..60 {
        p.tick(0.0, 0);
    }
    p.tick(0.0, DASH);
    assert_eq!(said(&mut p.w), fault);
    p.w.reload(&code(update, "function other() { }")).unwrap_or_else(|e| panic!("{}", e.message));
    p.tick(0.0, DASH);
    assert_eq!(said(&mut p.w), fault);
}

#[test]
fn falling_does_not_depend_on_the_tick_rate_and_stops_on_the_ground() {
    for hz in [30, 60, 144] {
        let mut w = world(&code("body.gravity = 20m/s^2\nif input.jump.pressed { body.velocity.y = 7.5m/s }", ""), hz);
        let ada = w.spawn("Player", "Ada", 0).unwrap();
        let (mut y, mut top) = (0f32, 0f32);
        for tick in 0..hz * 2 {
            assert!(w.tick(&[Input::new(ada, 0.0, 0.0, y <= 0.0, tick == 5, false)]));
            y = (y + w.moves()[0].d[1]).max(0.0);
            top = top.max(y);
        }
        assert!((top - 1.406).abs() < 0.003, "{hz} Hz: {top}");
        assert_eq!(y, 0.0);
    }
}

#[test]
fn a_slide_covers_its_distance_and_stops_with_its_task_or_its_player() {
    let mut p = Play::new(
        "if input.dash.pressed { start slide() }\nif input.jump.pressed { stop slide }",
        "task slide() { wait body.slide(vec(3m, 0m, 0m), 0.5s) }",
    );
    p.tick(0.0, DASH);
    assert!(p.at > 0.0, "the first step is in the same tick");
    for _ in 0..60 {
        p.tick(0.0, 0);
    }
    assert!(near(p.at, 3.0), "{}", p.at);

    // a second one starts over and does not add up
    p.at = 0.0;
    p.tick(0.0, DASH);
    p.tick(0.0, 0);
    let half = p.at;
    p.tick(0.0, DASH);
    for _ in 0..60 {
        p.tick(0.0, 0);
    }
    assert!(near(p.at, half + 3.0));

    // stopped on purpose, and stopped because the player left
    p.tick(0.0, DASH);
    p.tick(0.0, JUMP);
    let stopped = p.at;
    p.tick(0.0, 0);
    assert_eq!(p.at, stopped);
    p.tick(0.0, DASH);
    assert_eq!(p.w.live_tasks(), 1);
    assert!(p.w.despawn(p.ada));
    assert!(p.w.tick(&[]) && p.w.moves().is_empty());
    assert_eq!((p.w.live_tasks(), said(&mut p.w)), (0, vec![]));
}

#[test]
fn clocks_and_boosts_survive_an_edit_and_new_ones_arrive() {
    let update = |n: u32| {
        format!(
            "if input.jump.pressed {{\npause.start(1s)\nboost.add(\"dash\", 2, 1s)\n}}
             if not pause.finished() {{ shown = boost.amount() * {n} }}"
        )
    };
    let mut p = Play::new(&update(1), "");
    p.tick(0.0, JUMP);
    for _ in 0..29 {
        assert_eq!(p.shown(0), 2.0);
    }
    let edited = code(&update(3), "").replace("    shown = 0\n    on", "    fresh: Countdown\n    shown = 0\n    on");
    p.w.reload(&edited).unwrap_or_else(|e| panic!("{}", e.message));
    assert_eq!((0..60).take_while(|_| p.shown(0) == 6.0).count(), 30);
    // turning a clock into something else is refused, and changes nothing
    let e = p.w.reload(
        &edited
            .replace("pause: Countdown", "pause: Stopwatch")
            .replace("pause.start(1s)", "pause.restart()")
            .replace("pause.finished()", "pause.within(1s)"),
    );
    assert_eq!(e.unwrap_err().message, "Player.pause changed from a Countdown to a Stopwatch, which needs a migration");
}

#[test]
fn mistakes_with_the_library_are_refused_and_explained() {
    for (update, more, why) in [
        (
            "clock.start(1s)",
            "",
            "a Stopwatch has no function called start. Use it with restart(), clear() and within(...)",
        ),
        ("pause = 1s", "", "pause is a Countdown. Use it with start(...) and finished()"),
        ("let x = boost", "", "boost is a Boost. Use it with add(...), hold(...) and amount()"),
        ("if pause { return }", "", "pause is a Countdown. Use it with start(...) and finished()"),
        ("if clock.within(3m) { return }", "", "within needs a time, but this is a distance"),
        ("boost.add(\"dash\", 1.5)", "", "add takes 3 values, not 2"),
        ("busy.hold()", "", "hold lasts until the task ends, so it only works in a task"),
        ("boost.hold(\"dash\", 1.5)", "", "hold lasts until the task ends, so it only works in a task"),
        ("busy = true", "", "busy is a Flag. Use it with hold() and is_on()"),
        ("if busy { return }", "", "busy is a Flag. Use it with hold() and is_on()"),
        ("needs self", "", "only a task can need someone"),
        ("", "task f() {\nneeds shown\n}", "needs takes someone, but this is a plain number"),
        ("body.run(input.direction * size)", "", "run needs a velocity, but this is a place"),
        ("body.gravity = 20m/s", "", "body.gravity needs an acceleration, but this is a speed"),
        (
            "body.on_ground = true",
            "",
            "body.on_ground comes from the world outside. Code can read it, but not change it",
        ),
        (
            "input.direction.x = 1",
            "",
            "input.direction.x comes from the world outside. Code can read it, but not change it",
        ),
        ("body.slide(vec(1m, 0m, 0m), 1s)", "", "slide takes time. Write \"wait\" in front of it"),
        ("let s = body.slide(vec(1m, 0m, 0m), 1s)", "", "slide takes time. Write \"wait\" in front of it"),
        ("wait body.slide(vec(1m, 0m, 0m), 1s)", "", "only a task can wait"),
        ("", "function f(c: Stopwatch) { }", "a Stopwatch cannot be handed over"),
        ("", "other: Stopwatch = 1s", "a Stopwatch starts by itself, so it needs no value"),
        (
            "body = 1",
            "",
            "body is a Body. Use it with run(...), slide(...), place, radius, velocity, gravity and on_ground",
        ),
    ] {
        let e = check(&code(update, more)).expect_err(update);
        assert_eq!(e.message, why, "{update} {more}");
    }
}

#[test]
fn a_speed_that_is_not_a_number_stops_one_player_and_says_so() {
    let mut p = Play::new("if input.jump.pressed { body.velocity.x = 1m/s / 0 }\nbody.velocity.z = 60m/s", "");
    let bo = p.w.spawn("Player", "Bo", 1).unwrap();
    assert!(p.w.tick(&[Input::new(p.ada, 0.0, 0.0, true, true, false), Input::new(bo, 0.0, 0.0, true, false, false)]));
    let moves = p.w.moves();
    assert!(moves.len() == 1 && moves[0].host_id == 1 && moves[0].d[2] == 1.0);
    assert_eq!(said(&mut p.w), ["Ada cannot move, because its velocity or gravity is not a number"]);
    p.tick(0.0, 0);
    assert_eq!(p.w.moves().len(), 2); // in the next tick both of them move again
}

#[test]
fn a_duration_that_makes_no_sense_is_a_fault_with_its_line() {
    let mut p = Play::new("pause.start(1s / 0)", "");
    p.tick(0.0, 0);
    assert_eq!(said(&mut p.w), ["Player.update stopped at line 13: This duration is too long"]);
}

// --- when tasks end, and what they leave behind ---------------------------------------------------------------------

/// A task is started by setting `go` to its number. What is on is asked at the start of each tick, before tasks run.
const GAME: &str = "
object Player {
    health = 100
    stunned: Flag
    speed: Boost
    is_stunned = false
    pace = 1
    on update {
        is_stunned = stunned.is_on()
        pace = speed.amount()
    }
}
object Guard {
    eyes_glow: Flag
    glows = false
    is_open = false
    lines = 0
    saw = 0
    player: Player?
    go = 0
    end = false
    on update {
        glows = eyes_glow.is_on()
        if go == 1 { start attack(player) }
        if go == 2 { start weak_attack(player) }
        if go == 3 { start broken_attack(player) }
        if go == 4 { start give_up(player) }
        if go == 5 { start attack_again(player) }
        if go == 6 { start open_for(player) }
        if go == 7 { start watch(player) }
        if go == 8 { start long_slow(player) }
        if go == 9 { start short_slow(player) }
        if end { stop attack }
        end = false
        go = 0
    }
    task attack(player_link: Player?) {
        needs player_link
        eyes_glow.hold()
        player_link.stunned.hold()
        player_link.speed.hold(\"slow\", 0.5)
        wait WIND_UP
        player_link.health -= 10
    }
    task weak_attack(player_link: Player?) {
        if player_link {
            player_link.stunned.hold()
            player_link.speed.hold(\"slow\", 0.8)
            player_link.speed.add(\"mud\", 0.9, WIND_UP * 2)
            wait WIND_UP
        }
    }
    task broken_attack(player_link: Player?) {
        needs player_link
        eyes_glow.hold()
        player_link.stunned.hold()
        player_link.speed.hold(\"slow\", 0.25)
        wait WIND_UP
        wait WIND_UP * 100000000
    }
    task give_up(player_link: Player?) {
        if player_link { player_link.stunned.hold() }
        wait WIND_UP
        stop_weak()
        lines += 1
        if lines > 30 {
            stop_myself()
            lines += 100
        }
    }
    function stop_weak() {
        stop weak_attack
        lines += 10
    }
    function stop_myself() {
        stop give_up
        lines += 1000
    }
    task attack_again(player_link: Player?) {
        eyes_glow.hold()
        wait WIND_UP
        start weak_attack(player_link)
        lines += 1
        if lines < 3 {
            start attack_again(player_link)
            lines += 1000
        }
    }
    task open_for(player_link: Player?) {
        is_open = true
        wait WIND_UP
        is_open = false
    }
    task watch(player_link: Player?) {
        wait WIND_UP
        if player_link {
            is_open = player_link.stunned.is_on()
            saw = player_link.speed.amount()
        }
    }
    task long_slow(player_link: Player?) {
        if player_link { player_link.speed.add(\"slow\", 0.5, 5s) }
    }
    task short_slow(player_link: Player?) {
        if player_link { player_link.speed.add(\"slow\", 0.5, 1s) }
    }
}";
const TASKS: [&str; 9] = [
    "attack",
    "weak_attack",
    "broken_attack",
    "give_up",
    "attack_again",
    "open_for",
    "watch",
    "long_slow",
    "short_slow",
];
fn game(wind_up: &str) -> String {
    GAME.replace("WIND_UP", wind_up)
}
struct Scene {
    w: World,
    guard: Link,
    other: Link,
    ada: Link,
}
impl Scene {
    /// The task has its first turn in the next tick.
    fn go(&mut self, task: &str, guard: Link, player: Link) {
        let n = TASKS.iter().position(|t| *t == task).expect("task") + 1;
        assert!(self.w.set(guard, "player", Value::Link(player)) && self.w.set(guard, "go", Value::Num(n as f32)))
    }
    fn run(&mut self, ticks: u32) {
        for _ in 0..ticks {
            assert!(self.w.tick(&[]))
        }
    }
    fn is_on(&self, who: Link, field: &str) -> bool {
        self.w.get(who, field) == Some(Value::Bool(true))
    }
    fn pace(&self, who: Link) -> f32 {
        number(&self.w, who, "pace")
    }
}
/// Half a second into an attack that takes one.
fn scene(task: &str) -> Scene {
    let mut w = world(&game("1s"), 60);
    let guard = w.spawn("Guard", "Guard", 0).unwrap();
    let other = w.spawn("Guard", "Second guard", 1).unwrap();
    let ada = w.spawn("Player", "Ada", 2).unwrap();
    let mut s = Scene { w, guard, other, ada };
    s.go(task, guard, ada);
    s.run(30);
    s
}

#[test]
fn every_way_to_end_ends_what_the_task_held() {
    type End = fn(&mut Scene);
    let ways: [(&str, &str, End, &str, f32); 5] = [
        ("it finished", "attack", |s| s.run(31), "", 90.0),
        ("it was stopped", "attack", |s| assert!(s.w.set(s.guard, "end", Value::Bool(true))), "it was told to", 100.0),
        ("its owner was destroyed", "attack", |s| assert!(s.w.despawn(s.guard)), "Guard is gone", 100.0),
        ("someone it needs was destroyed", "attack", |s| assert!(s.w.despawn(s.ada)), "Ada is gone", 100.0),
        ("an error ended it", "broken_attack", |s| s.run(31), "an error at line 59: This duration is too long", 100.0),
    ];
    for (way, task, end, reason, health) in ways {
        let mut s = scene(task);
        assert!(s.is_on(s.guard, "glows") && s.is_on(s.ada, "is_stunned") && s.pace(s.ada) < 1.0, "{way}");
        assert!(why(&mut s.w).is_empty(), "{way}");
        end(&mut s);
        for later in [2, 90] {
            s.run(later);
            if s.w.exists(s.guard) {
                assert!(!s.is_on(s.guard, "glows"), "{way}")
            }
            if s.w.exists(s.ada) {
                assert!(!s.is_on(s.ada, "is_stunned"), "{way}");
                assert_eq!((s.pace(s.ada), number(&s.w, s.ada, "health")), (1.0, health), "{way}");
            }
        }
        assert_eq!(s.w.live_tasks(), 0, "{way}");
        let expected = if reason.is_empty() { vec![] } else { vec![format!("{task} on Guard stopped: {reason}")] };
        assert_eq!(why(&mut s.w), expected, "{way}");
    }
}

#[test]
fn an_effect_that_is_renewed_has_no_gap() {
    let mut s = scene("attack");
    for _ in 0..5 {
        s.go("attack", s.guard, s.ada);
        for _ in 0..21 {
            s.run(1);
            assert!(s.is_on(s.ada, "is_stunned") && s.pace(s.ada) == 0.5);
        }
    }
    // the last one has 40 of its 60 ticks left, and then it is really over
    s.run(40);
    assert!(s.is_on(s.ada, "is_stunned"));
    s.run(1);
    assert!(!s.is_on(s.ada, "is_stunned") && s.pace(s.ada) == 1.0);
}

#[test]
fn a_live_edit_lets_a_running_task_finish_what_it_holds() {
    let mut s = scene("attack");
    s.w.reload(&game("0.2s")).unwrap_or_else(|r| panic!("{}", r.message));
    s.run(30);
    assert!(s.is_on(s.ada, "is_stunned") && s.pace(s.ada) == 0.5, "it keeps the time it started with");
    s.run(2);
    assert!(!s.is_on(s.ada, "is_stunned") && number(&s.w, s.ada, "health") == 90.0);
    s.go("attack", s.guard, s.ada);
    s.run(14);
    assert!(!s.is_on(s.ada, "is_stunned") && number(&s.w, s.ada, "health") == 80.0, "the next one is short");

    let mut s = scene("attack");
    let without = game("1s").lines().filter(|l| !l.contains("stunned")).collect::<Vec<_>>().join("\n");
    let message = s.w.reload(&without).unwrap_err().message;
    assert_eq!(
        message,
        "Player.stunned is still used by \"attack\", which is running on Guard. Save again when it finishes"
    );
    s.run(1);
    assert!(s.is_on(s.ada, "is_stunned"), "a refused edit changes nothing");
    s.run(31);
    s.w.reload(&without).unwrap_or_else(|r| panic!("{}", r.message));
}

/// The door that stayed open forever when every argument counted as a need.
#[test]
fn handing_someone_to_a_task_does_not_tie_the_task_to_them() {
    let mut s = scene("open_for");
    assert!(s.is_on(s.guard, "is_open"));
    assert!(s.w.despawn(s.ada));
    s.run(31);
    assert!(!s.is_on(s.guard, "is_open"));
    assert!(why(&mut s.w).is_empty());
}

#[test]
fn a_task_that_needs_someone_who_is_gone_ends_on_that_line() {
    let mut s = scene("open_for");
    assert!(s.w.despawn(s.ada));
    let bo = s.w.spawn("Player", "Bo", 3).unwrap();
    assert_eq!(bo.0 >> 32, s.ada.0 >> 32, "Bo has Ada's old place in memory");
    s.go("attack", s.guard, s.ada);
    s.run(2);
    assert_eq!(why(&mut s.w), ["attack on Guard stopped: what it needs is gone"]);
    assert!(!s.is_on(s.guard, "glows") && !s.is_on(bo, "is_stunned"));

    // someone who takes the place of Ada in mid-attack is not hit, and has nothing of hers
    let mut s = scene("attack");
    assert!(s.w.despawn(s.ada));
    let bo = s.w.spawn("Player", "Bo", 3).unwrap();
    s.run(60);
    assert_eq!((number(&s.w, bo, "health"), s.pace(bo), s.is_on(bo, "is_stunned")), (100.0, 1.0, false));
}

#[test]
fn effects_that_overlap_do_not_end_each_other() {
    let mut s = scene("attack");
    s.go("weak_attack", s.other, s.ada);
    s.run(2);
    assert_eq!(s.pace(s.ada), 0.5 * 0.9, "of two slows only the strongest counts, and mud is something else");
    s.run(30);
    assert!(s.is_on(s.ada, "is_stunned"), "the first guard is done and the second is not");
    assert_eq!(s.pace(s.ada), 0.8 * 0.9);
    s.run(30);
    assert!(!s.is_on(s.ada, "is_stunned"));
    assert_eq!(s.pace(s.ada), 0.9, "mud was added for a time, so it does not end with the attack");

    for order in [["long_slow", "short_slow"], ["short_slow", "long_slow"]] {
        let mut s = scene("open_for");
        for slow in order {
            s.go(slow, s.other, s.ada);
            s.run(1);
        }
        s.run(120);
        assert_eq!(s.pace(s.ada), 0.5, "the short slow does not cut the long one off");
        s.run(200);
        assert_eq!(s.pace(s.ada), 1.0);
    }
}

#[test]
fn a_task_that_ends_itself_does_not_run_another_line() {
    // give_up stops itself at the third time, from inside a function
    let mut s = scene("open_for");
    for lines in [11.0, 22.0, 33.0] {
        s.go("give_up", s.guard, s.ada);
        s.run(62);
        assert_eq!(number(&s.w, s.guard, "lines"), lines);
        assert!(!s.is_on(s.ada, "is_stunned"));
    }
    // attack_again starts itself again, twice
    let mut s = scene("open_for");
    s.go("attack_again", s.guard, s.ada);
    s.run(62);
    assert_eq!(number(&s.w, s.guard, "lines"), 1.0);
    assert!(s.is_on(s.guard, "glows"), "the one that took its place holds it now");
    s.run(130);
    assert_eq!(number(&s.w, s.guard, "lines"), 3.0);
    assert!(!s.is_on(s.guard, "glows"));
    let weak = "weak_attack on Guard stopped: it was started again";
    assert!(why(&mut s.w).iter().all(|w| w == weak), "the line that ended it is explanation enough");
}

#[test]
fn a_task_that_just_finished_was_not_stopped() {
    let mut s = scene("open_for");
    s.go("weak_attack", s.guard, s.ada);
    s.run(1);
    s.go("give_up", s.guard, s.ada); // stops the weak attack one tick after it is done
    s.run(61);
    assert_eq!(number(&s.w, s.guard, "lines"), 11.0);
    assert!(why(&mut s.w).is_empty());

    // and what it held is over for the next task in that tick already
    let mut s = scene("open_for");
    s.go("weak_attack", s.guard, s.ada);
    s.go("watch", s.other, s.ada);
    s.run(61);
    assert!(!s.is_on(s.other, "is_open"));
    assert_eq!(number(&s.w, s.other, "saw"), 0.9, "only the mud is left");
}

#[test]
fn a_start_that_is_refused_leaves_the_old_task_alone() {
    let mut w = World::new(&game("1s"), Options { max_tasks: 1, ..Default::default() })
        .unwrap_or_else(|e| panic!("{}", e.message));
    let guard = w.spawn("Guard", "Guard", 0).unwrap();
    let ada = w.spawn("Player", "Ada", 1).unwrap();
    let mut s = Scene { w, guard, other: guard, ada };
    s.go("attack", guard, ada);
    s.run(2);
    s.go("open_for", guard, ada);
    s.run(2);
    assert_eq!(said(&mut s.w), ["Guard.update stopped at line 29: Too many tasks are running at once"]);
    assert!(s.is_on(ada, "is_stunned") && why(&mut s.w).is_empty());
}
