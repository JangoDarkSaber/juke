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

/// One kind of object, with a field, a turn and a task of its own, so that a mixed-up kind cannot go unnoticed.
fn kind(name: &str) -> String {
    let n = name.len();
    format!(
        "object {name} {{
    body: Body
    {name}_field = {n}
    seen = 0
    on update {{
        seen += {name}_field
        if seen == {n} {{ start walk() }}
        cue(\"{name}\")
    }}
    task walk() {{
        for each i in 1 to 3 {{ wait body.slide(vec({n}, i, 0).normalized() * 1m, 0.1s) }}
        {name}_field += 1
    }}
}}
"
    )
}
/// Plays the same thing in both, and compares all that can be seen.
fn go_the_same_way(edited: &mut World, src: &str, kinds: &[&str], story: &str) {
    let mut fresh = world(src);
    while fresh.now() < edited.now() {
        run(&mut fresh, 1)
    }
    let mut who = vec![];
    for name in kinds {
        let both = [&mut *edited, &mut fresh].map(|w| w.spawn(name, "", 7));
        assert!(both[1].is_some(), "{name}");
        assert_eq!(both[0].is_some(), both[1].is_some(), "{story}: a {name} cannot be spawned");
        who.push((*name, both.map(|l| l.unwrap())));
    }
    for tick in 0..25 {
        for w in [&mut *edited, &mut fresh] {
            run(w, 1)
        }
        let look = |w: &World, at: usize| {
            let events: Vec<_> =
                w.events().into_iter().map(|e| if let Event::Cue { name, .. } = e { name } else { panic!() }).collect();
            let moves: Vec<_> = w.moves().iter().map(|m| m.d.map(f32::to_bits)).collect();
            let fields: Vec<_> =
                who.iter().map(|(n, l)| [w.get(l[at], &format!("{n}_field")), w.get(l[at], "seen")]).collect();
            let all: Vec<_> =
                kinds.iter().map(|k| (w.all(k).len(), w.places(k).map(|p| p.map(<[f32]>::to_vec)))).collect();
            (events, moves, fields, all, w.live_tasks(), w.hash())
        };
        assert_eq!(look(edited, 0), look(&fresh, 1), "{story}, {tick} ticks later");
    }
    for (_, l) in who {
        assert!(edited.despawn(l[0]))
    }
}

/// A kind that comes back keeps its place, whichever kinds are new in the same edit and in whatever order they stand.
#[test]
fn a_kind_can_come_back_together_with_a_new_one() {
    for order in
        [["Game", "Bird", "Coin"], ["Game", "Coin", "Bird"], ["Bird", "Coin", "Game"], ["Coin", "Game", "Bird"]]
    {
        let all = |names: &[&str]| names.iter().map(|n| kind(n)).collect::<String>();
        let mut w = world(&all(&["Game", "Bird"]));
        run(&mut w, 1);
        reload(&mut w, &all(&["Game"]));
        assert!(w.spawn("Bird", "", 0).is_none());
        run(&mut w, 1);
        reload(&mut w, &all(&order));
        go_the_same_way(&mut w, &all(&order), &order, &format!("{order:?}"));
    }
}

/// The same with any kinds, in any order, one edit after the other.
#[test]
fn kinds_come_and_go_in_any_order() {
    const NAMES: [&str; 14] =
        ["Ant", "Bird", "Coin", "Deer", "Egg", "Fish", "Game", "Hut", "Ice", "Jar", "Kite", "Lamp", "Moon", "Nest"];
    let mut r = 0x2545f4914f6cdd1du64;
    let mut below = |n: usize| {
        r ^= r << 13;
        r ^= r >> 7;
        r ^= r << 17;
        (r >> 11) as usize % n
    };
    let mut w = world(&kind("Game"));
    let mut story = vec![vec!["Game"]];
    let (mut back, mut both) = (0, 0);
    for _ in 0..40 {
        let mut left = NAMES.to_vec();
        let names: Vec<_> = (0..1 + below(5)).map(|_| left.remove(below(left.len()))).collect();
        let was = |n: &&&str| story.iter().any(|s| s.contains(n));
        let returning = names.iter().filter(|n| was(n) && !story.last().unwrap().contains(n)).count();
        back += returning;
        both += (returning > 0 && names.iter().any(|n| !was(&n))) as usize;
        let src: String = names.iter().map(|n| kind(n)).collect();
        reload(&mut w, &src);
        story.push(names.clone());
        go_the_same_way(&mut w, &src, &names, &format!("{story:?}"));
        assert!(w.kept().kinds <= 10, "no more than two edits need: {:?}", w.kept());
    }
    assert!(back > 20 && both >= 3, "{back} came back, {both} times together with new ones");
}
