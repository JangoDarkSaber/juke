//! What the compiler's shortcuts bring, and what they cost: the same programs without them, with reading by row alone, with
//! so many asked at once, and with distances without the root as well, all of them in turns. After every round all have to
//! be in the same state, or there is no figure. Run it with `cargo bench --bench shortcuts`, on a quiet computer. It takes
//! about ten minutes. `-- list` measures only what has this word in its title, and any other word does the same.
//! compiler/shortcuts.md says what the shortcuts are.
use juke::toolchain::{Folder, compile, compiler};
use juke::{Input, Options, Speed, Value, World, c, check::check, shortcuts};
use std::process::Command;
use std::time::Instant;

/// Whether there are any shortcuts, how many are asked at once, and whether distances are compared without the root.
type Way = (bool, u32, bool);
const WAYS: [Way; 8] = [
    (false, 0, false),
    (true, 0, false),
    (true, 8, false),
    (true, 16, false),
    (true, 32, false),
    (true, 64, false),
    (true, 32, true),
    (true, 64, true),
];
const HEADS: &str = "The long way | By row | 8 at once | 16 | 32 | 64 | 32, without the root | 64, without the root";
/// Every way has a turn in each round, and the first one is another one every time.
const ROUNDS: usize = 12;

/// Everybody looks at everybody. These are the loops that grow fastest when a game gets fuller.
const CROWD: &str = "object Foe {
    tuning { speed = 2m/s
        room = 0.8m }
    place: Place
    goal: Place
    on update {
        let way = (goal - place).normalized()
        for each other in all(Foe) {
            let gap = place - other.place
            if gap.length() < room { way += gap / room }
        }
        place += way.normalized() * speed * dt
    }
}
object Tower {
    place: Place
    target: Foe?
    closest = 0m
    on update {
        target = none
        closest = 1000m
        for each foe in all(Foe) {
            let far = (foe.place - place).length()
            if far < closest {
                closest = far
                target = foe
            }
        }
    }
}";
const GEMS: &str = include_str!("../examples/gems/gems.jk");
/// Updates that everybody of a kind has at once. Only the first way of all goes one after the other.
const UPDATES: &str = include_str!("updates.jk");

fn world(src: &str, speed: Speed, (shortcuts, many, guards): Way) -> World {
    let many = Some(many);
    let how =
        Options { max_tasks: 1 << 16, max_objects: 1 << 17, speed, shortcuts, many, guards, ..Default::default() };
    World::new(src, how).unwrap_or_else(|e| panic!("line {}: {}", e.line, e.message))
}
/// So much of all is not more than this.
fn part(all: &mut [f64], much: f64) -> f64 {
    all.sort_by(f64::total_cmp);
    all[((all.len() - 1) as f64 * much).round() as usize]
}
/// Whether somebody wants to know this. Without any words, everything is measured.
fn wanted(title: &str) -> bool {
    let mut words = std::env::args().skip(1).filter(|a| !a.starts_with('-')).peekable();
    words.peek().is_none() || words.any(|w| title.contains(&w))
}
fn heads() {
    println!("\n| Nanoseconds, the middle one and 95 of 100 | {HEADS} |\n|{}", " --- |".repeat(WAYS.len() + 1))
}
/// All ways in turns. Nanoseconds for each of so many pieces of work in a tick, tick by tick.
fn race(title: &str, pieces: usize, ticks: usize, make: impl Fn(Way) -> World) {
    if !wanted(title) {
        return;
    }
    let mut all = WAYS.map(make);
    let mut times: [Vec<f64>; WAYS.len()] = Default::default();
    for round in 0..ROUNDS {
        for i in (0..WAYS.len()).map(|i| (i + round) % WAYS.len()) {
            for _ in 0..ticks {
                let from = Instant::now();
                assert!(all[i].tick(&[]));
                times[i].push(from.elapsed().as_nanos() as f64 / pieces as f64)
            }
        }
        for w in &mut all {
            assert!(w.next_message().is_none())
        }
        assert!(all.iter().all(|w| w.hash() == all[0].hash()), "{title}: not the same game any more")
    }
    // three digits that mean something
    let show = |v: f64| match v {
        ..10.0 => format!("{v:.2}"),
        ..1e3 => format!("{v:.0}"),
        ..1e4 => format!("{:.2} µs", v / 1e3),
        _ => format!("{:.1} µs", v / 1e3),
    };
    let cells = times.each_mut().map(|t| format!("{} ({})", show(part(t, 0.5)), show(part(t, 0.95))));
    println!("| {title} | {} |", cells.join(" | "))
}
/// Numbers that look random, from 0 up to 1.
fn numbers() -> impl FnMut() -> f32 {
    let mut x = 0x2545_f491_4f6c_dd1du64;
    move || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        (x >> 40) as f32 / (1 << 24) as f32
    }
}
/// So many of one kind in updates.jk, everywhere in what they do.
fn updates(kind: &str, n: usize, speed: Speed) {
    let make = |way| {
        let (mut w, mut some) = (world(UPDATES, speed, way), numbers());
        for _ in 0..n {
            let who = w.spawn(kind, "x", 0).unwrap();
            for (field, most) in [
                ("place.x", 50.0),
                ("place.y", 20.0),
                ("velocity.x", 4.0),
                ("velocity.y", 4.0),
                ("left", 300.0),
                ("goal.x", 5000.0),
                ("goal.z", 5000.0),
                ("health", 100.0),
                ("wind.x", 2.0),
                ("size", 3.0),
                ("alpha", 1.0),
            ] {
                // not every kind has all of them
                w.set(who, field, Value::Num(some() * most));
            }
        }
        w
    };
    let of = kind.to_lowercase();
    let title = format!("{n} {of}s{}, each", if speed == Speed::Edit { ", for editing" } else { "" });
    race(&title, n, (20_000 / n).clamp(20, 2000), make)
}
/// `room` is how far away the others count, and a crowd is about as wide as it needs to be for one in each square metre.
fn crowd(title: &str, n: usize, ticks: usize, speed: Speed, room: &str) {
    crowd_of(&CROWD.replace("0.8m", room), title, n, ticks, speed)
}
fn crowd_of(src: &str, title: &str, n: usize, ticks: usize, speed: Speed) {
    let make = |way| {
        let (mut w, mut some) = (world(src, speed, way), numbers());
        let wide = (n as f32).sqrt();
        for (kind, count, fields) in [("Foe", n, &["place", "goal"][..]), ("Tower", n / 5, &["place"])] {
            for i in 0..count {
                let who = w.spawn(kind, "x", 0).unwrap();
                for axis in fields.iter().flat_map(|f| ["x", "z"].map(|a| format!("{f}.{a}"))) {
                    assert!(w.set(who, &axis, Value::Num(wide * some())))
                }
                // if they can sleep, every second one does
                w.set(who, "is_awake", Value::Bool(i % 2 == 0));
            }
        }
        w
    };
    race(title, n * n + n / 5 * n, ticks, make)
}
/// One tower and everybody in a row, so that the closest one comes first, or last. Then every single look finds somebody
/// closer than before, and whoever was asked at once has to be asked again.
fn row(title: &str, n: usize, ticks: usize, last: bool) {
    let src = CROWD.replace("for each other in all(Foe)", "for each other in all(Tower)");
    let make = |way| {
        let mut w = world(&src, Speed::Play, way);
        for _ in 0..200 {
            w.spawn("Tower", "t", 0).unwrap();
        }
        for i in 0..n {
            let who = w.spawn("Foe", "f", 0).unwrap();
            let far = if last { n - i } else { i + 1 } as f32;
            for field in ["place.x", "goal.x"] {
                assert!(w.set(who, field, Value::Num(100.0 + far)))
            }
        }
        w
    };
    race(title, 400 * n, ticks, make)
}
/// A list of parts, and a question that so many of a thousand pass.
const HEAP: &str = "part Bit { size = 0\nplace: Place }
object Heap {
    limit = 0
    found = 0
    near: Place
    bits: list of Bit
    on update {
        found = 0
        for each i in 0 to bits.count - 1 {
            let bit = bits[i]
            if bit.size < limit and (bit.place - near).length() < 1000m { found += bit.size }
        }
    }
}";
fn heap(n: usize, pass: usize, ticks: usize) {
    let make = |way| {
        let mut w = world(HEAP, Speed::Play, way);
        let heap = w.spawn("Heap", "h", 0).unwrap();
        let mut x = 0x2545_f491_4f6c_dd1du64;
        let sizes: Vec<f32> = (0..n)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                (x >> 20) as f32 % 1000.0
            })
            .collect();
        assert!(w.set_numbers_in(heap, "bits.size", &sizes));
        assert!(w.set(heap, "limit", Value::Num(pass as f32)));
        w
    };
    race(&format!("A list of {n}, of which {} in 100 pass, each item", pass / 10), n, ticks, make)
}
/// The game in examples/gems with this many wolves around a hero whom nobody can hurt.
fn gems(n: usize, ticks: usize, speed: Speed) {
    let src = [
        ("first_wave = 3 ", format!("first_wave = {n} ")),
        ("wait 0.4s", "wait 0.02s".into()),
        ("lives: 2)", "lives: 1000000)".into()),
        ("lives: 3)", "lives: 1000000)".into()),
        ("health: Health(most: 5)", "health: Health(most: 1000000)".into()),
    ];
    let src = src.into_iter().fold(GEMS.to_string(), |s, (from, to)| {
        assert!(s.contains(from), "{from}");
        s.replace(from, &to)
    });
    let make = |way| {
        let mut w = world(&src, speed, way);
        let game = w.spawn("Game", "Game", 0).unwrap();
        for t in 0..n * 2 + 200 {
            assert!(w.tick(&[Input::new(game, 0.0, 0.0, true, t % 50 == 0, false)]))
        }
        assert_eq!(w.all("Wolf").len(), n);
        w
    };
    race(&format!("The gem game with {n} wolves, for {speed:?}, a whole tick"), 1, ticks, make)
}
/// A part that so many kinds of objects have, each at another place in its fields. So the code has to choose at every
/// access. There are 960 of them together, and 100 who look at all of them. Everybody has a turn, or only whoever is close.
fn with_kinds(n: usize, asks: bool) -> String {
    let turn = if asks {
        "if (life.place - place).length() < 9m {
                life.left += 1
                life.worth = life.left / 2
                if life.worth > 60 { life.left = 0 }
            }"
    } else {
        "life.left += 1
            life.place += (life.goal - life.place) * 0.01
            life.worth = life.left / 2
            if life.worth > 60 { life.left = 0 }"
    };
    let mut src = "part Life {
    left = 100
    worth = 1
    place: Place
    goal: Place
}
object Eye {
    place: Place
    on update {
        for each life in all(Life) {
            TURN
        }
    }
}
"
    .replace("TURN", turn);
    for k in 0..n {
        let fields: String = (0..k).map(|f| format!("    f{f} = 0\n")).collect();
        src += &format!("object K{k} {{\n{fields}    life: Life\n}}\n")
    }
    src
}
fn kinds(n: usize, asks: bool) {
    let src = with_kinds(n, asks);
    let make = |way| {
        let mut w = world(&src, Speed::Play, way);
        for i in 0..100 {
            let who = w.spawn("Eye", "e", 0).unwrap();
            assert!(w.set(who, "place.z", Value::Num(i as f32 * 2.0)))
        }
        for i in 0..960 {
            let who = w.spawn(&format!("K{}", i % n), "k", 0).unwrap();
            assert!(w.set(who, "life.place.z", Value::Num((i * 37 % 960) as f32 * 0.2)));
            assert!(w.set(who, "life.goal.z", Value::Num(i as f32)))
        }
        w
    };
    let title = if asks { "each look at whoever is close" } else { "each turn" };
    race(&format!("A part that {n} kinds have, {title}"), 96_000, 25, make)
}
/// What the C compiler makes of it: how much there is to read, how long it takes, and how much machine code comes out.
fn cost(title: &str, src: &str) {
    if !wanted(title) {
        return;
    }
    for speed in [Speed::Edit, Speed::Play] {
        let text = WAYS.map(|(shortcuts, many, guards)| {
            let mut p = check(src).unwrap();
            if shortcuts {
                shortcuts::take_some(&mut p, many, guards);
            }
            c::write(&p, "game.jk")
        });
        let mut ms: [Vec<f64>; WAYS.len()] = Default::default();
        let mut code = [None::<usize>; WAYS.len()];
        for round in 0..ROUNDS {
            for i in (0..WAYS.len()).map(|i| (i + round) % WAYS.len()) {
                let folder = Folder::new().unwrap();
                let from = Instant::now();
                let file = compile(&folder.0, "game", &text[i], speed).unwrap();
                ms[i].push(from.elapsed().as_nanos() as f64 / 1e6);
                // `size` says how many bytes are code, in the first column of its second line
                let out = Command::new("size").arg(file).output().map(|o| String::from_utf8(o.stdout).unwrap());
                let first = |s: String| s.lines().nth(1)?.split_whitespace().next()?.parse().ok();
                code[i] = out.ok().and_then(first)
            }
        }
        let cells: Vec<String> = (0..WAYS.len())
            .map(|i| {
                let code = code[i].map_or("not measured, because there is no `size` here".into(), |n| format!("{n} B"));
                format!("{:.0} ({:.0}), {code}", part(&mut ms[i], 0.5), part(&mut ms[i], 0.95))
            })
            .collect();
        println!("| {title}, for {speed:?} | {} |", cells.join(" | "))
    }
}
/// How much memory a whole process needs that plays this in one way. Only Linux tells.
fn memory() {
    let most = || {
        let all = std::fs::read_to_string("/proc/self/status").ok()?;
        all.lines().find(|l| l.starts_with("VmHWM"))?.split_whitespace().nth(1)?.parse::<usize>().ok()
    };
    if let Some(way) = std::env::args().skip_while(|a| a != "memory").nth(1) {
        let way = WAYS[way.parse::<usize>().unwrap()];
        let mut w = world(CROWD, Speed::Play, way);
        for i in 0..3000 {
            let who = w.spawn(if i % 6 == 0 { "Tower" } else { "Foe" }, "x", 0).unwrap();
            assert!(w.set(who, "place.x", Value::Num(i as f32)))
        }
        (0..3).for_each(|_| assert!(w.tick(&[])));
        println!("{}", most().unwrap_or(0));
        std::process::exit(0)
    }
    if most().is_none() {
        return println!("\nHow much memory it needs is only measured on Linux.");
    }
    let one = |i: usize| -> usize {
        let me = std::env::current_exe().unwrap();
        let out = Command::new(me).args(["memory", &i.to_string()]).output().unwrap();
        String::from_utf8(out.stdout).unwrap().trim().parse().unwrap()
    };
    let cells: Vec<String> = (0..WAYS.len())
        .map(|i| {
            let mut all: Vec<f64> = (0..7).map(|_| one(i) as f64).collect();
            format!("{:.0} ({:.0})", part(&mut all, 0.5), part(&mut all, 0.95))
        })
        .collect();
    println!("| A process that plays a crowd of 3,000, KB at most | {} |", cells.join(" | "))
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("memory") {
        return memory();
    }
    println!("{}", compiler().unwrap());
    let play = Speed::Play;
    heads();
    crowd("A crowd of 100, each look", 100, 200, play, "0.8m");
    crowd("A crowd of 1,000, each look", 1_000, 5, play, "0.8m");
    for n in [3, 7, 8, 9, 12, 16, 20, 24, 28, 31, 32, 33, 40, 48, 63, 64] {
        crowd(&format!("A crowd of {n}, each look"), n, 3000 / n, play, "0.8m")
    }
    // from here on, more and more are close enough
    crowd("A crowd of 100 where one in 5 passes, each look", 100, 200, play, "3.2m");
    crowd("A crowd of 1,000 where one in 80 passes, each look", 1_000, 5, play, "2m");
    crowd("A crowd of 1,000 where one in 10 passes, each look", 1_000, 5, play, "6.2m");
    crowd("A crowd of 1,000 where one in 5 passes, each look", 1_000, 5, play, "9.3m");
    crowd("A crowd of 1,000 where about half pass, each look", 1_000, 5, play, "13m");
    crowd("A crowd of 1,000 where all pass, each look", 1_000, 5, play, "100m");
    let awake = CROWD
        .replace("    goal: Place\n", "    goal: Place\n    is_awake = true\n")
        .replace("if gap", "if other.is_awake and gap")
        .replace("if far", "if foe.is_awake and far");
    crowd_of(&awake, "A crowd of 100, of whom half are awake, each look", 100, 200, play);
    crowd_of(&awake, "A crowd of 1,000, of whom half are awake, each look", 1_000, 5, play);
    row("The closest comes first, 1,000, each look", 1_000, 25, false);
    row("The closest comes last, 1,000, each look", 1_000, 25, true);
    row("The closest comes last, 20, each look", 20, 200, true);
    [0, 100, 500, 1000].into_iter().for_each(|pass| heap(20_000, pass, 15));
    for asks in [false, true] {
        [1, 2, 8, 16].into_iter().for_each(|n| kinds(n, asks))
    }
    for n in [3, 12, 20, 30, 100, 300] {
        gems(n, 100, play)
    }
    let kinds = ["Spark", "Timer", "Arrow", "Fighter", "Smoke"];
    for kind in kinds {
        [1, 3, 6, 10, 16, 32, 100, 1_000, 10_000].into_iter().for_each(|n| updates(kind, n, play))
    }
    kinds.into_iter().for_each(|kind| updates(kind, 1_000, Speed::Edit));
    crowd("Compiled for editing: a crowd of 100, each look", 100, 10, Speed::Edit, "0.8m");
    crowd("Compiled for editing: a crowd of 7, each look", 7, 100, Speed::Edit, "0.8m");
    gems(100, 10, Speed::Edit);
    println!("\n| Milliseconds to compile, and bytes of code | {HEADS} |\n|{}", " --- |".repeat(WAYS.len() + 1));
    cost("Compiling the crowd", CROWD);
    cost("Compiling the gem game", GEMS);
    cost("Compiling the painter", include_str!("sprites/painter.jk"));
    cost("Compiling the updates", UPDATES);
    for (asks, more) in [(false, ""), (true, ", with a question")] {
        for n in [2, 8, 16] {
            cost(&format!("Compiling a part that {n} kinds have{more}"), &with_kinds(n, asks))
        }
    }
    if wanted("memory") {
        memory()
    }
}
