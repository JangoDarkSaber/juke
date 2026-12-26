//! How fast the native compiler's code is, next to this runtime and to C that was written by hand. Run it with
//! `cargo test -p volley_runtime --release speed -- --ignored --nocapture`.
//!
//! Everyone does the same work from the same starting values. After the timed part every value has to be the same in
//! all of them, bit for bit, or there is no result. All C is compiled by the same compiler with the same settings.
//!
//! If LUAU names a Luau program, it runs the same work too, with and without its own native code. It calculates with
//! 64 bits, so a bounce can come a tick earlier or later. Of 600 values, 580 have to match in the first three digits.
use super::*;
use juke::{
    self as native, Speed, Value,
    toolchain::{self, Folder, Library},
};
use std::ffi::c_void;
use std::time::Instant;

const TIMES: usize = 7;
const HZ: u32 = 60;
struct Lane<'a> {
    name: &'static str,
    tick: Box<dyn FnMut(usize) + 'a>,
    ns: Vec<f64>,
}
fn lane<'a>(name: &'static str, tick: impl FnMut(usize) + 'a) -> Lane<'a> {
    Lane { name, tick: Box::new(tick), ns: vec![] }
}
/// Everyone in turn, several times over, so that a busy moment of this computer does not hit only one of them.
fn race(what: &str, objects: usize, ticks: usize, mut all: Vec<Lane>) {
    for round in 0..TIMES {
        for l in &mut all {
            let from = Instant::now();
            for t in 0..ticks {
                (l.tick)(round * ticks + t)
            }
            l.ns.push(from.elapsed().as_nanos() as f64 / (ticks * objects) as f64)
        }
    }
    println!("\n{what}: {objects} objects, {TIMES} times {ticks} ticks, nanoseconds for one object in one tick");
    for l in &mut all {
        l.ns.sort_by(f64::total_cmp);
        println!("  {:<38} {:>9.2}   ({:.2} to {:.2})", l.name, l.ns[TIMES / 2], l.ns[0], l.ns[TIMES - 1])
    }
}
fn by_hand(name: &str, src: &str) -> (Folder, Library) {
    let folder = Folder::new().unwrap();
    let library = Library::open(&toolchain::compile(&folder.0, name, src, Speed::Play).unwrap()).unwrap();
    (folder, library)
}
macro_rules! c_fn {
    ($lib:expr, $name:literal, $t:ty) => {
        // SAFETY: the types are those in the C file.
        unsafe { std::mem::transmute::<*mut c_void, $t>($lib.find($name)) }
    };
}
/// Runs a file in Luau, and compares three values of the first 200 objects.
fn luau(what: &str, src: &str, values: &[f32], ticks: usize, want: impl Fn(usize) -> [f32; 3]) {
    let Ok(program) = std::env::var("LUAU") else { return };
    let folder = Folder::new().unwrap();
    std::fs::write(
        folder.0.join("values.luau"),
        format!("return {{{}}}", format!("{values:?}").trim_matches(['[', ']'])),
    )
    .unwrap();
    let main = folder.0.join("main.luau");
    std::fs::write(&main, src.replace("TICKS_HERE", &ticks.to_string())).unwrap();
    for (name, how) in [("Luau", &["-O2"][..]), ("Luau, with its own native code", &["-O2", "--codegen"])] {
        let out = std::process::Command::new(&program).args(how).arg(&main).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        let numbers = |word: &str| -> Vec<Vec<f64>> {
            let lines = text.lines().filter_map(|l| l.strip_prefix(word));
            lines.map(|l| l.split_whitespace().map(|n| n.parse().unwrap()).collect()).collect()
        };
        let mut ns: Vec<f64> = numbers("ns").concat();
        ns.sort_by(f64::total_cmp);
        println!("  {name:<38} {:>9.2}   ({:.2} to {:.2})", ns[TIMES / 2], ns[0], ns[TIMES - 1]);
        let (mut count, mut off) = (0, 0);
        for (i, got) in numbers("at").iter().enumerate() {
            for (got, want) in got.iter().zip(want(i)) {
                count += 1;
                off += ((got - want as f64).abs() > 1e-3 * (1.0 + want.abs() as f64)) as u32
            }
        }
        assert!(count == 600 && off <= 20, "{what}: {off} of {count} values are different")
    }
}
fn native_world(src: &str, undo: bool, speed: Speed) -> native::World {
    let how =
        native::Options { hz: HZ, max_tasks: 1_000_000, max_objects: 1_000_000, speed, undo, ..Default::default() };
    native::World::new(src, how).unwrap_or_else(|e| panic!("line {}: {}", e.line, e.message))
}
fn old_world(src: &str) -> World {
    World::new(src, HZ, 1_000_000).unwrap_or_else(|e| panic!("line {}: {}", e.at.line, e.message))
}
fn some_numbers() -> impl FnMut(f32, f32) -> f32 {
    let mut x = 0x2545_f491_4f6c_dd1du64;
    move |from, to| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        from + (to - from) * ((x >> 40) as f32 / (1u64 << 24) as f32)
    }
}
fn num(v: Option<Value>) -> u32 {
    let Some(Value::Num(v)) = v else { panic!("a number") };
    v.to_bits()
}
fn old_num(w: &World, h: Handle, field: &str) -> u32 {
    let (f, axis) = field.split_once('.').unwrap_or((field, "x"));
    match w.object(h).unwrap().field(f) {
        Some(Slot::Val(Val::Num(v))) => v.to_bits(),
        Some(Slot::Val(Val::Vec(v))) => v[["x", "y", "z"].iter().position(|a| *a == axis).unwrap()].to_bits(),
        _ => panic!("{field}"),
    }
}

fn sparks(n: usize, ticks: usize) {
    const FIELDS: [&str; 6] = ["place.x", "place.y", "place.z", "velocity.x", "velocity.y", "velocity.z"];
    let (mut old, mut new) = (
        old_world(include_str!("../../bench/sparks.vol")),
        native_world(include_str!("../../../../benchmarks/gameplay/sparks.jk"), true, Speed::Play),
    );
    let (_folder, c) = by_hand("sparks", include_str!("../../../../benchmarks/gameplay/sparks.c"));
    let make = c_fn!(c, "make", extern "C" fn(i32, f32) -> *mut c_void);
    let set = c_fn!(c, "set", extern "C" fn(*mut c_void, i32, *const f32));
    let get = c_fn!(c, "get", extern "C" fn(*mut c_void, i32, i32, i32) -> f32);
    let (structs, columns) =
        (c_fn!(c, "structs", extern "C" fn(*mut c_void)), c_fn!(c, "columns", extern "C" fn(*mut c_void)));
    let hand = make(n as i32, old.dt);
    let mut some = some_numbers();
    let mut values = vec![];
    let all: Vec<_> = (0..n)
        .map(|i| {
            let (a, b) = (old.spawn("Spark", "s", 0).unwrap(), new.spawn("Spark", "s", 0).unwrap());
            let v = [
                some(-50.0, 50.0),
                some(0.0, 30.0),
                some(-50.0, 50.0),
                some(-5.0, 5.0),
                some(-5.0, 15.0),
                some(-5.0, 5.0),
            ];
            old.set_field(a, "place", Val::Vec([v[0], v[1], v[2]]));
            old.set_field(a, "velocity", Val::Vec([v[3], v[4], v[5]]));
            for (f, v) in FIELDS.iter().zip(v) {
                assert!(new.set(b, f, Value::Num(v)))
            }
            set(hand, i as i32, v.as_ptr());
            values.extend(v);
            (a, b)
        })
        .collect();
    race(
        "Sparks, only arithmetic",
        n,
        ticks,
        vec![
            lane("reference runtime", |_| assert!(old.tick(std::iter::empty()))),
            lane("native", |_| assert!(new.tick(&[]))),
            lane("C by hand, structs", |_| structs(hand)),
            lane("C by hand, columns", |_| columns(hand)),
        ],
    );
    for (i, (a, b)) in all.iter().enumerate() {
        for (j, f) in FIELDS.iter().enumerate() {
            let want = old_num(&old, *a, f);
            let hand = [0, 1].map(|c| get(hand, c, i as i32, j as i32).to_bits());
            assert_eq!([num(new.get(*b, f)), hand[0], hand[1]], [want; 3], "{f} of {i}")
        }
    }
    println!("  every value is the same in all of these");
    luau("sparks", include_str!("../../../../benchmarks/gameplay/sparks.luau"), &values, ticks, |i| {
        ["place.x", "place.y", "place.z"].map(|f| f32::from_bits(old_num(&old, all[i].0, f)))
    })
}

fn guards(n: usize, ticks: usize) {
    let (mut old, src) =
        (old_world(include_str!("../../bench/guards.vol")), include_str!("../../../../benchmarks/gameplay/guards.jk"));
    let mut new = [(true, Speed::Play), (false, Speed::Play), (true, Speed::Edit)]
        .map(|(undo, speed)| native_world(src, undo, speed));
    let (_folder, c) = by_hand("guards", include_str!("../../../../benchmarks/gameplay/guards.c"));
    let make = c_fn!(c, "make", extern "C" fn(i32, f32) -> *mut c_void);
    let set = c_fn!(c, "set", extern "C" fn(*mut c_void, i32, i32, f32));
    let get = c_fn!(c, "get", extern "C" fn(*mut c_void, i32, i32) -> f32);
    let tick = c_fn!(c, "tick", extern "C" fn(*mut c_void));
    let hand = make(n as i32, old.dt);
    let mut some = some_numbers();
    let mut all = |kind: &str| -> Vec<_> {
        (0..n)
            .map(|_| (old.spawn(kind, "x", 0).unwrap(), new.each_mut().map(|w| w.spawn(kind, "x", 0).unwrap())))
            .collect()
    };
    let (mages, guards) = (all("Mage"), all("Guard"));
    let mut values = vec![];
    for (i, (a, b)) in guards.iter().enumerate() {
        let (target, delay) = (some(0.0, n as f32) as usize % n, some(0.0, 1.0));
        old.set_field(*a, "target", Val::Handle(mages[target].0));
        old.set_field(*a, "delay", Val::Num(delay));
        for (w, g) in new.iter_mut().zip(b) {
            assert!(w.set(*g, "target", Value::Link(mages[target].1[0])) && w.set(*g, "delay", Value::Num(delay)));
        }
        set(hand, i as i32, target as i32, delay);
        values.extend([target as f32, delay])
    }
    let [undo, plain, edit] = &mut new;
    race(
        "Guards and mages, everyday gameplay",
        2 * n,
        ticks,
        vec![
            lane("reference runtime", |_| assert!(old.tick(std::iter::empty()))),
            lane("native", |_| assert!(undo.tick(&[]))),
            lane("native, if errors undid nothing", |_| assert!(plain.tick(&[]))),
            lane("native, compiled for editing", |_| assert!(edit.tick(&[]))),
            lane("C by hand", |_| tick(hand)),
        ],
    );
    let mut hits = 0.0;
    for i in 0..n {
        let ((m, m2), (g, g2)) = (&mages[i], &guards[i]);
        for (what, (h, h2, f, f2)) in [
            (m, m2, "amount", "health.amount"),
            (m, m2, "walked", "walked"),
            (g, g2, "hits", "hits"),
            (g, g2, "age", "age"),
        ]
        .into_iter()
        .enumerate()
        {
            let want = old_num(&old, *h, f);
            let hand = get(hand, i as i32, what as i32);
            for (w, h) in new.iter().zip(h2) {
                assert_eq!([num(w.get(*h, f2)), hand.to_bits()], [want; 2], "{f} of {i}")
            }
            if what == 2 {
                hits += hand
            }
        }
    }
    println!("  every value is the same in all of these, after {hits} hits");
    luau("guards", include_str!("../../../../benchmarks/gameplay/guards.luau"), &values, ticks, |i| {
        let of = |h, f| f32::from_bits(old_num(&old, h, f));
        [of(mages[i].0, "amount"), of(mages[i].0, "walked"), of(guards[i].0, "hits")]
    })
}

fn players(n: usize, ticks: usize) {
    let (mut old, mut new) = (
        old_world(include_str!("../../../game/player.vol")),
        native_world(include_str!("../../../../examples/player.jk"), true, Speed::Play),
    );
    let (_folder, c) = by_hand("player", include_str!("../../../../benchmarks/gameplay/player.c"));
    let make = c_fn!(c, "make", extern "C" fn(i32, i32) -> *mut c_void);
    let tick = c_fn!(c, "tick", extern "C" fn(*mut c_void, *const native::Input) -> *const [f32; 3]);
    let hand = make(n as i32, HZ as i32);
    let all: Vec<_> = (0..n)
        .map(|i| (old.spawn("Player", "p", i as u64).unwrap(), new.spawn("Player", "p", i as u64).unwrap()))
        .collect();
    let mut some = some_numbers();
    // everyone holds a direction for a while, jumps about every second and dashes about every two
    let mut held = vec![(0.0, 0.0); n];
    let plan: Vec<Vec<(f32, f32, bool, bool, bool)>> = (0..ticks)
        .map(|_| {
            held.iter_mut()
                .map(|h| {
                    if some(0.0, 1.0) < 0.05 {
                        *h = (some(-1.0, 1.0), if some(0.0, 1.0) < 0.5 { 0.0 } else { some(-1.0, 1.0) })
                    }
                    (h.0, h.1, some(0.0, 1.0) < 0.6, some(0.0, 1.0) < 0.017, some(0.0, 1.0) < 0.008)
                })
                .collect()
        })
        .collect();
    let for_old: Vec<Vec<_>> = plan
        .iter()
        .map(|t| t.iter().zip(&all).map(|(i, h)| (h.0, Input { x: i.0, y: i.1, jump: i.3, dash: i.4 }, i.2)).collect())
        .collect();
    let for_new: Vec<Vec<_>> = plan
        .iter()
        .map(|t| t.iter().zip(&all).map(|(i, h)| native::Input::new(h.1, i.0, i.1, i.2, i.3, i.4)).collect())
        .collect();
    let mut last = std::ptr::null();
    race(
        "Players of the jump lab, with input and movement",
        n,
        ticks,
        vec![
            lane("reference runtime", |t| assert!(old.tick(for_old[t % ticks].iter().copied()))),
            lane("native", |t| assert!(new.tick(&for_new[t % ticks]))),
            lane("C by hand", |t| last = tick(hand, for_new[t % ticks].as_ptr())),
        ],
    );
    assert!(old.moves.len() == n && new.moves().len() == n);
    // SAFETY: one for each player, until the next tick.
    let hand = unsafe { std::slice::from_raw_parts(last, n) };
    let bits = |d: [f32; 3]| d.map(f32::to_bits);
    for i in 0..n {
        assert_eq!([bits(new.moves()[i].d), bits(hand[i])], [bits(old.moves[i].d); 2], "the move of {i}")
    }
    println!("  every move is the same in all of them");
}

/// From a changed text to the new code running.
fn edits() {
    let small = include_str!("../../../../examples/player.jk").to_string();
    let guards = include_str!("../../../../benchmarks/gameplay/guards.jk");
    let many: Vec<_> = (0..40)
        .map(|i| ["Health", "Mage", "Guard"].iter().fold(guards.to_string(), |s, n| s.replace(n, &format!("{n}{i}"))))
        .collect();
    let large = many.join("\n");
    println!("\nA live edit, milliseconds from the text to the new code");
    for (name, src) in [("the jump lab", &small), ("40 times the guards", &large)] {
        for speed in [Speed::Edit, Speed::Play] {
            let how = native::Options { speed, ..Default::default() };
            let mut w = native::World::new(src, how).unwrap_or_else(|e| panic!("line {}: {}", e.line, e.message));
            let mut ms: Vec<f64> = (0..15)
                .map(|i| {
                    let src = &format!("{src}\n// {i}");
                    let from = Instant::now();
                    w.reload(src).unwrap_or_else(|e| panic!("{}", e.message));
                    from.elapsed().as_secs_f64() * 1e3
                })
                .collect();
            ms.sort_by(f64::total_cmp);
            println!(
                "  {name}, {} lines, to {speed:?}: {:.0} ({:.0} to {:.0})",
                src.lines().count(),
                ms[7],
                ms[0],
                ms[14]
            );
        }
    }
}

#[test]
#[ignore = "takes a minute, and only means something with --release"]
fn speed() {
    println!(
        "{} with -O2, {} processors",
        toolchain::compiler().unwrap(),
        std::thread::available_parallelism().unwrap()
    );
    sparks(10_000, 100);
    sparks(100_000, 20);
    guards(1_000, 300);
    guards(10_000, 60);
    players(1_000, 300);
    edits();
}
