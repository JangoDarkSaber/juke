//! What the hash of a world sees, and that a recorded game goes the same way on every machine.
use volley_native::{Link, Options, Value, World};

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

const GAME: &str = "
object Player {
    tuning { jump_speed = 7.5m/s }
    speed = 0m/s
    slow: Boost
    held: Flag
    is_held = false
    on update {
        speed = jump_speed * slow.amount()
        is_held = held.is_on()
    }
}
object Guard {
    target: Player?
    order = 0
    hits = 0
    on update {
        if order == 1 { start wait_then(1) }
        if order == 2 { start wait_then(2) }
        if order == 3 { start other_wait() }
        if order == 4 { start watch(target) }
        if order == 5 { start watch_closely(target) }
        if order == 6 { start hold(target) }
        if order == 7 { start slide() }
        if order == 8 and target { target.slow.add(\"mud\", 0.5, 3s) }
        order = 0
    }
    body: Body
    task wait_then(count: number) {
        wait 0.5s
        hits += count
    }
    task other_wait() {
        if hits > 5 { wait 0.5s } else { wait 0.5s }
        hits += 1
    }
    task watch(who: Player?) {
        wait 0.5s
        if who { hits += 1 }
    }
    task watch_closely(who: Player?) {
        needs who
        wait 0.5s
        if who { hits += 1 }
    }
    task hold(who: Player?) {
        if who { who.held.hold() }
        wait 0.5s
    }
    task slide() { wait body.slide(vec(3m, 0m, 0m), 0.5s) }
}";
struct Scene {
    w: World,
    ada: Link,
    bo: Link,
    guards: [Link; 2],
}
fn scene() -> Scene {
    let mut w = world(GAME);
    let [ada, bo] = ["Ada", "Bo"].map(|n| w.spawn("Player", n, 1).unwrap());
    let guards = ["G", "H"].map(|n| w.spawn("Guard", n, 2).unwrap());
    Scene { w, ada, bo, guards }
}
impl Scene {
    /// Gives an order, and lets it begin. The order itself is forgotten again.
    fn go(mut self, guard: usize, order: u32, target: Link) -> Scene {
        let g = self.guards[guard];
        assert!(self.w.set(g, "target", Value::Link(target)) && self.w.set(g, "order", Value::Num(order as f32)));
        run(&mut self.w, 1);
        assert!(self.w.set(g, "target", Value::Link(Link(0))));
        self
    }
}

/// Found by an independent test: both players jump at 7.5, but only one of them because somebody said so.
#[test]
fn a_value_of_its_own_counts_even_if_it_equals_the_default() {
    let (mut a, mut b) = (scene(), scene());
    assert_eq!(a.w.hash(), b.w.hash());
    assert!(b.w.tune(b.ada, "jump_speed", Some(7.5)));
    assert_eq!(
        (a.w.tuning(a.ada, "jump_speed"), b.w.tuning(b.ada, "jump_speed")),
        (Some((7.5, false)), Some((7.5, true)))
    );
    assert_ne!(a.w.hash(), b.w.hash());
    // because of this: the same edit does something else to them
    for s in [&mut a, &mut b] {
        s.w.reload(&GAME.replace("7.5", "9")).unwrap();
        run(&mut s.w, 1);
    }
    assert_eq!((num(&a.w, a.ada, "speed"), num(&b.w, b.ada, "speed")), (9.0, 7.5));
    // and once it is taken away, the two are the same again
    assert!(b.w.tune(b.ada, "jump_speed", None));
    run(&mut a.w, 1);
    run(&mut b.w, 1);
    assert_eq!(a.w.hash(), b.w.hash());
}

/// In every pair, all fields of all objects are the same, and only what a waiting task is in the middle of is not.
#[test]
fn a_waiting_task_counts_with_everything_it_remembers() {
    let pairs: [(&str, Scene, Scene); 9] = [
        ("a local", scene().go(0, 1, Link(0)), scene().go(0, 2, Link(0))),
        ("which task it is", scene().go(0, 1, Link(0)), scene().go(0, 3, Link(0))),
        ("that there is one", scene().go(0, 1, Link(0)), scene().go(0, 0, Link(0))),
        ("whose it is", scene().go(0, 1, Link(0)), scene().go(1, 1, Link(0))),
        (
            "a link in a local",
            {
                let s = scene();
                let to = s.ada;
                s.go(0, 4, to)
            },
            {
                let s = scene();
                let to = s.bo;
                s.go(0, 4, to)
            },
        ),
        (
            "whom it holds something on",
            {
                let s = scene();
                let to = s.ada;
                s.go(0, 6, to)
            },
            {
                let s = scene();
                let to = s.bo;
                s.go(0, 6, to)
            },
        ),
        (
            "whom an effect is on",
            {
                let s = scene();
                let to = s.ada;
                s.go(0, 8, to)
            },
            {
                let s = scene();
                let to = s.bo;
                s.go(0, 8, to)
            },
        ),
        ("how far a slide is", scene().go(0, 7, Link(0)), scene().go(0, 0, Link(0))),
        (
            "the place where it waits",
            {
                let mut s = scene();
                assert!(s.w.set(s.guards[0], "hits", Value::Num(6.0)));
                let mut s = s.go(0, 3, Link(0));
                assert!(s.w.set(s.guards[0], "hits", Value::Num(0.0)));
                s
            },
            scene().go(0, 3, Link(0)),
        ),
    ];
    for (what, a, b) in &pairs {
        assert_ne!(a.w.hash(), b.w.hash(), "{what}")
    }
}

/// Two tasks that are the same in all but what they need. Only one of them ends when Ada leaves.
#[test]
fn what_a_task_needs_counts() {
    let needing = GAME.replace(
        "needs who\n        wait 0.5s\n        if who { hits += 1 }",
        "if hits == 0 { needs who }\n        wait 0.5s\n        if who { hits += 1 }",
    );
    let make = |hits: f32| {
        let mut w = world(&needing);
        let ada = w.spawn("Player", "Ada", 1).unwrap();
        let g = w.spawn("Guard", "G", 2).unwrap();
        for (f, v) in [("hits", Value::Num(hits)), ("order", Value::Num(5.0)), ("target", Value::Link(ada))] {
            assert!(w.set(g, f, v))
        }
        run(&mut w, 1);
        assert!(w.set(g, "hits", Value::Num(0.0)));
        (w, ada)
    };
    let ((mut a, ada), (mut b, _)) = (make(0.0), make(1.0));
    assert_eq!((a.live_tasks(), b.live_tasks()), (1, 1));
    assert_ne!(a.hash(), b.hash());
    assert!(a.despawn(ada) && b.despawn(ada));
    assert_eq!((a.live_tasks(), b.live_tasks()), (0, 1));
}

/// The same task at the same line, but one of them began before an edit and finishes in the older code.
#[test]
fn the_code_that_a_task_began_in_counts() {
    let later = GAME.replace("hits += count", "hits += count * 2");
    let mut old = scene().go(0, 1, Link(0));
    old.w.reload(&later).unwrap();
    let mut w = world(&later);
    let ada = w.spawn("Player", "Ada", 1).unwrap();
    let bo = w.spawn("Player", "Bo", 1).unwrap();
    let guards = ["G", "H"].map(|n| w.spawn("Guard", n, 2).unwrap());
    let mut new = Scene { w, ada, bo, guards }.go(0, 1, Link(0));
    assert_eq!(old.w.now(), new.w.now());
    assert_ne!(old.w.hash(), new.w.hash());
    for s in [&mut old, &mut new] {
        run(&mut s.w, 40)
    }
    assert_eq!((num(&old.w, old.guards[0], "hits"), num(&new.w, new.guards[0], "hits")), (1.0, 2.0));
    // the older code is gone from both, and what is left is only the number that it left behind
    assert!(new.w.set(new.guards[0], "hits", Value::Num(1.0)));
    assert_eq!(old.w.hash(), new.w.hash());
}

/// Whoever has a place in memory decides nothing: not who goes first, and not the hash.
#[test]
fn places_in_memory_make_no_difference() {
    let src = "
object Runner {
    turn = 0
    ahead: Runner?
    on update {
        turn = 1
        if ahead { turn = ahead.turn + 1 }
    }
    task rest() { wait 1s }
}";
    let make = |leave: &[usize]| {
        let mut w = world(src);
        // some who come and go first leave holes, and the newcomers fill them in any order
        let gone: Vec<_> = (0..6).map(|_| w.spawn("Runner", "gone", 0).unwrap()).collect();
        let kept = w.spawn("Runner", "A", 1).unwrap();
        for i in leave {
            assert!(w.despawn(gone[*i]))
        }
        let mut all = vec![kept];
        all.extend((2..6).map(|i| w.spawn("Runner", "N", i).unwrap()));
        for i in 1..all.len() {
            assert!(w.set(all[i], "ahead", Value::Link(all[i - 1])))
        }
        for i in (0..6).filter(|i| !leave.contains(i)) {
            assert!(w.despawn(gone[i]))
        }
        (w, all)
    };
    let mut worlds = [make(&[]), make(&[0, 1, 2, 3, 4, 5]), make(&[4, 0, 2]), make(&[5])];
    let places: Vec<Vec<u64>> = worlds.iter().map(|(_, all)| all.iter().map(|l| l.0 >> 32).collect()).collect();
    assert!(places[0] != places[1] && places[1] != places[2] && places[2] != places[3], "{places:?}");
    for t in 0..5 {
        for (w, all) in &mut worlds {
            run(w, 1);
            // the oldest goes first, so everyone sees what the one ahead has just done
            let turns: Vec<f32> = all.iter().map(|l| num(w, *l, "turn")).collect();
            assert_eq!(turns, [1.0, 2.0, 3.0, 4.0, 5.0], "tick {t}");
        }
        let hashes: Vec<u64> = worlds.iter().map(|(w, _)| w.hash()).collect();
        assert!(hashes.iter().all(|h| *h == hashes[0]), "{hashes:x?}");
    }
}

/// `say` and errors tell whoever makes the game what happened. They stay, and they are marked.
#[test]
fn what_an_undone_step_said_stays_and_is_marked() {
    let src = "
object Bell {
    rings = 0
    zero = 0s
    go = true
    pause: Countdown
    on update {
        say(\"before\")
        if go {
            rings += 1
            say(\"ringing\")
            pause.start(zero + 1s / (rings - rings))
        }
        say(\"after\")
    }
}";
    let mut w = world(src);
    let b = w.spawn("Bell", "Bell", 0).unwrap();
    let said = |w: &mut World| -> Vec<_> {
        std::iter::from_fn(|| w.next_message()).map(|m| (m.text, m.fault, m.undone)).collect()
    };
    let is = |t: &str, fault, undone| (t.to_string(), fault, undone);
    run(&mut w, 1);
    let fault = "Bell.update stopped at line 12: This duration is too long";
    assert_eq!(said(&mut w), [is("before", false, true), is("ringing", false, true), is(fault, true, false)]);
    assert_eq!(num(&w, b, "rings"), 0.0);
    assert!(w.set(b, "go", Value::Bool(false)));
    run(&mut w, 1);
    assert_eq!(said(&mut w), [is("before", false, false), is("after", false, false)]);
}

/// A limit decides nothing until it is reached. From then on, two worlds that looked the same go different ways, so the
/// hash has to tell them apart before that.
#[test]
fn limits_count_before_they_are_reached() {
    let src = "
object Nest {
    body: Body
    order = 0
    task sing() { wait 1s }
    task call() { wait 1s }
    on update {
        if order == 1 { make Bird at body.place }
        if order == 2 {
            start sing()
            start call()
        }
        order = 0
    }
}
object Bird { body: Body }";
    let nest = |max_objects, max_tasks| {
        let how = Options { max_objects, max_tasks, ..Default::default() };
        let mut w = World::new(src, how).unwrap_or_else(|e| panic!("{}", e.message));
        let nest = w.spawn("Nest", "N", 0).unwrap();
        run(&mut w, 3);
        (w, nest)
    };
    for (order, a, b) in [(1.0, (1, 5), (2, 5)), (2.0, (5, 1), (5, 2))] {
        let ((mut one, n), (mut two, m)) = (nest(a.0, a.1), nest(b.0, b.1));
        assert_ne!(one.hash(), two.hash(), "{a:?} and {b:?}");
        assert_eq!(one.hash(), nest(a.0, a.1).0.hash());
        // and they really do go different ways
        for (w, n) in [(&mut one, n), (&mut two, m)] {
            assert!(w.set(n, "order", Value::Num(order)));
            run(w, 1);
        }
        let look = |w: &World| (w.all("Bird").len(), w.live_tasks());
        assert_ne!(look(&one), look(&two));
    }
}
