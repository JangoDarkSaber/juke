//! What the native compiler takes, what it refuses and what it says about that, and what happens when code goes wrong.
use juke::{Input, Link, Options, Refusal, Value, World, check::check};

fn world(src: &str) -> World {
    sized(src, 64)
}
fn sized(src: &str, max_tasks: u32) -> World {
    World::new(src, Options { max_tasks, ..Default::default() })
        .unwrap_or_else(|e| panic!("line {}: {}", e.line, e.message))
}
fn run(w: &mut World, ticks: u32) {
    for _ in 0..ticks {
        assert!(w.tick(&[]))
    }
}
fn num(w: &World, who: Link, field: &str) -> f32 {
    let Some(Value::Num(v)) = w.get(who, field) else { panic!("{field}") };
    v
}
fn is_on(w: &World, who: Link, field: &str) -> bool {
    let Some(Value::Bool(v)) = w.get(who, field) else { panic!("{field}") };
    v
}
fn said(w: &mut World) -> Vec<String> {
    std::iter::from_fn(|| w.next_message()).map(|m| m.text).collect()
}
fn why(w: &mut World) -> Vec<String> {
    std::iter::from_fn(|| w.next_ending()).map(|m| m.text).collect()
}

/// One guard, two kinds of enemy, and one `Health` that both have. Flags are looked at by `see`, because only code
/// can ask whether an effect is on.
const GUARDS: &str = "
part Health {
    tuning { max = 100 }
    amount = max
    stunned: Flag
    speed: Boost
    is_stunned = false
    pace = 1

    function hurt(damage: number) { amount -= damage }
    function see() {
        is_stunned = stunned.is_on()
        pace = speed.amount()
    }
}
object Mage {
    health: Health
    on update { health.see() }
}
object Wolf {
    health: Health(max: 60)
    on update { health.see() }
}
object Guard {
    tuning {
        wind_up = 0.5s
        damage = 10
    }
    target: Health?
    wants_attack = false
    eyes_glow: Flag
    glows = false
    hits = 0
    other: Health?
    function look() {
        target = none
        return true
    }
    function find() {
        if glows { return none }
        if target { return target }
        return other
    }

    on update {
        glows = eyes_glow.is_on()
        if wants_attack and target { start attack(target) }
        wants_attack = false
    }
    task attack(enemy: Health) {
        needs enemy
        eyes_glow.hold()
        enemy.stunned.hold()
        enemy.speed.hold(\"slow\", 0.5)
        wait wind_up
        enemy.hurt(damage)
        hits += 1
    }
}";
fn guards() -> (World, Link, Link, Link) {
    let mut w = world(GUARDS);
    let guard = w.spawn("Guard", "Guard", 0).unwrap();
    let mage = w.spawn("Mage", "Ada", 1).unwrap();
    let wolf = w.spawn("Wolf", "Grim", 2).unwrap();
    (w, guard, mage, wolf)
}
fn attack(w: &mut World, guard: Link, who: Link) {
    assert!(w.set(guard, "target", Value::Link(who)) && w.set(guard, "wants_attack", Value::Bool(true)));
    run(w, 1)
}

#[test]
fn one_part_works_the_same_in_every_object() {
    let (mut w, guard, mage, wolf) = guards();
    assert_eq!((num(&w, mage, "health.amount"), num(&w, wolf, "health.amount")), (100.0, 60.0));
    for who in [mage, wolf] {
        let before = num(&w, who, "health.amount");
        attack(&mut w, guard, who);
        run(&mut w, 1);
        assert!(is_on(&w, who, "health.is_stunned") && num(&w, who, "health.pace") == 0.5 && is_on(&w, guard, "glows"));
        run(&mut w, 31);
        assert!(
            !is_on(&w, who, "health.is_stunned") && num(&w, who, "health.pace") == 1.0 && !is_on(&w, guard, "glows")
        );
        assert_eq!(num(&w, who, "health.amount"), before - 10.0);
    }
    assert_eq!(num(&w, guard, "hits"), 2.0);
    assert!(said(&mut w).is_empty() && why(&mut w).is_empty());
}

#[test]
fn whatever_ends_a_task_ends_what_it_held() {
    // stopped by someone who is gone, by its owner who is gone, and by itself once it is started again
    let (mut w, guard, mage, wolf) = guards();
    attack(&mut w, guard, mage);
    run(&mut w, 5);
    assert!(w.despawn(mage) && !w.despawn(mage) && !w.exists(mage));
    run(&mut w, 1);
    assert!(!is_on(&w, guard, "glows") && w.live_tasks() == 0);
    assert_eq!(why(&mut w), ["attack on Guard stopped: Ada is gone"]);

    attack(&mut w, guard, wolf);
    run(&mut w, 5);
    attack(&mut w, guard, wolf);
    assert_eq!(why(&mut w), ["attack on Guard stopped: it was started again"]);
    for _ in 0..28 {
        assert!(is_on(&w, wolf, "health.is_stunned"), "an effect that is renewed has no gap");
        run(&mut w, 1)
    }
    assert!(w.despawn(guard));
    run(&mut w, 1);
    assert!(!is_on(&w, wolf, "health.is_stunned") && w.live_tasks() == 0 && num(&w, wolf, "health.amount") == 60.0);

    // someone new in the old place is someone else
    let (mut w, guard, mage, _) = guards();
    attack(&mut w, guard, mage);
    assert!(w.despawn(mage));
    let bo = w.spawn("Mage", "Bo", 3).unwrap();
    assert_eq!(bo.0 >> 32, mage.0 >> 32);
    assert!(w.set(guard, "target", Value::Link(mage)) && w.set(guard, "wants_attack", Value::Bool(true)));
    run(&mut w, 60);
    assert_eq!((num(&w, bo, "health.amount"), num(&w, guard, "hits")), (100.0, 0.0));
}

/// Half of what a step does must never stay behind. Here that is the gem that would have been in two bags.
#[test]
fn a_step_that_fails_has_changed_nothing() {
    let src = "
object Bag {
    tuning { slow = 1s }
    gems = 5
    other: Bag?
    give = 0
    power: Boost
    glow: Flag
    glows = false
    pace = 1
    done = 0
    on update {
        glows = glow.is_on()
        pace = power.amount()
        if give == 1 and other {
            gems -= 1
            other.gems += 1
            power.add(\"fast\", 2, 9s)
            stop shine
            start hum()
            start rest()
            give = 0
            wrong()
            done += 1
        }
        if give == 2 { start trade() }
        give = 0
    }
    function wrong() { power.add(\"slow\", 0.5, slow * 100000000) }
    task shine() {
        glow.hold()
        wait 5s
    }
    task hum() { wait 5s }
    task trade() {
        start shine()
        wait 0.1s
        gems -= 1
        if other {
            other.gems += 1
            other.power.add(\"fast\", 2, 9s)
        }
        stop shine
        start hum()
        start rest()
        wait slow * 100000000
    }
    task rest() { done += 5 }
}";
    for in_task in [false, true] {
        let mut w = world(src);
        let (a, b) = (w.spawn("Bag", "A", 0).unwrap(), w.spawn("Bag", "B", 1).unwrap());
        let c = w.spawn("Bag", "C", 2).unwrap();
        assert!(w.set(a, "other", Value::Link(b)));
        assert!(w.set(a, "give", Value::Num(2.0)));
        run(&mut w, 4);
        assert!(is_on(&w, a, "glows"));
        if in_task {
            run(&mut w, 6);
            assert_eq!(why(&mut w), ["trade on A stopped: an error at line 46: This duration is too long"]);
            assert_eq!(said(&mut w), ["trade stopped at line 46: This duration is too long"]);
        } else {
            assert!(w.set(a, "give", Value::Num(1.0)) && w.set(c, "give", Value::Num(3.0)));
            run(&mut w, 1);
            assert_eq!(said(&mut w), ["Bag.update stopped at line 29: This duration is too long"]);
            assert!(why(&mut w).is_empty(), "nothing ended, because the line that stopped it never counted");
            assert_eq!((num(&w, a, "give"), num(&w, c, "give")), (1.0, 0.0), "the others have their turn as always");
        }
        assert_eq!((num(&w, a, "gems"), num(&w, b, "gems"), num(&w, a, "done")), (5.0, 5.0, 0.0));
        assert_eq!(w.live_tasks(), if in_task { 1 } else { 2 }, "shine goes on, and the others never started");
        run(&mut w, 1);
        assert!(is_on(&w, a, "glows") && num(&w, a, "pace") == 1.0 && num(&w, b, "pace") == 1.0);
    }
}

#[test]
fn functions_that_never_end_are_stopped() {
    let src = "
object Lost {
    n = 0
    deep = 0
    on update {
        n += 1
        if deep == 1 { n += down(1000) }
        if deep == 2 { n += wide(30) }
        if deep == 3 { n += down(50) }
    }
    function down(x: number) {
        if x <= 0 { return 0 }
        return 1 + down(x - 1)
    }
    function wide(x: number) {
        if x <= 0 { return 0 }
        return wide(x - 1) + wide(x - 1)
    }
}";
    let mut w = world(src);
    let l = w.spawn("Lost", "L", 0).unwrap();
    for (deep, n, text) in [
        (1.0, 0.0, "Lost.update stopped at line 11: Too many nested calls"),
        (2.0, 0.0, "Lost.update stopped at line 15: This ran too long and was stopped"),
        (3.0, 51.0, ""),
        (0.0, 52.0, ""),
    ] {
        assert!(w.set(l, "deep", Value::Num(deep)));
        run(&mut w, 1);
        assert_eq!(num(&w, l, "n"), n);
        assert_eq!(said(&mut w), if text.is_empty() { vec![] } else { vec![text] });
    }
}

#[test]
fn too_many_tasks_are_an_error_with_a_line() {
    let src = "
object Drum {
    n = 0
    on update {
        n += 1
        start roll()
    }
    task roll() { wait 1s }
}";
    let mut w = sized(src, 2);
    let all: Vec<_> = ["A", "B", "C"].iter().map(|n| w.spawn("Drum", n, 0).unwrap()).collect();
    run(&mut w, 3);
    assert_eq!(w.live_tasks(), 2);
    assert_eq!(all.iter().map(|d| num(&w, *d, "n")).collect::<Vec<_>>(), [3.0, 3.0, 0.0]);
    assert_eq!(said(&mut w), ["Drum.update stopped at line 6: Too many tasks are running at once"]);
}

/// The left side is worked out first, and keeps its value whatever the right side does.
#[test]
fn everything_happens_in_the_order_in_which_it_is_written() {
    let src = "
object Sum {
    a = 1
    b = 0
    c = 0
    d = 0
    e = 0
    on update {
        b = a + twice()
        a += twice()
        c = twice() - a
        if a > 1000 and twice() > 0 { c = 0 }
        if a > 0 or twice() > 0 { d = a }
        e = max(a, twice())
    }
    function twice() {
        a = a * 2
        return a
    }
}";
    let mut w = world(src);
    let s = w.spawn("Sum", "S", 0).unwrap();
    run(&mut w, 1);
    // a: 1, 2 | 2 + 4 = 6 | 12 | 12 | 12, 24
    assert_eq!(["a", "b", "c", "d", "e"].map(|f| num(&w, s, f)), [24.0, 3.0, 0.0, 12.0, 24.0]);
}

#[test]
fn objects_keep_their_order_when_others_come_and_go() {
    let src = "
object Bell { on update { say(\"bell\") } }
object Horn {
    first = 0
    next: Horn?
    on update {
        if next { next.first = first + 1 }
    }
}";
    let mut w = world(src);
    let mut all: Vec<_> = (0..5).map(|_| w.spawn("Horn", "H", 0).unwrap()).collect();
    assert!(w.despawn(all[1]) && w.despawn(all[3]));
    all[1] = w.spawn("Horn", "new", 0).unwrap();
    all[3] = w.spawn("Horn", "new", 0).unwrap();
    all = [0, 2, 4, 1, 3].map(|i| all[i]).to_vec();
    for i in 0..4 {
        assert!(w.set(all[i], "next", Value::Link(all[i + 1])))
    }
    run(&mut w, 1);
    // everyone finds what the one before has just written, so the turns went by age
    assert_eq!(all.iter().map(|h| num(&w, *h, "first")).collect::<Vec<_>>(), [0.0, 1.0, 2.0, 3.0, 4.0]);
    assert!(w.spawn("Drum", "D", 0).is_none() && !w.tick(&[Input::new(Link(7), 0.0, 0.0, true, false, false)]));
}

fn message(src: &str) -> String {
    let e = check(src).expect_err(src);
    format!("{}: {}", e.at.line, e.message)
}
const DOGS: &str = "
part Health {
    tuning {
        most = 100
        least = 1
    }
    left = most
    function sum() { return left }
}
part Coin {
    worth = 1
    function cost() { return worth }
}
object Dog {
    tuning { speed = 1 }
    body: Body
    health: Health
    age = 0
    way: Direction
    coins: list of Coin
    friend: Dog?
    on update {
        HERE
    }
    function f() { return 1 }
    function g(x: number) {
        x += 1                              // a parameter is a local
        return x
    }
    function heading() { return way }
    function me() { return self }
}";

/// What a call gives back has no name, so nobody could ever see a change to it.
#[test]
fn what_a_call_gives_back_cannot_be_changed() {
    for line in [
        "f() = 3",
        "f() += 3",
        "g(1) = 3",
        "self.f() = 3",
        "heading().x = 1",
        "heading() = vec(1, 2, 3)",
        "health.sum() = 3",
        "coins[0].cost() = 3",
        "if friend { friend.f() = 3 }",
        "max(age, 1) = 3",
        "coins.count = 3",
    ] {
        assert_eq!(message(&DOGS.replace("HERE", line)), "23: this cannot be changed", "{line}");
    }
    // but somebody whom a call gives back is there, and what a call has given to a name belongs to that name
    let line = "me().age = f()
        let n = f()
        n += 2
        let v = heading()
        v.x = n
        way = v
        me().age += g(5)";
    let mut w = world(&DOGS.replace("HERE", line));
    let dog = w.spawn("Dog", "Rex", 1).unwrap();
    assert!(w.tick(&[]));
    assert_eq!((w.get(dog, "age"), w.get(dog, "way.x")), (Some(Value::Num(7.0)), Some(Value::Num(3.0))));
}

/// Nobody could say which of the two is meant.
#[test]
fn a_value_is_given_once() {
    for (line, name) in [
        ("make Dog(age: 1, age: 2)", "age"),
        ("make Dog(age: 1, speed: 2, age: 1)", "age"),
        ("make Dog(speed: 1, speed: 1) at body.place", "speed"),
        ("let d = make Dog(friend: self, friend: none)", "friend"),
        ("coins.add(Coin(worth: 1, worth: 2))", "worth"),
        ("coins[0] = Coin(worth: 1, worth: 2)", "worth"),
    ] {
        assert_eq!(message(&DOGS.replace("HERE", line)), format!("23: {name} is given twice"), "{line}");
    }
    let fine = DOGS.replace("HERE", "make Dog(age: 1, speed: 2)");
    check(&fine).unwrap();
    for (from, to, name) in [
        ("health: Health", "health: Health(most: 5, most: 6)", "most"),
        ("health: Health", "health: Health(most: 5, least: 1, most: 5)", "most"),
        ("body: Body", "body: Body(radius: 1m, radius: 2m)", "radius"),
        ("body: Body", "body: Body(gravity: 1m/s^2, radius: 1m, gravity: 1m/s^2)", "gravity"),
    ] {
        let why = message(&fine.replace(from, to));
        assert!(why.ends_with(&format!(": {name} is given twice")), "{to}: {why}");
    }
}

#[test]
fn mistakes_are_found_before_the_game_runs() {
    let in_update = |line: &str| {
        message(&GUARDS.replace("        glows = eyes_glow.is_on()", &format!("        {line}")))
            .split_once(": ")
            .expect("line")
            .1
            .to_string()
    };
    let in_task = |line: &str| {
        message(&GUARDS.replace("        hits += 1", &format!("        {line}")))
            .split_once(": ")
            .expect("line")
            .1
            .to_string()
    };
    for (got, want) in [
        (in_update("target.hurt(5)"), "target may be missing. Check it first with \"if target\""),
        // what is certain in one place is not certain in another
        (
            in_update("if target and look() { target.hurt(1) }"),
            "target may be missing. Check it first with \"if target\"",
        ),
        (
            in_update("if target { look()\n target.hurt(1) }"),
            "target may be missing. Check it first with \"if target\"",
        ),
        (
            in_update("if target { target = other\n target.hurt(1) }"),
            "target may be missing. Check it first with \"if target\"",
        ),
        (
            in_task("if hits > 5 { needs other }\n if other { wait 1s\n other.hurt(1) }"),
            "other may be missing. Check it first with \"if other\"",
        ),
        (
            in_task("let e = other\n if hits > 5 { needs e }\n if e { wait 1s\n e.hurt(1) }"),
            "e may be missing. Check it first with \"if e\"",
        ),
        (
            in_update("find().hurt(1)"),
            "find may find nobody. Keep what it gives back with \"let\", and check that first",
        ),
        (in_update("hits += 1s"), "cannot add a plain number and a time"),
        (in_update("hits = wind_up"), "hits needs a plain number, but this is a time"),
        (in_update("damage = 5"), "damage is a tuning value. Code can read it, but not change it"),
        (in_update("wait 1s"), "only a task can wait"),
        (in_update("attack(target)"), "attack takes time. Write \"start attack(...)\" to begin it and go on"),
        (in_update("start attack(target)"), "target may be missing. Check it first with \"if target\""),
        (in_update("eyes_glow.hold()"), "hold lasts until the task ends, so it only works in a task"),
        (in_update("glows = eyes_glow"), "eyes_glow is a Flag. Use it with hold() and is_on()"),
        (in_update("glows = hits"), "glows needs yes or no, but this is a plain number"),
        (in_update("if hits { glows = true }"), "a yes or no is needed here, but this is a plain number"),
        (in_update("hit += 1"), "hit is not defined"),
        (in_update("let hits = 1"), "hits already means something here"),
        (in_update("target = self"), "target needs a Health, but this is a Guard, and that has none"),
        (in_update("return 5"), "only a function can give something back"),
        (in_task("start attack(enemy, 1)"), "attack takes 1 value, not 2"),
        (
            message(&GUARDS.replace("        needs enemy\n", "        enemy.hurt(1)\n")),
            "51: enemy may be gone by now, because time has passed. Write \"needs enemy\" to end with it, or check \"if enemy\"",
        ),
        (message("object A {\n    x = 1\n    x = 2\n}"), "3: x already means something in A"),
        (
            message("object A {\n    b: B\n}\nobject B {\n    n = 1\n}"),
            "2: B is an object, so this can only be a link to one: B?",
        ),
        (message("part P {\n    p: P\n}\nobject A {\n    p: P\n}"), "1: P contains itself"),
        (message("object A {\n    on update {\n        let x = 1 m\n    }\n}"), "3: "),
        (message("object A {\n    function f() {\n        if true { return 1 }\n    }\n}"), "2: "),
    ] {
        assert!(got.starts_with(want.trim_end()), "\n{got}\n{want}")
    }
}

/// Whoever was there stays certain as long as nothing in between can change the field that leads to them.
#[test]
fn a_call_only_casts_doubt_on_what_it_can_change() {
    let game = |line: &str| {
        format!(
            "object Dog {{
    ball: Ball?
    friend: Dog?
    steps = 0
    nose: Nose
    on update {{
        if ball and friend and nose.lead {{
            {line}
            ball.worth += 1
            nose.lead.worth += 1
        }}
    }}
    function walk() {{ steps += 1 }}
    function run() {{ for each i in 1 to 3 {{ walk() }} }}
    function lose() {{ ball = none }}
    function play() {{
        run()
        if steps > 3 {{ return min(steps, tired()) }}
        return 0
    }}
    function tired() {{
        lose()
        return 1
    }}
}}
part Nose {{
    lead: Ball?
    function sniff() {{ lead = none }}
}}
object Ball {{ worth = 0 }}"
        )
    };
    for fine in ["walk()", "run()", "steps = 0", "friend = none", "friend.friend = self", "friend.run()"] {
        assert!(check(&game(fine)).is_ok(), "{fine}");
    }
    for (line, who) in [
        ("lose()", "ball"),
        ("play()", "ball"),
        ("if play() > 1 { steps = 1 }", "ball"),
        ("ball = none", "ball"),
        ("self.ball = none", "ball"),
        ("if self.ball { lose()\n self.ball.worth += 1 }", "self.ball"),
        // the friend can be the dog itself
        ("friend.lose()", "ball"),
        ("friend.ball = none", "ball"),
        ("nose.sniff()", "nose.lead"),
        ("friend.nose.sniff()", "nose.lead"),
        ("friend.nose.lead = none", "nose.lead"),
    ] {
        let Err(e) = check(&game(line)) else { panic!("{line}") };
        assert!(e.message.starts_with(&format!("{who} may be missing")), "{line}: {}", e.message);
    }
}

/// An unrelated function with the same name cannot change the link we just checked.
#[test]
fn a_call_uses_the_function_on_its_receiver() {
    let bell = "object Bell {
    other: Bell?
    function knock() { other = none }
}";
    let door = "object Door {
    other: Door?
    knocks = 0
    on update { TEST }
    function knock() {
        CHANGE
        return true
    }
    function twice() { return knock() and self.knock() }
    function relay(d: Door) { return d.knock() }
}";
    for test in [
        "if other { other.knock()\n other.knocks += 1 }",
        "if self.other { self.other.knock()\n other.knocks += 1 }",
        "if other { let d = other\n d.knock()\n other.knocks += 1 }",
        "if other and other.knock() { other.knocks += 1 }",
        "if not other or not other.knock() { return }\n other.knocks += 1",
        "if other { twice()\n other.knocks += 1 }",
        "if other and relay(other) { other.knocks += 1 }",
        "if other { if true and twice() { return }\n other.knocks += 1 }",
    ] {
        let door = door.replace("TEST", test);
        for game in [door.clone(), format!("{door}\n{bell}"), format!("{bell}\n{door}")] {
            check(&game.replace("CHANGE", "knocks += 1")).unwrap_or_else(|e| panic!("{test}: {}", e.message));
            let e = check(&game.replace("CHANGE", "other = none")).unwrap_err();
            assert!(e.message.starts_with("other may be missing"), "{test}: {}", e.message);
        }
    }
}

#[test]
fn the_same_part_can_answer_for_several_kinds() {
    let game = "part Hinge {
    other: Door?
    function knock() { CHANGE }
}
object Door {
    hinge: Hinge
    knocks = 0
    function ask(h: Hinge) {
        if h.other {
            h.knock()
            h.other.knocks += 1
        }
    }
}
object Chest { hinge: Hinge }
object Bell {
    other: Bell?
    function knock() { other = none }
}";
    check(&game.replace("CHANGE", "if other { other.knocks += 1 }")).unwrap();
    let e = check(&game.replace("CHANGE", "other = none")).unwrap_err();
    assert!(e.message.starts_with("h.other may be missing"), "{}", e.message);
}

/// A call back into a function still being checked must account for a write further down.
#[test]
fn a_recursive_call_sees_later_writes_on_its_own_kind() {
    let game = "object Door {
    other: Door?
    knocks = 0
    function visit(n: number) {
        if n > 0 and other {
            CALL
            other.knocks += 1
        }
        knock()
    }
    function again(d: Door, n: number) { d.visit(n) }
    function knock() { CHANGE }
}
object Bell {
    other: Bell?
    function knock() { other = none }
    function visit(n: number) { other = none }
}";
    for call in [
        "visit(n - 1)",
        "other.visit(n - 1)",
        "self.other.visit(n - 1)",
        "let d = other\n d.visit(n - 1)",
        "again(other, n - 1)",
    ] {
        let game = game.replace("CALL", call);
        check(&game.replace("CHANGE", "knocks += 1")).unwrap();
        let e = check(&game.replace("CHANGE", "other = none")).unwrap_err();
        assert!(e.message.starts_with("other may be missing"), "{call}: {}", e.message);
    }
}

/// Wherever the later write is, and however the function gets there.
#[test]
fn a_recursive_call_sees_a_later_write_wherever_it_is() {
    let game = "object Door {
    other: Door?
    knocks = 0
    function visit(n: number) {
        if n > 0 and other {
            CALL
            other.knocks += 1
        }
        LATER
    }
    function again(d: Door, n: number) {
        d.visit(n)
        d.knock()
    }
    function knock() { CHANGE }
}
object Bell {
    other: Bell?
    function knock() { other = none }
}";
    for (call, later, is_known) in [
        ("again(other, n - 1)", "knocks = 0", true),
        ("visit(n - 1)", "if n > 9 { knocks = 0 } else { knock() }", true),
        ("visit(n - 1)", "while n > 9 { knock() }", true),
        ("visit(n - 1)", "for each i in 1 to 2 { knock() }", true),
        // whom something local leads to is not known yet, so everybody with this function counts, the bell too
        ("visit(n - 1)", "if other { let d = other\n d.knock() }", false),
    ] {
        let game = game.replace("CALL", call).replace("LATER", later);
        assert_eq!(check(&game.replace("CHANGE", "knocks += 1")).is_ok(), is_known, "{call}, {later}");
        let e = check(&game.replace("CHANGE", "other = none")).unwrap_err();
        assert!(e.message.starts_with("other may be missing"), "{call}, {later}: {}", e.message);
    }
}

/// Every field has its own name, whether `self` is written or not. What a call gives back has none, because the next call
/// can give back somebody else.
#[test]
fn only_what_was_checked_is_certain() {
    let door = |test: &str| {
        let game = "part Hinge {
    other: Door?
    last: Door?
    function use() { PART }
}
object Door {
    a: Door?
    b: Door?
    other: Door?
    hinge: Hinge
    knocks = 0
    function same(d: Door) { return d }
    on update {
        if a and b { TEST }
        hinge.use()
    }
}";
        let (part, test) = test.split_once("part: ").map_or(("", test), |(_, p)| (p, ""));
        check(&game.replace("PART", part).replace("TEST", test))
    };
    for fine in [
        "if self.other { other.knocks += 1 }",
        "if other { self.other.knocks += 1 }",
        "if self.hinge.other { hinge.other.knocks += 1 }",
        "part: if self.other { other.knocks += 1 }",
        "part: if other { self.other.knocks += 1 }",
        "same(a).knocks += 1",
        "same(a).other = b",
        "let x = same(a).other\n if x { x.knocks += 1 }",
    ] {
        door(fine).unwrap_or_else(|e| panic!("{fine}: {}", e.message));
    }
    for (line, who) in [
        ("if self.other { self.hinge.other.knocks += 1 }", "self.hinge.other"),
        ("if self.hinge.other { self.other.knocks += 1 }", "self.other"),
        ("part: if self.other { self.last.knocks += 1 }", "self.last"),
        ("if same(a).other { same(b).other.knocks += 1 }", "same.other"),
        ("if same(a).other { same(a).other.knocks += 1 }", "same.other"),
        ("if same(a).other { a.other.knocks += 1 }", "a.other"),
        ("if same(a).hinge.other { same(b).hinge.other.knocks += 1 }", "same.hinge.other"),
        ("if other { same(a).other = none\n other.knocks += 1 }", "other"),
    ] {
        let e = door(line).expect_err(line);
        assert!(e.message.starts_with(&format!("{who} may be missing")), "{line}: {}", e.message);
    }
}

/// Code that is only half written, or wrong in some way, gets a message. It never brings the compiler down.
#[test]
fn broken_code_never_breaks_the_compiler() {
    let mut seed = 0x1234_5678_9abc_def1u64;
    let mut below = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 11) as usize % n
    };
    let player = include_str!("../examples/player.jk");
    let words: Vec<&str> = GUARDS
        .split_inclusive([' ', '\n', '(', ')', '.'])
        .chain(player.split_inclusive([' ', '\n', '(', ')', '.']))
        .collect();
    let (mut fine, mut wrong) = (0, 0);
    for i in 0..20_000 {
        let src = [GUARDS, player][i % 2];
        let mut parts: Vec<&str> = src.split_inclusive([' ', '\n', '(', ')', '.']).collect();
        for _ in 0..1 + below(3) {
            if parts.is_empty() {
                break;
            }
            let at = below(parts.len());
            match below(4) {
                0 => {
                    parts.remove(at);
                }
                1 => parts.insert(at, words[below(words.len())]),
                2 => parts[at] = words[below(words.len())],
                _ => parts.truncate(at.max(1)),
            }
        }
        match check(&parts.concat()) {
            Ok(p) => {
                juke::c::write(&p, "x");
                fine += 1
            }
            Err(e) => {
                assert!(!e.message.is_empty() && e.at.line > 0);
                wrong += 1
            }
        }
    }
    assert!(fine > 100 && wrong > 10_000, "{fine} {wrong}");
    // very deep code is refused, and does not use up the stack
    for deep in ["(", "-", "not ", "if true {\n"] {
        assert!(check(&format!("object A {{\n on update {{\n let x = {}", deep.repeat(100_000))).is_err())
    }
}

#[test]
fn live_edits_keep_the_game_and_refuse_what_does_not_fit() {
    let (mut w, guard, mage, _) = guards();
    attack(&mut w, guard, mage);
    run(&mut w, 1);
    assert!(w.tune(guard, "damage", Some(3.0)));
    let edit = |a: &str, b: &str| {
        assert!(GUARDS.contains(a));
        GUARDS.replace(a, b)
    };
    // a new number, a new field and a new kind arrive at once, and the task that is running finishes as it began
    let next = edit("wind_up = 0.5s", "wind_up = 0.1s")
        .replace("damage = 10", "damage = 20")
        .replace("    hits = 0", "    hits = 0\n    luck = 7")
        + "\nobject Bear {\n    health: Health\n}";
    w.reload(&next).unwrap_or_else(|e| panic!("{}", e.message));
    assert_eq!((w.tuning(guard, "wind_up"), w.tuning(guard, "damage")), (Some((0.1, false)), Some((3.0, true))));
    assert_eq!(num(&w, guard, "luck"), 7.0);
    let bear = w.spawn("Bear", "Bruin", 5).unwrap();
    run(&mut w, 5);
    assert!(is_on(&w, guard, "glows"), "0.5 seconds, as when it started");
    run(&mut w, 30);
    assert_eq!((num(&w, mage, "health.amount"), num(&w, guard, "hits")), (97.0, 1.0));
    assert!(w.tune(guard, "damage", None));
    attack(&mut w, guard, bear);
    run(&mut w, 7);
    assert_eq!(num(&w, bear, "health.amount"), 80.0);

    // someone who has lost the part is nobody to those who look for it
    w.reload(&next.replace("object Bear {\n    health: Health\n}", "object Bear {\n    honey = 1\n}")).unwrap();
    attack(&mut w, guard, bear);
    run(&mut w, 7);
    assert!(num(&w, guard, "hits") == 2.0 && num(&w, bear, "honey") == 1.0 && said(&mut w).is_empty());
    w.reload(&next).unwrap();

    // what does not fit is refused as a whole
    let refused = |w: &mut World, src: &str| w.reload(src).expect_err("refused");
    attack(&mut w, guard, mage);
    let e = refused(&mut w, &next.replace("    hits = 0\n", "").replace("        hits += 1\n", ""));
    assert_eq!(
        e.message,
        "Guard.hits is still used by \"attack\", which is running on Guard. Save again when it finishes"
    );
    assert_eq!((e.task.as_str(), e.owner.as_str(), e.field.as_str()), ("attack", "Guard", "Guard.hits"));
    let e = refused(&mut w, &next.replace("    luck = 7", "    luck = 7m"));
    assert_eq!(
        (e.message.as_str(), e.line),
        ("Guard.luck changed from a plain number to a distance, which needs a migration", 34)
    );
    let e = refused(&mut w, &next.replace("object Bear", "object Lion"));
    assert_eq!(e.message, "Bear is still used by objects in the level");
    let Refusal { code: true, line: 57, message, .. } = refused(&mut w, &next.replace("(damage)", "(damge)")) else {
        panic!()
    };
    assert_eq!(message, "damge is not defined");
    let hash = w.hash();
    w.reload(&next).unwrap();
    assert_eq!(hash, w.hash(), "saving the same code again changes nothing");
    run(&mut w, 10);
    assert_eq!(num(&w, guard, "hits"), 3.0);
    w.reload(&next.replace("    hits = 0\n", "").replace("        hits += 1\n", ""))
        .unwrap_or_else(|e| panic!("{}", e.message));
    assert!(w.get(guard, "hits").is_none());
    run(&mut w, 10);
    assert!(said(&mut w).is_empty());
}

/// An older task starts tasks in their older form. So what those use has to stay as well.
#[test]
fn a_live_edit_also_waits_for_tasks_that_a_task_will_start() {
    let src = "
object Bomb {
    fuse = 3
    sparks = 0
    on update {
        if fuse == 3 { start burn() }
        fuse -= 1
    }
    task burn() {
        wait 0.1s
        start explode()
    }
    task explode() { sparks = 100 }
}";
    let mut w = world(src);
    let b = w.spawn("Bomb", "Bomb", 0).unwrap();
    run(&mut w, 2);
    let next = src.replace("    sparks = 0\n", "").replace("sparks = 100", "fuse = 0");
    let e = w.reload(&next).expect_err("refused");
    assert_eq!(
        e.message,
        "Bomb.sparks is still used by \"burn\", which is running on Bomb. Save again when it finishes"
    );
    run(&mut w, 10);
    assert_eq!(num(&w, b, "sparks"), 100.0);
    w.reload(&next).unwrap_or_else(|e| panic!("{}", e.message));
}

#[test]
fn the_same_inputs_give_the_same_game() {
    let play = || {
        let mut w = world(include_str!("../examples/player.jk"));
        let p = w.spawn("Player", "Ada", 1).unwrap();
        (0..300)
            .map(|t| {
                let i = Input::new(p, [1.0, 0.0, -0.7][t / 40 % 3], 0.3, t % 50 > 30, t % 37 == 0, t % 41 == 0);
                assert!(w.tick(&[i]));
                w.hash()
            })
            .collect::<Vec<_>>()
    };
    let first = play();
    assert_eq!(first, play());
    assert!(first.windows(2).all(|w| w[0] != w[1]));
}
