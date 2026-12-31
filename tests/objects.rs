//! Loops, lists, making and destroying objects, and touching: that they do what they say, in a fixed order, and that
//! nothing of them stays behind when a step fails.
use juke::{Event, Link, Options, Value, World, check::check};

fn world(src: &str) -> World {
    World::new(src, Options::default()).unwrap_or_else(|e| panic!("line {}: {}", e.line, e.message))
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
fn set(w: &mut World, who: Link, field: &str, v: f32) {
    assert!(w.set(who, field, Value::Num(v)), "{field}")
}
fn link(w: &World, who: Link, field: &str) -> Link {
    let Some(Value::Link(v)) = w.get(who, field) else { panic!("{field}") };
    v
}
fn said(w: &mut World) -> Vec<String> {
    std::iter::from_fn(|| w.next_message()).map(|m| m.text).collect()
}
fn why(w: &mut World) -> Vec<String> {
    std::iter::from_fn(|| w.next_ending()).map(|m| m.text).collect()
}
/// The events of the last tick, in short.
fn events(w: &World) -> Vec<String> {
    let one = |e| match e {
        Event::Made { kind, .. } => format!("+{kind}"),
        Event::Gone { .. } => "-".into(),
        Event::Cue { name, .. } => name,
    };
    w.events().into_iter().map(one).collect()
}

#[test]
fn loops_count_go_on_and_stop() {
    let src = "
object Sum {
    all = 0
    odd = 0
    steps = 0
    pairs = 0
    none_at_all = 0
    down = 10
    first = 0
    on update {
        for each i in 1 to 10 {
            all += i
            if i == 2 or i == 4 or i == 6 or i == 8 or i == 10 { continue }
            odd += i
        }
        while down > 0 {
            down -= 3
            steps += 1
        }
        for each i in 1 to 5 {
            for each j in 1 to 5 {
                if j > i { break }
                pairs += 1
            }
        }
        for each i in 1 to 0 { none_at_all += 1 }
        for each i in 0.5 to 3 { none_at_all += i / 1000 }
        first = find(7)
    }
    function find(what: number) {
        for each i in 1 to 100 {
            if i * i > what { return i }
        }
        return 0
    }
}";
    let mut w = world(src);
    let s = w.spawn("Sum", "S", 0).unwrap();
    run(&mut w, 1);
    let all = ["all", "odd", "steps", "pairs", "first"].map(|f| num(&w, s, f));
    assert_eq!((all, said(&mut w)), ([55.0, 25.0, 4.0, 15.0, 3.0], vec![]));
    assert!((num(&w, s, "none_at_all") - 0.0045).abs() < 1e-6, "0.5, 1.5 and 2.5");
}

#[test]
fn a_loop_in_a_task_can_wait() {
    let src = "
object Drum {
    beats = 0
    rests = 0
    go = true
    on update {
        if go {
            start roll(4)
            start hum()
        }
        go = false
    }
    task roll(count: number) {
        for each i in 1 to count {
            for each j in 1 to 2 {
                beats += i
                wait 0.1s
            }
        }
    }
    task hum() {
        while true {
            wait 0.5s
            rests += 1
            if rests == 3 { break }
        }
        rests += 100
    }
}";
    let mut w = world(src);
    let d = w.spawn("Drum", "D", 0).unwrap();
    let mut beats = vec![];
    for _ in 0..10 {
        run(&mut w, 6);
        beats.push(num(&w, d, "beats"))
    }
    assert_eq!(beats, [1.0, 2.0, 4.0, 6.0, 9.0, 12.0, 16.0, 20.0, 20.0, 20.0]);
    run(&mut w, 60);
    assert_eq!((num(&w, d, "rests"), w.live_tasks()), (103.0, 0));
}

const BAG: &str = "
object Gem { worth = 1 }
object Bag {
    gems: list of Gem
    numbers: list of distance
    spots: list of Place
    order = 0
    one: Gem?
    two: Gem?
    count = 0
    worth = 0
    has_one = false
    spot = 0m
    length = 0m
    zero = 0s
    pause: Countdown

    on update {
        if order == 1 and one { gems.add(one) }
        if order == 2 and one { gems.remove(one) }
        if order == 3 { gems.clear() }
        if order == 4 {
            // what happens to the list in the loop does not change what the loop goes through
            for each g in gems {
                if two { gems.add(two) }
                g.worth += 10
            }
        }
        if order == 5 {
            for each i in 1 to 50 { numbers.add(i * 1m) }
            for each i in 1 to 40 { numbers.remove(i * 1m) }
            spots.add(vec(1m, 2m, 3m))
            spots.add(vec(4m, 5m, 6m))
            if spots.has(vec(4m, 5m, 6m)) and not spots.has(vec(4m, 5m, 7m)) { spots.remove(vec(1m, 2m, 3m)) }
        }
        if order == 6 {
            if one { gems.remove(one) }
            gems.clear()
            for each i in 1 to 9 { if two { gems.add(two) } }
            numbers.clear()
            pause.start(1s / (order - 6))
        }
        order = 0
        count = gems.count
        worth = 0
        for each g in gems { worth += g.worth }
        has_one = false
        if one { has_one = gems.has(one) }
        spot = 0m
        for each s in spots { spot += s.x }
        length = 0m
        for each n in numbers { length += n }
    }
}";
#[test]
fn a_list_keeps_its_order_and_forgets_whoever_is_gone() {
    let mut w = world(BAG);
    let bag = w.spawn("Bag", "B", 0).unwrap();
    let gems: Vec<_> = (0..5).map(|_| w.spawn("Gem", "G", 0).unwrap()).collect();
    let order = |w: &mut World, order: f32, one: Link| {
        assert!(w.set(bag, "one", Value::Link(one)));
        set(w, bag, "order", order);
        run(w, 1);
        (num(w, bag, "count"), num(w, bag, "worth"), w.get(bag, "has_one") == Some(Value::Bool(true)))
    };
    for (i, g) in gems.iter().enumerate() {
        set(&mut w, *g, "worth", 10f32.powi(i as i32));
        assert_eq!(order(&mut w, 1.0, *g).0, i as f32 + 1.0)
    }
    assert_eq!(order(&mut w, 2.0, gems[1]), (4.0, 11101.0, false));
    assert_eq!(order(&mut w, 0.0, gems[3]), (4.0, 11101.0, true));
    assert!(w.despawn(gems[3]));
    let newcomer = w.spawn("Gem", "N", 0).unwrap();
    assert_eq!(newcomer.0 >> 32, gems[3].0 >> 32, "in the old place, and not in the list");
    assert_eq!(order(&mut w, 0.0, newcomer), (3.0, 10101.0, false));
    // a loop that adds to its own list ends, and an error puts everything back
    assert!(w.set(bag, "two", Value::Link(newcomer)));
    assert_eq!(order(&mut w, 4.0, newcomer), (6.0, 10134.0, true));
    order(&mut w, 5.0, gems[0]);
    let before = (num(&w, bag, "length"), num(&w, bag, "spot"));
    assert_eq!(before, ((41..=50).sum::<i32>() as f32, 4.0));
    order(&mut w, 6.0, gems[0]);
    assert_eq!(said(&mut w), ["Bag.update stopped at line 41: This duration is too long"]);
    set(&mut w, bag, "order", 0.0);
    run(&mut w, 1);
    assert_eq!((num(&w, bag, "count"), num(&w, bag, "worth"), num(&w, bag, "length")), (6.0, 10134.0, before.0));
    assert_eq!(order(&mut w, 3.0, gems[0]), (0.0, 0.0, false));
}

/// Whoever is made can be linked to and changed at once, and has the first turn in the next tick.
#[test]
fn somebody_new_acts_from_the_next_tick_on() {
    let src = "
object Nest {
    left = 2
    youngest: Bird?
    seen = 0
    others = 0
    on update {
        for each b in all(Bird) { others += 1 }
        if left > 0 {
            left -= 1
            for each b in all(Bird) { let c = make Bird(age: 100) }
            let b = make Bird(age: 5, speed: 3m/s, nest: self) at vec(left * 1m, 2m, 0m)
            b.height += 1m
            youngest = b
            start b.sing()
            seen = all(Bird).count
        }
    }
}
object Bird {
    tuning { speed = 1m/s }
    body: Body(radius: 0.5m)
    age = 0
    songs = 0
    height = 0m
    nest: Nest?
    on update {
        age += 1
        body.velocity.x = speed
        if age == 6 { cue(\"first flight\") }
    }
    task sing() {
        songs += 1
        wait 0.1s
        songs += 1
    }
}";
    let mut w = world(src);
    let nest = w.spawn("Nest", "N", 7).unwrap();
    run(&mut w, 1);
    let b = link(&w, nest, "youngest");
    let all = |w: &World, b| ["age", "songs", "height", "body.place.x", "body.place.y", "speed"].map(|f| num(w, b, f));
    assert_eq!(all(&w, b), [5.0, 0.0, 1.0, 1.0, 2.0, 3.0], "it is there, and has not had a turn yet");
    assert_eq!((events(&w), num(&w, nest, "seen"), w.moves().len()), (vec!["+Bird".into()], 1.0, 0));
    assert_eq!((w.tuning(b, "speed"), link(&w, b, "nest")), (Some((3.0, true)), nest));
    run(&mut w, 1);
    assert_eq!(all(&w, b), [6.0, 1.0, 1.0, 1.0 + 3.0 / 60.0, 2.0, 3.0]);
    // the second time there was one bird already, and a loop does not go through those who are made in it
    assert_eq!((events(&w), num(&w, nest, "seen")), (vec!["+Bird".into(), "+Bird".into(), "first flight".into()], 3.0));
    assert_eq!((num(&w, nest, "others"), w.moves().len()), (1.0, 1));
    run(&mut w, 1);
    assert_eq!((num(&w, nest, "others"), w.moves().len(), events(&w)), (4.0, 3, vec!["first flight".into()]));
}

/// A bullet starts exactly where it was made, even if whoever made it has given it a speed.
#[test]
fn a_bullet_is_seen_where_it_was_made_before_it_flies() {
    let src = "
object Gun {
    body: Body
    on update {
        if all(Bullet).count == 0 {
            let b = make Bullet at body.place + vec(1m, 0m, 0m)
            b.body.velocity = vec(60m/s, 0m/s, 0m/s)
        }
    }
}
object Bullet { body: Body }";
    let mut w = world(src);
    w.spawn("Gun", "Gun", 0).unwrap();
    run(&mut w, 1);
    let bullet = w.all("Bullet")[0];
    assert_eq!((num(&w, bullet, "body.place.x"), w.moves().len()), (1.0, 0));
    run(&mut w, 1);
    assert_eq!((num(&w, bullet, "body.place.x"), w.moves().len()), (2.0, 1));
}

/// As soon as the step that destroys somebody is over, that one is gone for everyone.
#[test]
fn whoever_is_destroyed_is_gone_at_once() {
    let src = "
object Bomb {
    go = false
    was_there = false
    is_there = false
    count = 0
    on update {
        if go {
            for each w in all(Wall) { if w.weak { destroy w } }
            // until this step is over, everyone is still here
            for each w in all(Wall) { count += 1 }
        }
        go = false
    }
}
object Watcher {
    wall: Wall?
    walls = 0
    sees = true
    on update {
        walls = all(Wall).count
        sees = false
        if wall { sees = true }
        if not watching.is_on() and wall { start watch(wall) }
    }
    watching: Flag
    task watch(who: Wall) {
        needs who
        watching.hold()
        wait 9s
    }
}
object Wall {
    weak = false
    turns = 0
    on update { turns += 1 }
    task crumble() { wait 9s }
}
object Clean {
    go = false
    left = 3
    on update {
        if go {
            left -= 1
            destroy self
            start late()
            cue(\"still here\")
        }
    }
    task late() { left = 0 }
}";
    let mut w = world(src);
    let bomb = w.spawn("Bomb", "Bomb", 0).unwrap();
    let watcher = w.spawn("Watcher", "Watcher", 0).unwrap();
    let walls: Vec<_> = (0..4).map(|i| w.spawn("Wall", ["A", "B", "C", "D"][i], i as u64).unwrap()).collect();
    assert!(w.set(watcher, "wall", Value::Link(walls[1])));
    run(&mut w, 3);
    for i in [1, 2] {
        assert!(w.set(walls[i], "weak", Value::Bool(true)))
    }
    assert!(w.set(bomb, "go", Value::Bool(true)));
    run(&mut w, 1);
    assert_eq!(num(&w, bomb, "count"), 4.0);
    assert_eq!((num(&w, watcher, "walls"), w.get(watcher, "sees")), (2.0, Some(Value::Bool(false))));
    assert_eq!(why(&mut w), ["watch on Watcher stopped: B is gone"]);
    assert_eq!(walls.iter().map(|l| w.exists(*l)).collect::<Vec<_>>(), [true, false, false, true]);
    assert_eq!((num(&w, walls[0], "turns"), num(&w, walls[3], "turns")), (4.0, 4.0));
    let gone: Vec<_> = w
        .events()
        .into_iter()
        .filter_map(|e| if let Event::Gone { host_id, .. } = e { Some(host_id) } else { None })
        .collect();
    assert_eq!(gone, [1, 2]);
    // somebody who destroys itself finishes the step, and what it has just started never runs
    let c = w.spawn("Clean", "C", 9).unwrap();
    assert!(w.set(c, "go", Value::Bool(true)));
    run(&mut w, 1);
    assert_eq!((events(&w), w.exists(c), w.live_tasks()), (vec!["still here".into(), "-".into()], false, 0));
}

/// Turns that were still to come are left out, for everyone who can still have one.
#[test]
fn whoever_is_destroyed_has_no_more_turns() {
    let src = "
object Axe {
    go = false
    on update {
        cue(\"axe\")
        if go { for each t in all(Tree) { destroy t } }
    }
}
object Tree {
    on update { cue(\"leaf\") }
    task sway() {
        while true {
            wait 0s
            cue(\"sway\")
        }
    }
    on touch(tree: Tree) { }
    body: Body(radius: 1m)
    on_its_way = false
}
object Bird {
    on update {
        for each t in all(Tree) { start t.sway() }
    }
}";
    let mut w = world(src);
    let axe = w.spawn("Axe", "A", 0).unwrap();
    for kind in ["Tree", "Tree", "Bird"] {
        w.spawn(kind, kind, 0).unwrap();
    }
    run(&mut w, 2);
    assert_eq!(events(&w), ["axe", "leaf", "leaf"]);
    assert!(w.set(axe, "go", Value::Bool(true)));
    run(&mut w, 1);
    assert_eq!(events(&w), ["axe", "-", "-"]);
}

/// A loop goes over the list as it was when the loop began.
#[test]
fn a_list_can_change_while_a_loop_goes_over_it() {
    let src = "
object Row {
    numbers: list of number
    seen = 0
    on update {
        for each i in 1 to 5 { numbers.add(i) }
        for each n in numbers {
            seen = seen * 10 + n
            numbers.remove(n)
            if n < 3 { numbers.add(n + 6) }
        }
    }
}";
    let mut w = world(src);
    let row = w.spawn("Row", "R", 0).unwrap();
    run(&mut w, 1);
    assert_eq!(num(&w, row, "seen"), 12345.0);
    assert_eq!(w.list(row, "numbers").unwrap(), [7.0, 8.0].map(Value::Num));
}

/// Making, destroying, cues, lists and links, all in a step that fails in its last line.
#[test]
fn a_failing_step_has_made_and_destroyed_nobody() {
    let src = "
object Maker {
    order = 0
    mine: Ball?
    balls: list of Ball
    zero = 0
    pause: Countdown
    on update {
        if order > 0 {
            for each b in all(Ball) { destroy b }
            for each i in 1 to 200 {
                let b = make Ball(worth: i) at vec(i * 1m, 0m, 0m)
                b.friends.add(b)
                b.glow.add(\"new\", 2, 1s)
                balls.add(b)
                mine = b
                start b.roll()
            }
            cue(\"tada\")
            say(\"made\")
        }
        if order == 1 { pause.start(1s / zero) }
        order = 0
    }
}
object Ball {
    body: Body(radius: 1m)
    worth = 0
    friends: list of Ball
    glow: Boost
    task roll() { wait 1s }
}";
    let mut w = world(src);
    let m = w.spawn("Maker", "M", 0).unwrap();
    let old = w.spawn("Ball", "old", 0).unwrap();
    run(&mut w, 1);
    let mut twin = world(src);
    let (m2, _) = (twin.spawn("Maker", "M", 0).unwrap(), twin.spawn("Ball", "old", 0).unwrap());
    run(&mut twin, 1);
    for i in 0..5 {
        set(&mut w, m, "order", 1.0);
        run(&mut w, 1);
        assert!(w.exists(old) && w.live_tasks() == 0 && events(&w).is_empty() && link(&w, m, "mine") == Link(0), "{i}");
        set(&mut w, m, "order", 0.0);
        run(&mut twin, 1);
        assert_eq!(w.hash(), twin.hash(), "as if nothing had been tried");
    }
    assert_eq!(said(&mut w).last().unwrap(), "made");
    for (w, m) in [(&mut w, m), (&mut twin, m2)] {
        set(w, m, "order", 2.0);
        run(w, 1);
        assert_eq!((w.events().len(), w.live_tasks()), (202, 200));
    }
    assert!(!w.exists(old) && w.hash() == twin.hash());
}

/// Every way to change a list, with room to spare and without, each in a step that fails afterwards.
#[test]
fn a_failing_step_leaves_lists_as_they_were() {
    let src = "
object Bag {
    order = 0
    zero = 0
    numbers: list of number
    places: list of Place
    bags: list of Bag
    pause: Countdown
    on update {
        if order == 1 {
            for each i in 1 to 3 {
                numbers.add(i)
                places.add(vec(i * 1m, 0m, 0m))
                bags.add(self)
            }
            return
        }
        if order == 2 {
            numbers.add(9)
            places.add(vec(9m, 0m, 0m))
            bags.add(self)
        }
        if order == 3 {
            numbers.remove(1)
            places.remove(vec(1m, 0m, 0m))
            bags.remove(self)
        }
        if order == 4 {
            numbers.clear()
            places.clear()
            bags.clear()
            numbers.add(7)
        }
        if order == 5 {
            for each i in 1 to 100 {
                numbers.add(i)
                places.add(vec(0m, i * 1m, 0m))
                bags.add(self)
            }
        }
        if order > 1 { pause.start(1s / zero) }
    }
}";
    let mut w = world(src);
    let bag = w.spawn("Bag", "B", 0).unwrap();
    set(&mut w, bag, "order", 1.0);
    run(&mut w, 1);
    let look = |w: &World| ["numbers", "places", "bags"].map(|list| w.list(bag, list).unwrap());
    let before = look(&w);
    assert_eq!(before[0], [1.0, 2.0, 3.0].map(Value::Num));
    for order in 2..=5 {
        set(&mut w, bag, "order", order as f32);
        run(&mut w, 1);
        assert_eq!(look(&w), before, "{order}");
    }
    assert_eq!(said(&mut w).len(), 1, "the same error, told once");
}

/// An endless loop is an error of one step. Neither the game nor an editor may freeze.
#[test]
fn loops_that_never_end_are_stopped() {
    let src = "
object Stuck {
    how = 0
    n = 0
    all: list of number
    glow: Boost
    on update {
        n += 1
        while how == 1 { n += 1 }
        while how == 2 { make Stuck(how: 0) }
        while how == 3 { all.add(1) }
        while how == 4 { for each x in all { n += x } }
        while how == 5 { glow.add(\"x\", n, 1s) }
        while how == 6 { for each i in 1 to 100 { again(5) } }
    }
    function again(deep: number) { if deep > 0 { again(deep - 1) } }
    task wander() { while how == 7 { n += 1 } }
}
object Other {
    n = 0
    on update { n += 1 }
}
object Worker {
    n = 0
    on update { for each i in 1 to 10 { n += 1 } }
}";
    let make = |how: f32, stuck: usize| {
        let mut w = World::new(src, Options { max_objects: 5000, ..Default::default() })
            .unwrap_or_else(|e| panic!("{}", e.message));
        let all: Vec<_> = (0..stuck).map(|_| w.spawn("Stuck", "S", 0).unwrap()).collect();
        for s in &all {
            set(&mut w, *s, "how", how)
        }
        let (o, x) = (w.spawn("Other", "O", 0).unwrap(), w.spawn("Worker", "X", 0).unwrap());
        (w, all, o, x)
    };
    let long = "This ran too long and was stopped";
    for (how, text) in [
        (1, format!("Stuck.update stopped at line 9: {long}")),
        (2, "Stuck.update stopped at line 10: Too many objects are in the level".into()),
        (3, format!("Stuck.update stopped at line 11: {long}")),
        (4, format!("Stuck.update stopped at line 12: {long}")),
        (5, format!("Stuck.update stopped at line 13: {long}")),
        (6, format!("Stuck.update stopped at line 16: {long}")),
    ] {
        let (mut w, all, o, x) = make(how as f32, 1);
        let from = std::time::Instant::now();
        run(&mut w, 3);
        println!("{how}: {:?} for a tick", from.elapsed() / 3);
        assert_eq!(said(&mut w), [text], "{how}");
        assert_eq!((num(&w, all[0], "n"), num(&w, o, "n"), num(&w, x, "n")), (0.0, 3.0, 30.0), "{how}");
        assert!(events(&w).is_empty());
    }
    // a hundred of them together use up what a tick has. Then other loops stop as well, and all the rest goes on
    let (mut w, _, o, x) = make(1.0, 100);
    let from = std::time::Instant::now();
    run(&mut w, 3);
    println!("a hundred: {:?} for a tick", from.elapsed() / 3);
    assert_eq!((num(&w, o, "n"), num(&w, x, "n")), (3.0, 0.0));
    let all = "All loops of this tick together ran too long";
    assert_eq!(
        said(&mut w),
        [
            format!("Stuck.update stopped at line 9: {long}"),
            format!("Stuck.update stopped at line 9: {all}"),
            format!("Worker.update stopped at line 25: {all}")
        ]
    );
}

const GROUND: &str = "
object Player {
    body: Body(radius: 0.5m)
    gems = 0
    log = 0
    vx = 0m/s
    on update { body.velocity = vec(vx, 0m/s, 0m/s) }
    on touch(gem: Gem) {
        gems += gem.worth
        log = log * 10 + gem.worth
        destroy gem
        cue(\"coin\")
    }
    on touch(wall: Wall) { wall.bumps += 1 }
}
object Gem {
    body: Body(radius: 0.5m)
    worth = 1
    touched = 0
    on touch(p: Player) { touched += 1 }
    on touch(g: Gem) { touched += 100 }
}
object Wall {
    body: Body(radius: 1m)
    bumps = 0
}";
fn put(w: &mut World, kind: &str, x: f32, id: u64) -> Link {
    let l = w.spawn(kind, kind, id).unwrap();
    set(w, l, "body.place.x", x);
    l
}
#[test]
fn a_touch_is_told_once_when_it_begins() {
    let mut w = world(GROUND);
    let p = put(&mut w, "Player", 0.0, 1);
    let wall = put(&mut w, "Wall", 3.0, 2);
    set(&mut w, p, "vx", 6.0);
    let mut bumps = vec![];
    for _ in 0..30 {
        run(&mut w, 1);
        bumps.push(num(&w, wall, "bumps"))
    }
    // 1.5 meters apart is touching: after 15 ticks of a tenth of a meter
    let first = bumps.iter().position(|b| *b == 1.0).unwrap();
    assert!((14..=15).contains(&first) && bumps[29] == 1.0, "{bumps:?}");
    set(&mut w, p, "body.place.x", -9.0);
    run(&mut w, 1);
    set(&mut w, p, "body.place.x", 3.0);
    run(&mut w, 2);
    assert_eq!(num(&w, wall, "bumps"), 2.0, "again, because they were apart in between");
}

/// A radius goes from the middle to the edge. Two bodies touch when their middles are exactly as far apart as both radii
/// together, and not when they are the smallest possible bit further apart. From every side, and whoever is asked.
#[test]
fn bodies_touch_exactly_where_their_edges_meet() {
    let src = "
object A { body: Body(radius: 0.5m)
    met = 0
    on touch(b: B) { met += 1 } }
object B { body: Body(radius: 1.5m)
    met = 0
    on touch(a: A) { met += 1 } }";
    // all of these are exact in binary, also when they are squared: sides of 3, 4 and 5, and the like
    let ways =
        [[2.0, 0.0, 0.0], [0.0, 2.0, 0.0], [0.0, 0.0, 2.0], [-2.0, 0.0, 0.0], [0.0, -2.0, 0.0], [0.0, 0.0, -2.0]];
    let met = |ra: f32, rb: f32, at: [f32; 3]| {
        let mut w = world(src);
        let (a, b) = (w.spawn("A", "a", 1).unwrap(), w.spawn("B", "b", 2).unwrap());
        for (l, r) in [(a, ra), (b, rb)] {
            set(&mut w, l, "body.radius", r)
        }
        for (x, n) in at.into_iter().zip(["body.place.x", "body.place.y", "body.place.z"]) {
            set(&mut w, b, n, x)
        }
        run(&mut w, 1);
        let both = (num(&w, a, "met"), num(&w, b, "met"));
        assert_eq!(both.0, both.1, "either both touch or nobody does");
        both.0 == 1.0
    };
    for way in ways {
        assert!(met(0.5, 1.5, way), "{way:?}");
        assert!(met(1.5, 0.5, way) && met(1.0, 1.0, way), "only the sum counts: {way:?}");
        let further = way.map(|x: f32| if x == 0.0 { x } else { x.signum() * x.abs().next_up() });
        assert!(!met(0.5, 1.5, further) && !met(1.0, 1.0, further), "{further:?}");
        // what "from one side to the other" would have meant
        assert!(met(0.5, 1.5, way.map(|x| x * 0.75)), "well inside: {way:?}");
    }
    assert!(met(2.0, 3.0, [3.0, 0.0, 4.0]) && !met(2.0, 3.0, [3.0, 0.0, 4.0f32.next_up()]));
    // the example with one meter: two bodies of one meter from the middle to the edge meet at two meters
    assert!(met(1.0, 1.0, [2.0, 0.0, 0.0]) && !met(1.0, 1.0, [2.001, 0.0, 0.0]));
    // whoever has no radius touches nobody, not even in the same place
    assert!(!met(0.0, 1.0, [0.0; 3]) && !met(1.0, 0.0, [0.0; 3]) && !met(-1.0, 3.0, [0.0; 3]));
}

/// Two players reach the same gem in the same tick, and one player reaches three gems at once.
#[test]
fn touches_in_the_same_tick_go_by_age_and_nobody_is_touched_twice() {
    let mut w = world(GROUND);
    let far = put(&mut w, "Gem", 9.0, 0);
    let (ada, bo) = (put(&mut w, "Player", 0.0, 1), put(&mut w, "Player", 0.5, 2));
    let gems: Vec<_> = [3.0, 1.0, 2.0]
        .map(|v| {
            let g = put(&mut w, "Gem", 0.2, 0);
            set(&mut w, g, "worth", v);
            g
        })
        .to_vec();
    run(&mut w, 1);
    // Ada is older, so she gets all of them, the oldest first. For Bo there is nothing left, and the gems themselves
    // are gone before their own turns
    assert_eq!((num(&w, ada, "log"), num(&w, bo, "log"), num(&w, far, "touched")), (312.0, 0.0, 0.0));
    assert_eq!(events(&w), ["coin", "-", "coin", "-", "coin", "-"]);
    assert!(gems.iter().all(|g| !w.exists(*g)));
    run(&mut w, 3);
    assert_eq!((num(&w, ada, "gems"), num(&w, bo, "gems")), (6.0, 0.0));
}

/// A gem is destroyed and another one is made in the same tick, in the same place in memory and in the level.
#[test]
fn a_newcomer_in_an_old_place_is_somebody_else() {
    let src = GROUND.replace("        cue(\"coin\")\n", "        cue(\"coin\")\n        last = gem\n        next = make Gem(worth: gem.worth + 1) at gem.body.place\n")
        .replace("    log = 0\n", "    log = 0\n    last: Gem?\n    next: Gem?\n");
    let mut w = world(&src);
    let ada = put(&mut w, "Player", 0.0, 1);
    let gem = put(&mut w, "Gem", 0.3, 0);
    let mut before = gem;
    for i in 1..=6 {
        run(&mut w, 1);
        assert_eq!(num(&w, ada, "gems"), (1..=i).sum::<i32>() as f32, "one in each tick, never two");
        let next = link(&w, ada, "next");
        assert!(!w.exists(before) && w.exists(next) && num(&w, next, "touched") == 0.0);
        assert_eq!(events(&w), ["coin", "+Gem", "-"]);
        before = next
    }
    // two places in memory were enough, and every link still means the one it was made for
    assert!(before.0 >> 32 <= 2, "{before:?}");
}

/// The same level, with holes in different places in memory. Everything that is made, destroyed and touched in it has
/// to go the same way.
#[test]
fn a_busy_level_goes_the_same_way_wherever_it_is_kept() {
    let src = "
object Hunter {
    tuning { reach = 20m }
    body: Body(radius: 0.6m)
    prey: Rabbit?
    met: list of Rabbit
    best: Rabbit?
    caught = 0
    on update {
        prey = nearest()
        if prey { body.velocity = (prey.body.place - body.place).normalized() * 9m/s }
        if caught >= 3 {
            caught = 0
            make Hunter at body.place + vec(1m, 0m, caught * 1m)
        }
        if all(Hunter).count > 6 { destroy self }
    }
    function nearest() {
        best = none
        let least = reach * reach
        for each r in all(Rabbit) {
            let way = r.body.place - body.place
            let far = way.x * way.x + way.z * way.z
            if far < least {
                least = far
                best = r
            }
        }
        return best
    }
    on touch(r: Rabbit) {
        met.add(r)
        caught += 1
        r.caught()
    }
    on touch(h: Hunter) { if h.met.count > met.count { met.clear() } }
}
object Rabbit {
    body: Body(radius: 0.4m)
    lives = 2
    turn = 0
    on update {
        turn += 1
        if turn > 30 {
            turn = 0
            if all(Rabbit).count < 60 {
                for each i in 1 to 2 { make Rabbit(turn: i * 7) at body.place + vec(i * 1.3m, 0m, -0.7m * i) }
            }
            start hop(vec(0.3, 0, 1) * lives)
        }
    }
    function caught() {
        lives -= 1
        if lives <= 0 { destroy self }
    }
    task hop(way: Direction) {
        for each i in 1 to 3 {
            wait body.slide(way * 1m, 0.1s)
            wait 0.05s * i
        }
    }
}";
    let make = |holes: &[usize]| {
        let mut w = world(src);
        let gone: Vec<_> = (0..12).map(|i| w.spawn(["Hunter", "Rabbit"][i % 2], "gone", 0).unwrap()).collect();
        for i in holes {
            assert!(w.despawn(gone[*i]))
        }
        for i in 0..8 {
            let l = w.spawn(["Rabbit", "Rabbit", "Hunter"][i % 3], "X", 0).unwrap();
            set(&mut w, l, "body.place.x", i as f32 * 1.7);
            set(&mut w, l, "body.place.z", (i * i % 5) as f32);
        }
        for i in (0..12).filter(|i| !holes.contains(i)) {
            assert!(w.despawn(gone[i]))
        }
        w
    };
    let mut worlds = [make(&[]), make(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]), make(&[7, 3, 11]), make(&[5, 0, 8, 1])];
    let (mut made, mut gone, mut peak) = (0, 0, 0);
    for t in 0..900 {
        for w in &mut worlds {
            run(w, 1);
            assert_eq!(said(w), [""; 0], "tick {t}");
        }
        let hashes = worlds.each_ref().map(|w| w.hash());
        assert!(hashes.iter().all(|h| *h == hashes[0]), "tick {t}: {hashes:x?}");
        let all = worlds.each_ref().map(events);
        assert!(all.iter().all(|e| *e == all[0]), "tick {t}");
        made += all[0].iter().filter(|e| e.starts_with('+')).count();
        gone += all[0].iter().filter(|e| *e == "-").count();
        peak = peak.max(worlds[0].live_tasks())
    }
    println!("{made} made, {gone} destroyed, at most {peak} tasks at once");
    assert!(made > 100 && gone > 100, "{made} {gone}");
}

#[test]
fn an_error_in_a_touch_undoes_that_touch_only() {
    let src = GROUND
        .replace(
            "        destroy gem\n",
            "        destroy gem\n        if gem.worth == 2 { pause.start(1s / (gems - gems)) }\n",
        )
        .replace("    log = 0\n", "    log = 0\n    pause: Countdown\n");
    let mut w = world(&src);
    let ada = put(&mut w, "Player", 0.0, 1);
    let gems = [3.0, 2.0, 1.0].map(|v| {
        let g = put(&mut w, "Gem", 0.2, 0);
        set(&mut w, g, "worth", v);
        g
    });
    run(&mut w, 1);
    assert_eq!((num(&w, ada, "log"), gems.map(|g| w.exists(g))), (31.0, [false, true, false]));
    assert_eq!(said(&mut w), ["Player.touch stopped at line 13: This duration is too long"]);
    assert_eq!(events(&w), ["coin", "-", "coin", "-"]);
}

#[test]
fn mistakes_with_loops_and_objects_are_found_before_the_game_runs() {
    let src = "
object A {
    body: Body
    n = 0
    friend: B?
    all_of_them: list of B
    qs: list of Q
    on update {
        // HERE
    }
    task walk() {
        // THERE
    }
}
object B { hp = 3 }
part P { x = 1 }
part Q { x = 1 }
";
    let message = |here: &str, there: &str| {
        let src = src.replace("// HERE", here).replace("// THERE", there);
        check(&src).expect_err(&src).message
    };
    for (here, there, want) in [
        ("while true { n += 1 }", "", "this loop never ends. Give it a wait, a break or a return"),
        ("break", "", "there is no loop around this"),
        ("for each i in 1 to 3 { break\n n += 1 }", "", "this line can never run"),
        ("", "while true { wait 1s }\n n += 1", "this line can never run"),
        ("for each b in 5 { }", "", "for each goes through a list, all(...) or 1 to 5, but this is a plain number"),
        ("for each b in 1 to 3s { }", "", "to needs a plain number, but this is a time"),
        ("for each b in all(Q) { }", "", "a Q is only kept in lists, so there can be no link to one"),
        ("for each b in all(number) { }", "", "all takes an object or a part, as in all(Gem)"),
        (
            "",
            "for each b in all(B) { wait 1s }",
            "this loop goes through everyone at one moment, so it cannot wait. Count with \"1 to 5\", or use while",
        ),
        (
            "",
            "for each b in all_of_them { if n > 1 { wait 1s } }",
            "this loop goes through everyone at one moment, so it cannot wait. Count with \"1 to 5\", or use while",
        ),
        ("all_of_them.add(friend)", "", "friend may be missing. Check it first with \"if friend\""),
        ("all_of_them.add(5)", "", "add needs a B, but this is a plain number"),
        (
            "all_of_them.push(5)",
            "",
            "a list has no function called push. Go through it with for each, or use add(...), remove(...), has(...), clear() and count",
        ),
        (
            "let x = all_of_them",
            "",
            "all_of_them is a list. Go through it with for each, or use add(...), remove(...), has(...), clear() and count",
        ),
        ("make C", "", "C is not known. make takes an object"),
        ("make P", "", "P is a part, and belongs to the object that has it. make takes an object"),
        ("make B(hp: 1s)", "", "hp needs a plain number, but this is a time"),
        ("make B(pp: 1)", "", "a B has no pp that could be given a value"),
        ("make B at body.place", "", "a B has no Body, so it cannot be anywhere"),
        ("make A at 5m", "", "at needs a place, but this is a distance"),
        ("destroy friend", "", "friend may be missing. Check it first with \"if friend\""),
        ("destroy n", "", "destroy takes an object, but this is a plain number"),
        ("let b = make B\n b.hp = 1s", "", "b.hp needs a plain number, but this is a time"),
        // somebody who is certain before a loop is not certain in its second turn
        (
            "",
            "needs friend\n for each i in 1 to 2 { friend.hp -= 1\n wait 1s }",
            "friend may be missing. Check it first with \"if friend\"",
        ),
        (
            "if friend { while n < 5 { friend.hp -= 1\n friend = none } }",
            "",
            "friend may be missing. Check it first with \"if friend\"",
        ),
        (
            "if friend { while n < 5 { if n == 2 { friend = none\n continue }\n friend.hp -= 1 } }",
            "",
            "friend may be missing. Check it first with \"if friend\"",
        ),
        (
            "if friend { while true { friend = none\n break }\n friend.hp -= 1 }",
            "",
            "friend may be missing. Check it first with \"if friend\"",
        ),
        (
            "",
            "let b = make B\n while n < 5 { b.hp -= 1\n wait 1s }",
            "b may be gone by now, because time has passed. Write \"needs b\" to end with it, or check \"if b\"",
        ),
    ] {
        assert_eq!(message(here, there), want, "{here} {there}")
    }
    let object = |s: &str| check(&format!("{src}\nobject C {{\n{s}\n}}")).expect_err(s).message;
    assert_eq!(object("on touch(b: B) { }"), "C has no Body, so it cannot touch anyone");
    assert_eq!(object("body: Body\n on touch { }"), "touch hands over whom it touches, as in on touch(gem: Gem)");
    assert_eq!(object("body: Body\n on touch(b: B) { }\n on touch(c: B) { }"), "C already has an event like this");
    assert_eq!(object("xs: list of B?"), "whoever is gone is no longer in a list, so write list of B");
    assert_eq!(object("xs: list of bool"), "a list cannot hold yes or no");
    assert_eq!(object("body: Body(weight: 5)"), "a Body can be given its radius and its gravity, but not weight");
}
