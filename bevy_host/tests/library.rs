//! What Volley's library promises, one rule at a time, through the C interface.
use volley_jump_lab::ffi::{DASH, Handle, Input, JUMP, ON_GROUND, Volley};

const BASE: &str = r#"play module test
@tuning
struct Tuning { size: Distance = 1m }
struct Player {
    body: Handle<CharacterBody>
    tuning: Tuning
    clock: Stopwatch
    wait: Countdown
    boost: Boost
    busy: Flag
    count: f32 = 0.0
}
@on(Update)
fn update(me: Handle<Player>, input: Input, dt: Seconds) {
    var p = me.get() else { return }
    var body = p.body.get() else { return }
    // UPDATE
}
// MORE
"#;
/// Each test writes a few lines into the update function, and reads the answer off the player's movement.
fn code(update: &str, more: &str) -> String {
    BASE.replace("// UPDATE", update).replace("// MORE", more)
}
struct Play {
    v: Volley,
    ada: Handle,
    at: [f32; 3],
    grounded: bool,
}
impl Play {
    fn new(update: &str, more: &str) -> Play {
        let mut v =
            Volley::new(&code(update, more), 60, 8).unwrap_or_else(|e| panic!("line {}: {}", e.line, e.message));
        let ada = v.spawn("Player", "Ada", 0).unwrap();
        Play { v, ada, at: [0.0; 3], grounded: true }
    }
    /// One tick. Returns how far Ada moved.
    fn tick(&mut self, x: f32, flags: u32) -> [f32; 3] {
        let ground = if self.grounded { ON_GROUND } else { 0 };
        let input = Input { object: self.ada, move_x: x, move_y: 0.0, flags: flags | ground };
        let mut by = [0.0; 3];
        for m in self.v.tick(&[input]).unwrap() {
            for (total, d) in by.iter_mut().zip([m.dx, m.dy, m.dz]) {
                *total += d;
            }
        }
        for (at, d) in self.at.iter_mut().zip(by) {
            *at += d;
        }
        by
    }
    fn said(&mut self) -> Vec<String> {
        self.v.messages().into_iter().map(|m| m.text).collect()
    }
}
fn refused(update: &str, more: &str) -> String {
    match Volley::new(&code(update, more), 60, 8) {
        Ok(_) => panic!("accepted: {update} {more}"),
        Err(why) => why.message,
    }
}
fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-4
}

#[test]
fn a_stopwatch_counts_from_the_last_restart_and_starts_as_never() {
    let mut p = Play::new(
        "if input.jump.pressed { p.clock.restart() }
         if input.dash.pressed { p.clock.clear() }
         if p.clock.within(0.1s) { body.move(Vec3(1.0, 0.0, 0.0) * p.tuning.size) }",
        "",
    );
    let mut moved = |flags| p.tick(0.0, flags)[0] == 1.0;
    assert!(!moved(0));
    assert!(moved(JUMP));
    assert_eq!((0..8).map(|_| moved(0)).collect::<Vec<_>>(), [true, true, true, true, true, true, false, false]);
    assert!(moved(JUMP));
    assert!(!moved(DASH));
}

#[test]
fn a_countdown_starts_finished_and_ends_on_time() {
    let mut p = Play::new(
        "if input.jump.pressed { p.wait.start(0.5s) }
         if p.wait.finished() { body.move(Vec3(1.0, 0.0, 0.0) * p.tuning.size) }",
        "",
    );
    assert_eq!(p.tick(0.0, 0)[0], 1.0);
    assert_eq!(p.tick(0.0, JUMP)[0], 0.0);
    assert_eq!((0..40).take_while(|_| p.tick(0.0, 0)[0] == 0.0).count(), 29);
}

#[test]
fn boosts_multiply_and_the_same_name_never_counts_twice() {
    let mut p = Play::new(
        "if input.jump.pressed { p.boost.add(\"dash\", 1.5, 1s) }
         if input.dash.pressed { p.boost.add(\"potion\", 2.0, 0.5s) }
         body.run(input.direction * 60mps * p.boost.amount())",
        "",
    );
    let mut speed = |flags| p.tick(1.0, flags)[0];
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
        "if input.jump.pressed { p.boost.add(\"slow\", 0.5, 1s) }
         if input.dash.pressed { p.boost.add(\"slow\", 0.8, 2s) }
         body.run(input.direction * 60mps * p.boost.amount())",
        "",
    );
    assert!(near(p.tick(1.0, JUMP)[0], 0.5));
    assert!(near(p.tick(1.0, DASH)[0], 0.5)); // weaker, so nothing to notice yet
    let later: Vec<f32> = (0..125).map(|_| p.tick(1.0, 0)[0]).collect();
    assert!(near(later[57], 0.5) && near(later[58], 0.8)); // the strong one is over, and the long one is not
    assert!(near(later[118], 0.8) && near(later[119], 1.0));
}

#[test]
fn what_a_task_holds_ends_with_the_task() {
    let start = "if input.dash.pressed && me.replace(\"rest\", rest(me)).is_err() { log.warn(\"full\") }
        if input.jump.pressed { me.stop(\"rest\") }
        var speed = 60mps * p.boost.amount()
        if p.busy.is_on() { speed = 0mps }
        body.run(input.direction * speed)";
    let rest = "async fn rest(me: Handle<Player>) {
            var p = me.get() else { return }
            p.boost.hold(\"tired\", 0.25)
            await sleep(0.1s)
            var later = me.get() else { return }
            later.boost.hold(\"tired\", 0.5)
            later.busy.hold()
            await sleep(0.1s)
        }";
    let mut p = Play::new(start, rest);
    let moved = |p: &mut Play, flags| p.tick(1.0, flags)[0];
    assert!(near(moved(&mut p, 0), 1.0));
    // Update runs before tasks, so what a task does shows in the next tick
    assert!(near(moved(&mut p, DASH), 1.0));
    let row: Vec<f32> = (0..14).map(|_| moved(&mut p, 0)).collect();
    assert_eq!(row, [vec![0.25; 6], vec![0.0; 6], vec![1.0; 2]].concat());
    assert!(p.v.endings().is_empty());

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
    assert!(p.v.despawn(p.ada));
    let why = ["it was told to", "it was started again", "Ada is gone"];
    let told = p.v.endings().into_iter().map(|e| (e.fault, e.text)).collect::<Vec<_>>();
    assert_eq!(told, why.map(|why| (false, format!("rest on Ada stopped: {why}"))));
}

#[test]
fn a_fault_that_keeps_happening_is_told_once() {
    let update = "if input.dash.pressed { p.wait.start(1s / 0.0) }";
    let mut p = Play::new(update, "");
    for _ in 0..100 {
        p.tick(0.0, DASH);
    }
    let fault = ["update stopped at line 17: This duration is too long"];
    assert_eq!(p.said(), fault);
    // it is news again when it comes back, or after an edit
    for _ in 0..60 {
        p.tick(0.0, 0);
    }
    p.tick(0.0, DASH);
    assert_eq!(p.said(), fault);
    p.v.reload(&code(update, "fn other() { }")).unwrap_or_else(|e| panic!("{}", e.message));
    p.tick(0.0, DASH);
    assert_eq!(p.said(), fault);
}

#[test]
fn falling_does_not_depend_on_the_tick_rate_and_stops_on_the_ground() {
    for hz in [30, 60, 144] {
        let source = code("body.gravity = 20mps2\nif input.jump.pressed { body.velocity.y = 7.5mps }", "");
        let mut v = Volley::new(&source, hz, 8).unwrap();
        let ada = v.spawn("Player", "Ada", 0).unwrap();
        let (mut y, mut top) = (0f32, 0f32);
        for tick in 0..hz * 2 {
            let flags = if tick == 5 { JUMP } else { 0 } | if y <= 0.0 { ON_GROUND } else { 0 };
            y += v.tick(&[Input { object: ada, move_x: 0.0, move_y: 0.0, flags }]).unwrap()[0].dy;
            y = y.max(0.0);
            top = top.max(y);
        }
        assert!((top - 1.406).abs() < 0.003, "{hz} Hz: {top}");
        assert_eq!(y, 0.0);
    }
}

const SLIDE: &str = "async fn slide(me: Handle<Player>) {
    let p = me.get() else { return }
    var body = p.body.get() else { return }
    await body.slide(Vec3(1.0, 0.0, 0.0) * 3m, 0.5s)
    await body2(me)
}";
#[test]
fn a_slide_covers_its_distance_and_stops_with_its_task_or_its_player() {
    let slide = SLIDE.replace("    await body2(me)\n", "");
    let start = "if input.dash.pressed && me.replace(\"slide\", slide(me)).is_err() { log.warn(\"full\") }
        if input.jump.pressed { me.stop(\"slide\") }";
    let mut p = Play::new(start, &slide);
    p.tick(0.0, DASH);
    assert!(p.at[0] > 0.0, "the first step is in the same tick");
    for _ in 0..60 {
        p.tick(0.0, 0);
    }
    assert!(near(p.at[0], 3.0), "{}", p.at[0]);

    // a second one starts over and does not add up
    p.at[0] = 0.0;
    p.tick(0.0, DASH);
    p.tick(0.0, 0);
    let half = p.at[0];
    p.tick(0.0, DASH);
    for _ in 0..60 {
        p.tick(0.0, 0);
    }
    assert!(near(p.at[0], half + 3.0));

    // stopped on purpose, and stopped because the player left
    p.tick(0.0, DASH);
    p.tick(0.0, JUMP);
    let stopped = p.at[0];
    p.tick(0.0, 0);
    assert_eq!(p.at[0], stopped);
    p.tick(0.0, DASH);
    assert_eq!(p.v.live_tasks(), 1);
    assert!(p.v.despawn(p.ada));
    assert!(p.v.tick(&[]).unwrap().is_empty());
    assert_eq!((p.v.live_tasks(), p.said()), (0, vec![]));
}

#[test]
fn clocks_and_boosts_survive_an_edit_and_new_ones_arrive() {
    let update = |n: &str| {
        format!(
            "if input.jump.pressed {{ p.wait.start(1s) p.boost.add(\"dash\", 2.0, 1s) }}
             if !p.wait.finished() {{ body.move(Vec3(1.0, 0.0, 0.0) * p.tuning.size * p.boost.amount() * {n}) }}"
        )
    };
    let mut p = Play::new(&update("1.0"), "");
    p.tick(0.0, JUMP);
    for _ in 0..29 {
        assert_eq!(p.tick(0.0, 0)[0], 2.0);
    }
    let edited = code(&update("3.0"), "").replace("    count: f32", "    fresh: Countdown\n    count: f32");
    p.v.reload(&edited).unwrap_or_else(|e| panic!("{}", e.message));
    assert_eq!((0..60).take_while(|_| p.tick(0.0, 0)[0] == 6.0).count(), 30);
    // turning a clock into something else is refused, and changes nothing
    let why = p.v.reload(&edited.replace("wait: Countdown", "wait: Stopwatch")).unwrap_err().message;
    assert!(!why.is_empty());
}

#[test]
fn mistakes_with_the_library_are_refused_and_explained() {
    for (update, more, why) in [
        (
            "p.clock.start(1s)",
            "",
            "A Stopwatch has no function called start. It has restart(), clear() and within(...)",
        ),
        ("p.wait = 1s", "", "wait is a Countdown. Use it with start(...) and finished()"),
        ("let x = p.boost", "", "boost is a Boost. Use it with add(...), hold(...) and amount()"),
        ("if p.wait { return }", "", "wait is a Countdown. Use it with start(...) and finished()"),
        ("if p.clock.within(3m) { return }", "", "within needs Seconds, but this is Distance"),
        ("p.boost.add(\"dash\", 1.5)", "", "add takes 3 values, not 2"),
        ("p.busy.hold()", "", "hold lasts until the function ends, so it only works inside an async fn"),
        ("p.boost.hold(\"dash\", 1.5)", "", "hold lasts until the function ends, so it only works inside an async fn"),
        ("p.busy = true", "", "busy is a Flag. Use it with hold() and is_on()"),
        ("if p.busy { return }", "", "busy is a Flag. Use it with hold() and is_on()"),
        ("needs(me)", "", "needs only works inside an async fn"),
        ("", "async fn f(me: Handle<Player>) {\nneeds()\n}", "needs takes 1 value, not 0"),
        (
            "",
            "async fn f(me: Handle<Player>) {\nvar p = me.get() else { return }\nneeds(p)\n}",
            "needs takes a handle, but this is Player",
        ),
        ("body.run(input.direction * p.tuning.size)", "", "run needs Velocity3, but this is Displacement3"),
        ("body.gravity = 20mps", "", "This needs Acceleration, but this is Speed"),
        ("body.on_ground = true", "", "CharacterBody cannot be changed here"),
        ("body.slide(Vec3(1.0, 0.0, 0.0) * 1m, 1s)", "", "slide takes time. Write \"await\" in front of it"),
        ("let s = body.slide(Vec3(1.0, 0.0, 0.0) * 1m, 1s)", "", "slide takes time. Write \"await\" in front of it"),
        ("await body.slide(Vec3(1.0, 0.0, 0.0) * 1m, 1s)", "", "\"await\" only works inside an async fn"),
        ("", "fn f(c: Stopwatch) { }", "A Stopwatch belongs to an object. Pass a handle to that object"),
        ("", "struct Q { c: Stopwatch = 1s }", "A Stopwatch starts by itself, so it needs no starting value"),
        ("", "@tuning struct Q { c: Boost }", "Tuning holds plain values. Put this Boost in the object that uses it"),
        (
            "let q = me.get() else { return }\nq.clock.restart()",
            "",
            "restart changes this object, so declare it with \"var\"",
        ),
        (
            "",
            "async fn f(me: Handle<Player>) {\nvar p = me.get() else { return }\nawait sleep(1s)\np.clock.restart()\n}",
            "p came from .get() before an await, so it may be gone. Call .get() again",
        ),
    ] {
        assert_eq!(refused(update, more), why, "{update} {more}");
    }
}

#[test]
fn a_speed_that_is_not_a_number_stops_one_player_and_says_so() {
    let mut p = Play::new("if input.jump.pressed { body.velocity.x = 1mps / 0.0 }\nbody.velocity.z = 60mps", "");
    let bo = p.v.spawn("Player", "Bo", 1).unwrap();
    let jump = |object, flags| Input { object, move_x: 0.0, move_y: 0.0, flags: flags | ON_GROUND };
    let moves = p.v.tick(&[jump(p.ada, JUMP), jump(bo, 0)]).unwrap();
    assert!(moves.len() == 1 && moves[0].host_id == 1 && moves[0].dz == 1.0);
    assert_eq!(p.said(), ["Ada cannot move, because its velocity or gravity is not a number"]);
    assert_eq!(p.tick(0.0, 0)[2], 2.0); // in the next tick both of them move again
}

#[test]
fn a_duration_that_makes_no_sense_is_a_fault_with_its_line() {
    let mut p = Play::new("p.wait.start(1s / 0.0)", "");
    p.tick(0.0, 0);
    assert_eq!(p.said(), ["update stopped at line 17: This duration is too long"]);
}
