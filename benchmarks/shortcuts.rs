//! What the compiler's shortcuts bring, and what they cost: the same programs with them and without, in turns. After every
//! round both have to be in the same state, or there is no figure. Run it with `cargo bench --bench shortcuts`, on a quiet
//! computer. It takes about a minute. compiler/shortcuts.md says what the shortcuts are.
use juke::toolchain::{Folder, compile, compiler};
use juke::{Input, Options, Speed, Value, World, c, check::check, shortcuts};
use std::process::Command;
use std::time::Instant;

const ROUNDS: usize = 9;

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

fn world(src: &str, speed: Speed, shortcuts: bool) -> World {
    let how = Options { max_tasks: 1 << 16, max_objects: 1 << 16, speed, shortcuts, ..Default::default() };
    World::new(src, how).unwrap_or_else(|e| panic!("line {}: {}", e.line, e.message))
}
/// The one in the middle.
fn middle(all: &mut [f64]) -> f64 {
    all.sort_by(f64::total_cmp);
    all[all.len() / 2]
}
/// The long way and the shortcuts, in turns. Nanoseconds for each of so many pieces of work in a tick.
fn race(title: &str, pieces: usize, ticks: usize, make: impl Fn(bool) -> World) {
    let mut both = [false, true].map(make);
    let mut times = [vec![], vec![]];
    for round in 0..ROUNDS {
        for i in [round % 2, 1 - round % 2] {
            let from = Instant::now();
            (0..ticks).for_each(|_| assert!(both[i].tick(&[])));
            times[i].push(from.elapsed().as_nanos() as f64 / (ticks * pieces) as f64)
        }
        assert_eq!(both[0].hash(), both[1].hash(), "{title}: not the same game any more");
        both.iter_mut().for_each(|w| assert!(w.next_message().is_none()))
    }
    let [long, short] = times.each_mut().map(|t| middle(t));
    let [a, b] = times.map(|t| format!("({:.2} to {:.2})", t[0], t[ROUNDS - 1]));
    println!("| {title} | {long:.2} {a} | {short:.2} {b} | {:.2} |", long / short)
}
fn crowd(n: usize, ticks: usize, speed: Speed) {
    let make = |shortcuts| {
        let mut w = world(CROWD, speed, shortcuts);
        let wide = (n as f32).sqrt();
        let mut x = 0x2545_f491_4f6c_dd1du64;
        for (kind, count, fields) in [("Foe", n, &["place", "goal"][..]), ("Tower", n / 5, &["place"])] {
            for _ in 0..count {
                let who = w.spawn(kind, "x", 0).unwrap();
                for axis in fields.iter().flat_map(|f| ["x", "z"].map(|a| format!("{f}.{a}"))) {
                    x ^= x << 13;
                    x ^= x >> 7;
                    x ^= x << 17;
                    assert!(w.set(who, &axis, Value::Num(wide * (x >> 40) as f32 / (1 << 24) as f32)))
                }
            }
        }
        w
    };
    race(&format!("A crowd of {n}, for {speed:?}, each look"), n * n + n / 5 * n, ticks, make)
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
    let make = |shortcuts| {
        let mut w = world(&src, speed, shortcuts);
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
/// access. There are 960 of them together, and 100 who look at all of them.
fn with_kinds(n: usize) -> String {
    let mut src = "part Life {
    left = 100
    worth = 1
    place: Place
    goal: Place
}
object Eye {
    on update {
        for each life in all(Life) {
            life.left += 1
            life.place += (life.goal - life.place) * 0.01
            life.worth = life.left / 2
            if life.worth > 60 { life.left = 0 }
        }
    }
}
"
    .to_string();
    for k in 0..n {
        let fields: String = (0..k).map(|f| format!("    f{f} = 0\n")).collect();
        src += &format!("object K{k} {{\n{fields}    life: Life\n}}\n")
    }
    src
}
fn kinds(n: usize) {
    let src = with_kinds(n);
    let make = |shortcuts| {
        let mut w = world(&src, Speed::Play, shortcuts);
        (0..100).for_each(|_| _ = w.spawn("Eye", "e", 0).unwrap());
        for i in 0..960 {
            let who = w.spawn(&format!("K{}", i % n), "k", 0).unwrap();
            assert!(w.set(who, "life.goal.z", Value::Num(i as f32)))
        }
        w
    };
    race(&format!("A part that {n} kinds have, for Play, each turn"), 96_000, 30, make)
}
/// What the C compiler makes of it: how much there is to read, how long it takes, and how much machine code comes out.
fn cost(title: &str, src: &str) {
    for speed in [Speed::Edit, Speed::Play] {
        let mut short = check(src).unwrap();
        shortcuts::take(&mut short);
        let text = [check(src).unwrap(), short].map(|p| c::write(&p, "game.jk"));
        let mut ms = [vec![], vec![]];
        let mut code = [None; 2];
        for round in 0..ROUNDS {
            for i in [round % 2, 1 - round % 2] {
                let folder = Folder::new().unwrap();
                let from = Instant::now();
                let file = compile(&folder.0, "game", &text[i], speed).unwrap();
                ms[i].push(from.elapsed().as_nanos() as f64 / 1e6);
                // `size` says how many bytes are code, in the first column of its second line
                let out = Command::new("size").arg(file).output().map(|o| String::from_utf8(o.stdout).unwrap());
                let first = |s: String| s.lines().nth(1)?.split_whitespace().next()?.parse::<u64>().ok();
                code[i] = out.ok().and_then(first)
            }
        }
        let [a, b] = ms.each_mut().map(|t| middle(t));
        let [c, d] = text.map(|t| t.len());
        let code = match code {
            [Some(long), Some(short)] => format!("{long} → {short}"),
            _ => "not measured, because there is no `size` here".into(),
        };
        println!("| {title}, for {speed:?} | {c} → {d} | {a:.0} → {b:.0} | {code} |")
    }
}

fn main() {
    println!("{}\n", compiler().unwrap());
    println!("| Nanoseconds | The long way | With shortcuts | Times as fast |\n| --- | --- | --- | --- |");
    crowd(100, 400, Speed::Play);
    crowd(1_000, 6, Speed::Play);
    crowd(100, 20, Speed::Edit);
    for n in [3, 30, 100, 300] {
        gems(n, 200, Speed::Play)
    }
    gems(100, 20, Speed::Edit);
    [1, 2, 8, 16].into_iter().for_each(kinds);
    println!("\n| | Bytes of C | Milliseconds to compile it | Bytes of code |\n| --- | --- | --- | --- |");
    cost("The crowd", CROWD);
    cost("The gem game", GEMS);
    [2, 8, 16].into_iter().for_each(|n| cost(&format!("A part that {n} kinds have"), &with_kinds(n)))
}
