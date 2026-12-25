//! Many live edits, one after the other. An older version of the code stays for as long as a task runs in it, and
//! nothing else may stay behind, however often somebody saves.
use volley_native::{Event, Kept, Link, Options, Value, World};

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
fn reload(w: &mut World, src: &str) {
    w.reload(src).unwrap_or_else(|e| panic!("line {}: {}", e.line, e.message))
}

/// Every version has its own field, its own kind of object, its own name for an effect, and its own step for the task.
fn game(version: u32) -> String {
    format!(
        "object Bell {{
    rings = 0
    go = 0
    loud: Boost
    own{version} = {version}
    on update {{
        if go > 0 {{ start ring(go * 1s) }}
        go = 0
        loud.add(\"loud{version}\", 1.5, 0.05s)
    }}
    task ring(length: time) {{
        wait length
        rings += {version}
        cue(\"ding{version}\")
    }}
}}
object Extra{version} {{ on update {{ say(\"extra\") }} }}"
    )
}
/// No more than two versions can need: the kind that only the last one had stays until a new one takes its place, and
/// the name of an effect until the effect is over.
fn is_little(k: Kept) -> bool {
    k.versions == 1 && k.loaded <= 2 && k.kinds <= 3 && k.texts <= 6
}

#[test]
fn a_thousand_edits_leave_nothing_behind() {
    let mut w = world(&game(1));
    let bell = w.spawn("Bell", "B", 0).unwrap();
    run(&mut w, 1);
    for i in 0..1000 {
        reload(&mut w, &game(2 - i % 2));
        assert!(is_little(w.kept()), "edit {i}: {:?}", w.kept());
        if i % 3 == 0 {
            run(&mut w, 1)
        }
    }
    assert_eq!(num(&w, bell, "rings"), 0.0);
}

/// The same with code that was never there before, as somebody writes it who works for a day.
#[test]
fn edits_that_are_all_different_leave_nothing_behind() {
    let mut w = world(&game(1));
    let bell = w.spawn("Bell", "B", 0).unwrap();
    for version in 2..40 {
        reload(&mut w, &game(version));
        run(&mut w, 1 + version % 5);
        let k = w.kept();
        assert!(k.versions == 1 && k.loaded == 2 && k.kinds <= 3 && k.texts <= 6, "{version}: {k:?}");
        assert_eq!(num(&w, bell, &format!("own{version}")), version as f32);
        assert_eq!(w.get(bell, &format!("own{}", version - 1)), None);
    }
}

/// A task finishes in the code that it began in, however many edits come in between, and then that code goes.
#[test]
fn a_running_task_keeps_its_own_version_and_no_other() {
    let mut w = world(&game(1));
    let (one, two) = (w.spawn("Bell", "One", 0).unwrap(), w.spawn("Bell", "Two", 0).unwrap());
    assert!(w.set(one, "go", Value::Num(2.0))); // two seconds in version 1
    run(&mut w, 1);
    // what the task's code looks at has to stay, so these keep the field of version 1
    let with_field =
        |v: u32| game(v).replace("rings = 0", "rings = 0\n    own1 = 1").replace("own1 = 1\n    own1", "own1");
    reload(&mut w, &with_field(7));
    assert!(w.set(two, "go", Value::Num(1.0))); // one second in version 7
    run(&mut w, 1);
    for i in 0..1000 {
        reload(&mut w, &with_field(2 + i % 2));
        let k = w.kept();
        assert!(k.versions == 3 && k.loaded <= 4 && k.kinds <= 5, "edit {i}: {k:?}");
    }
    let ding = |w: &World| match &w.events()[..] {
        [] => None,
        [Event::Cue { object, name, .. }] => Some((*object, name.clone())),
        e => panic!("{e:?}"),
    };
    let mut heard = vec![];
    for t in 0..150 {
        run(&mut w, 1);
        // the version may be gone already, right after its last turn. What it said is still there
        if let Some(d) = ding(&w) {
            heard.push((t, d, w.kept().versions));
        }
    }
    let said = |who, name: &str| (who, name.to_string());
    assert_eq!(heard, [(59, said(two, "ding7"), 2), (118, said(one, "ding1"), 1)]);
    assert_eq!((num(&w, one, "rings"), num(&w, two, "rings")), (1.0, 7.0));
    reload(&mut w, &game(2));
    reload(&mut w, &game(1));
    let k = w.kept();
    // there were five kinds at once, and there is still room for as many
    assert!(k.kinds == 5 && is_little(Kept { kinds: 2, ..k }), "{k:?}");
}

/// Two old versions go in the same tick, and what their last turns said can still be read.
#[test]
fn versions_can_go_together() {
    // the same fields in all of them, so that no task is in the way of an edit
    let same = |v: u32| game(v).replace(&format!("own{v} = {v}"), "own = 1");
    let mut w = world(&same(1));
    let bells = [0, 1].map(|_| w.spawn("Bell", "B", 0).unwrap());
    for (i, bell) in bells.into_iter().enumerate() {
        reload(&mut w, &same(3 + i as u32));
        assert!(w.set(bell, "go", Value::Num(0.5 - i as f32 / 60.0)));
        run(&mut w, 1);
    }
    for v in [5, 6, 7] {
        reload(&mut w, &same(v));
    }
    assert_eq!((w.kept().versions, w.kept().loaded), (3, 4));
    while w.kept().versions > 1 {
        run(&mut w, 1);
        assert!(w.events().is_empty() || w.kept().versions == 1);
    }
    let names: Vec<_> =
        w.events().into_iter().map(|e| if let Event::Cue { name, .. } = e { name } else { panic!() }).collect();
    assert_eq!(names, ["ding3", "ding4"]);
    assert_eq!(w.kept().loaded, 2);
}

/// A version that has to wait for a task is tried again and again, and compiled once.
#[test]
fn a_save_that_waits_is_kept_until_it_fits() {
    let mut w = world(&game(1));
    let bell = w.spawn("Bell", "B", 0).unwrap();
    assert!(w.set(bell, "go", Value::Num(1.0)));
    run(&mut w, 1);
    let without = game(2).replace("rings += 2", "go = 0").replace("    rings = 0\n", "");
    let start = std::time::Instant::now();
    assert_eq!(w.reload(&without).unwrap_err().field, "Bell.rings");
    let first = start.elapsed();
    let start = std::time::Instant::now();
    for _ in 0..50 {
        let why = w.reload(&without).unwrap_err();
        assert!(!why.code && why.task == "ring");
        assert_eq!((w.kept().versions, w.kept().loaded), (1, 2));
        run(&mut w, 1);
    }
    assert!(start.elapsed() < first * 10, "50 more took {:?}, and the first {first:?}", start.elapsed());
    run(&mut w, 20);
    reload(&mut w, &without);
    assert_eq!(w.get(bell, "rings"), None);
    assert_eq!((w.kept().versions, w.kept().loaded), (1, 2));
}

/// What happened in the last tick can still be asked for after an edit, even one that brings a new kind of object.
#[test]
fn events_outlive_the_code_that_they_come_from() {
    let nest = |extra: &str| {
        format!(
            "object Nest {{
    body: Body
    on update {{
        let bird = make Bird at body.place
        cue(\"a{extra}\")
    }}
}}
object Bird {{ body: Body }}
{}",
            (0..20).map(|i| format!("object More{extra}{i} {{ }}\n")).collect::<String>()
        )
    };
    let mut w = world(&nest("x"));
    w.spawn("Nest", "N", 0).unwrap();
    for i in 0..6 {
        run(&mut w, 1);
        let before = w.events();
        for version in ["y", "z", ["x", "w"][i % 2]] {
            reload(&mut w, &nest(version));
            assert_eq!(w.events(), before);
        }
        let name = if i == 0 { "x" } else { ["x", "w"][(i + 1) % 2] };
        assert!(
            matches!(&before[..], [Event::Made { kind, .. }, Event::Cue { name: n, .. }] if kind == "Bird" && *n == format!("a{name}"))
        );
        assert!(w.kept().kinds <= 42, "{:?}", w.kept());
    }
}

/// An effect is known by its name, also if the code that named it is long gone.
#[test]
fn effects_keep_their_names_through_edits() {
    let src = |name: &str, other: &str| {
        format!(
            "object Runner {{
    order = 0
    speed = 0
    haste: Boost
    on update {{
        if order == 1 {{ haste.add(\"{name}\", 2, 100s) }}
        if order == 2 {{ haste.add(\"{name}\", 3, 100s) }}
        if order == 3 {{ haste.add(\"{other}\", 5, 0.05s) }}
        order = 0
        speed = haste.amount()
    }}
}}"
        )
    };
    let mut w = world(&src("mud", "ice"));
    let r = w.spawn("Runner", "R", 0).unwrap();
    let order = |w: &mut World, n: f32| {
        assert!(w.set(r, "order", Value::Num(n)));
        run(w, 1);
        num(w, r, "speed")
    };
    assert_eq!(order(&mut w, 1.0), 2.0);
    for i in 0..30 {
        // none of these knows the name of the effect that lasts
        reload(&mut w, &src(&format!("wind{}", i % 4), &format!("rain{}", i % 3)));
        assert_eq!(order(&mut w, 3.0), 10.0, "{i}");
        run(&mut w, 5);
        assert_eq!(order(&mut w, 0.0), 2.0, "{i}");
    }
    reload(&mut w, &src("mud", "ice"));
    assert_eq!(order(&mut w, 2.0), 3.0, "the stronger one replaces the one with the same name");
}
