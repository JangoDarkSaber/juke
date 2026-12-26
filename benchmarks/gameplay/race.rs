//! Everyone does the same work from the same starting values. After the timed part every value has to be the same in all
//! of them, bit for bit, or there is no result. All C is compiled by the same compiler with the same settings.
//!
//! If LUAU names a Luau program, it runs the same work too, with and without its own native code. It calculates with
//! 64 bits, so a bounce can come a tick earlier or later. Of 600 values, 580 have to match in the first three digits.
use juke::{
    Input, Options, Speed, Value, World,
    toolchain::{self, Folder, Library},
};
use std::ffi::c_void;
use std::time::Instant;

const TIMES: usize = 7;
const HZ: u32 = 60;

/// What everyone begins with.
#[allow(dead_code)] // only a guest reads it
pub enum Start<'a> {
    /// The place and the velocity of every spark.
    Sparks(&'a [[f32; 6]]),
    /// For every guard, which mage it goes for, and when it begins. There are as many mages.
    Guards(&'a [(usize, f32)]),
    /// For every tick, what each player does.
    Players(&'a [Vec<Press>]),
}
/// Two directions, whether the player is on the ground, and the buttons for jumping and dashing.
pub type Press = (f32, f32, bool, bool, bool);
/// Somebody else who does the same work, and who is held to the same values. The runtime from before Juke takes part
/// like this, in history/runtime/src/vm/speed.rs.
#[allow(dead_code)] // nobody comes to Juke's own benchmark
pub struct Guest {
    pub name: &'static str,
    /// Does the work of this tick.
    pub tick: Box<dyn FnMut(usize)>,
    /// The bits of one value in the end: whose, and which.
    pub value: Box<dyn Fn(usize, usize) -> u32>,
}
pub type Invite<'a> = &'a dyn Fn(Start) -> Option<Guest>;

struct Lane<'a> {
    name: &'static str,
    tick: Box<dyn FnMut(usize) + 'a>,
    ns: Vec<f64>,
}
fn lane<'a>(name: &'static str, tick: impl FnMut(usize) + 'a) -> Lane<'a> {
    Lane { name, tick: Box::new(tick), ns: vec![] }
}
/// Everyone in turn, several times over, so that a busy moment of this computer does not hit only one of them.
fn race(what: &str, objects: usize, ticks: usize, guest: &mut Option<Guest>, own: Vec<Lane>) {
    let mut all: Vec<Lane> = guest.iter_mut().map(|g| lane(g.name, &mut g.tick)).chain(own).collect();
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
fn world(src: &str, undo: bool, speed: Speed) -> World {
    let how = Options { hz: HZ, max_tasks: 1_000_000, max_objects: 1_000_000, speed, undo, ..Default::default() };
    World::new(src, how).unwrap_or_else(|e| panic!("line {}: {}", e.line, e.message))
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
fn num(v: Option<Value>) -> f32 {
    let Some(Value::Num(v)) = v else { panic!("a number") };
    v
}
/// Whether a guest has the same value, if there is one.
fn agrees(guest: &Option<Guest>, i: usize, what: usize, want: f32) {
    if let Some(g) = guest {
        assert_eq!((g.value)(i, what), want.to_bits(), "{} has another value: {what} of {i}", g.name)
    }
}

fn sparks(n: usize, ticks: usize, invite: Invite) {
    const FIELDS: [&str; 6] = ["place.x", "place.y", "place.z", "velocity.x", "velocity.y", "velocity.z"];
    let mut some = some_numbers();
    let mut one =
        || [some(-50.0, 50.0), some(0.0, 30.0), some(-50.0, 50.0), some(-5.0, 5.0), some(-5.0, 15.0), some(-5.0, 5.0)];
    let start: Vec<[f32; 6]> = (0..n).map(|_| one()).collect();
    let mut juke = world(include_str!("sparks.jk"), true, Speed::Play);
    let (_folder, c) = by_hand("sparks", include_str!("sparks.c"));
    let make = c_fn!(c, "make", extern "C" fn(i32, f32) -> *mut c_void);
    let set = c_fn!(c, "set", extern "C" fn(*mut c_void, i32, *const f32));
    let get = c_fn!(c, "get", extern "C" fn(*mut c_void, i32, i32, i32) -> f32);
    let (structs, columns) =
        (c_fn!(c, "structs", extern "C" fn(*mut c_void)), c_fn!(c, "columns", extern "C" fn(*mut c_void)));
    let hand = make(n as i32, (1.0 / HZ as f64) as f32);
    let mut guest = invite(Start::Sparks(&start));
    let mut all = vec![];
    for (i, v) in start.iter().enumerate() {
        let s = juke.spawn("Spark", "s", 0).unwrap();
        for (f, v) in FIELDS.iter().zip(v) {
            assert!(juke.set(s, f, Value::Num(*v)))
        }
        set(hand, i as i32, v.as_ptr());
        all.push(s)
    }
    race(
        "Sparks, only arithmetic",
        n,
        ticks,
        &mut guest,
        vec![
            lane("Juke", |_| assert!(juke.tick(&[]))),
            lane("C by hand, structs", |_| structs(hand)),
            lane("C by hand, columns", |_| columns(hand)),
        ],
    );
    for (i, s) in all.iter().enumerate() {
        for (j, f) in FIELDS.iter().enumerate() {
            let want = num(juke.get(*s, f));
            let hand = [0, 1].map(|c| get(hand, c, i as i32, j as i32).to_bits());
            assert_eq!(hand, [want.to_bits(); 2], "{f} of {i}");
            agrees(&guest, i, j, want)
        }
    }
    println!("  every value is the same in all of these");
    luau("sparks", include_str!("sparks.luau"), &start.concat(), ticks, |i| {
        ["place.x", "place.y", "place.z"].map(|f| num(juke.get(all[i], f)))
    })
}

fn guards(n: usize, ticks: usize, invite: Invite) {
    let mut some = some_numbers();
    let start: Vec<(usize, f32)> = (0..n).map(|_| (some(0.0, n as f32) as usize % n, some(0.0, 1.0))).collect();
    let src = include_str!("guards.jk");
    let mut juke =
        [(true, Speed::Play), (false, Speed::Play), (true, Speed::Edit)].map(|(undo, speed)| world(src, undo, speed));
    let (_folder, c) = by_hand("guards", include_str!("guards.c"));
    let make = c_fn!(c, "make", extern "C" fn(i32, f32) -> *mut c_void);
    let set = c_fn!(c, "set", extern "C" fn(*mut c_void, i32, i32, f32));
    let get = c_fn!(c, "get", extern "C" fn(*mut c_void, i32, i32) -> f32);
    let tick = c_fn!(c, "tick", extern "C" fn(*mut c_void));
    let hand = make(n as i32, (1.0 / HZ as f64) as f32);
    let mut guest = invite(Start::Guards(&start));
    let mut all =
        |kind: &str| -> Vec<_> { (0..n).map(|_| juke.each_mut().map(|w| w.spawn(kind, "x", 0).unwrap())).collect() };
    let (mages, guards) = (all("Mage"), all("Guard"));
    for (i, ((target, delay), g)) in start.iter().zip(&guards).enumerate() {
        for (w, g) in juke.iter_mut().zip(g) {
            assert!(w.set(*g, "target", Value::Link(mages[*target][0])) && w.set(*g, "delay", Value::Num(*delay)));
        }
        set(hand, i as i32, *target as i32, *delay)
    }
    let [undo, plain, edit] = &mut juke;
    race(
        "Guards and mages, everyday gameplay",
        2 * n,
        ticks,
        &mut guest,
        vec![
            lane("Juke", |_| assert!(undo.tick(&[]))),
            lane("Juke, if errors undid nothing", |_| assert!(plain.tick(&[]))),
            lane("Juke, compiled for editing", |_| assert!(edit.tick(&[]))),
            lane("C by hand", |_| tick(hand)),
        ],
    );
    let mut hits = 0.0;
    for i in 0..n {
        for (what, (who, f)) in
            [(&mages[i], "health.amount"), (&mages[i], "walked"), (&guards[i], "hits"), (&guards[i], "age")]
                .into_iter()
                .enumerate()
        {
            let want = get(hand, i as i32, what as i32);
            for (w, h) in juke.iter().zip(who) {
                assert_eq!(num(w.get(*h, f)).to_bits(), want.to_bits(), "{f} of {i}")
            }
            agrees(&guest, i, what, want);
            if what == 2 {
                hits += want
            }
        }
    }
    println!("  every value is the same in all of these, after {hits} hits");
    let values: Vec<f32> = start.iter().flat_map(|(target, delay)| [*target as f32, *delay]).collect();
    luau("guards", include_str!("guards.luau"), &values, ticks, |i| {
        let of = |who: &[juke::Link; 3], f| num(juke[0].get(who[0], f));
        [of(&mages[i], "health.amount"), of(&mages[i], "walked"), of(&guards[i], "hits")]
    })
}

fn players(n: usize, ticks: usize, invite: Invite) {
    let mut some = some_numbers();
    // everyone holds a direction for a while, jumps about every second and dashes about every two
    let mut held = vec![(0.0, 0.0); n];
    let plan: Vec<Vec<Press>> = (0..ticks)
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
    let mut juke = world(include_str!("../../examples/player.jk"), true, Speed::Play);
    let (_folder, c) = by_hand("player", include_str!("player.c"));
    let make = c_fn!(c, "make", extern "C" fn(i32, i32) -> *mut c_void);
    let tick = c_fn!(c, "tick", extern "C" fn(*mut c_void, *const Input) -> *const [f32; 3]);
    let hand = make(n as i32, HZ as i32);
    let mut guest = invite(Start::Players(&plan));
    let all: Vec<_> = (0..n).map(|i| juke.spawn("Player", "p", i as u64).unwrap()).collect();
    let inputs: Vec<Vec<Input>> = plan
        .iter()
        .map(|t| t.iter().zip(&all).map(|(i, h)| Input::new(*h, i.0, i.1, i.2, i.3, i.4)).collect())
        .collect();
    let mut last = std::ptr::null();
    race(
        "Players of the jump lab, with input and movement",
        n,
        ticks,
        &mut guest,
        vec![
            lane("Juke", |t| assert!(juke.tick(&inputs[t % ticks]))),
            lane("C by hand", |t| last = tick(hand, inputs[t % ticks].as_ptr())),
        ],
    );
    assert!(juke.moves().len() == n);
    // SAFETY: one for each player, until the next tick.
    let hand = unsafe { std::slice::from_raw_parts(last, n) };
    for (i, (m, hand)) in juke.moves().iter().zip(hand).enumerate() {
        assert_eq!(m.d.map(f32::to_bits), hand.map(f32::to_bits), "the move of {i}");
        for (axis, d) in m.d.into_iter().enumerate() {
            agrees(&guest, i, axis, d)
        }
    }
    println!("  every move is the same in all of them");
}

/// From a changed text to the new code running.
fn edits() {
    let small = include_str!("../../examples/player.jk").to_string();
    let guards = include_str!("guards.jk");
    let many: Vec<_> = (0..40)
        .map(|i| ["Health", "Mage", "Guard"].iter().fold(guards.to_string(), |s, n| s.replace(n, &format!("{n}{i}"))))
        .collect();
    let large = many.join("\n");
    println!("\nA live edit, milliseconds from the text to the new code");
    for (name, src) in [("the jump lab", &small), ("40 times the guards", &large)] {
        for speed in [Speed::Edit, Speed::Play] {
            let how = Options { speed, ..Default::default() };
            let mut w = World::new(src, how).unwrap_or_else(|e| panic!("line {}: {}", e.line, e.message));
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

pub fn everything(invite: Invite) {
    println!(
        "{} with -O2, {} processors",
        toolchain::compiler().unwrap(),
        std::thread::available_parallelism().unwrap()
    );
    sparks(10_000, 100, invite);
    sparks(100_000, 20, invite);
    guards(1_000, 300, invite);
    guards(10_000, 60, invite);
    players(1_000, 300, invite);
    edits();
}
