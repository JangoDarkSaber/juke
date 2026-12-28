//! Everyone does the same work from the same starting values. After the timed part every value has to be the same in all
//! of them, bit for bit, or there is no result. All C is compiled by the same compiler with the same settings.
//!
//! If LUAU names a Luau program, it runs the same work too, with and without its own native code. It calculates with
//! 64 bits, so a bounce can come a tick earlier or later. Of 600 values, 580 have to match in the first three digits.
use juke::{
    Input, Link, Options, Speed, Value, World,
    toolchain::{self, Folder, Library},
};
use std::ffi::c_void;
use std::time::Instant;

#[path = "in_rust.rs"]
mod in_rust;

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
    /// Nanoseconds: the mean of each round, and every single tick.
    rounds: Vec<f64>,
    ticks: Vec<f64>,
}
fn lane<'a>(name: &'static str, tick: impl FnMut(usize) + 'a) -> Lane<'a> {
    Lane { name, tick: Box::new(tick), rounds: vec![], ticks: vec![] }
}
/// Everyone in turn, several times over, so that a busy moment of this computer does not hit only one of them.
fn race(title: &str, (count, what): (usize, &str), ticks: usize, guest: &mut Option<Guest>, own: Vec<Lane>) {
    let mut all: Vec<Lane> = guest.iter_mut().map(|g| lane(g.name, &mut g.tick)).chain(own).collect();
    for round in 0..TIMES {
        for l in &mut all {
            for t in 0..ticks {
                let from = Instant::now();
                (l.tick)(round * ticks + t);
                l.ticks.push(from.elapsed().as_nanos() as f64 / count as f64)
            }
            l.rounds.push(l.ticks[round * ticks..].iter().sum::<f64>() / ticks as f64)
        }
    }
    println!("\n{title}: {count} {what}, {TIMES} times {ticks} ticks, nanoseconds for each in one tick");
    println!("  {:<42} {:>7}   {:<16} 95% of the ticks", "", "median", "all rounds");
    for l in &mut all {
        l.rounds.sort_by(f64::total_cmp);
        l.ticks.sort_by(f64::total_cmp);
        let range = format!("{:.2} to {:.2}", l.rounds[0], l.rounds[TIMES - 1]);
        let slow = l.ticks[l.ticks.len() * 95 / 100];
        println!("  {:<42} {:>7.2}   {range:<16} under {slow:.2}", l.name, l.rounds[TIMES / 2])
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
    let dt = (1.0 / HZ as f64) as f32;
    let hand = make(n as i32, dt);
    let one = |v: &[f32; 6]| in_rust::sparks::Spark { place: [v[0], v[1], v[2]], velocity: [v[3], v[4], v[5]] };
    let mut in_structs: Vec<_> = start.iter().map(one).collect();
    let mut in_columns: [Vec<f32>; 6] = std::array::from_fn(|i| start.iter().map(|v| v[i]).collect());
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
        (n, "objects"),
        ticks,
        &mut guest,
        vec![
            lane("Juke", |_| assert!(juke.tick(&[]))),
            lane("C by hand, structs", |_| structs(hand)),
            lane("C by hand, columns", |_| columns(hand)),
            lane("Rust, structs", |_| in_rust::sparks::structs(&mut in_structs, dt)),
            lane("Rust, columns", |_| in_rust::sparks::columns(&mut in_columns, dt)),
        ],
    );
    for (i, s) in all.iter().enumerate() {
        for (j, f) in FIELDS.iter().enumerate() {
            let want = num(juke.get(*s, f));
            let [a, b] = [0, 1].map(|c| get(hand, c, i as i32, j as i32));
            let c = if j < 3 { in_structs[i].place[j] } else { in_structs[i].velocity[j - 3] };
            assert_eq!([a, b, c, in_columns[j][i]].map(f32::to_bits), [want.to_bits(); 4], "{f} of {i}");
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
    let safe_make = c_fn!(c, "safe_make", extern "C" fn(i32, f32) -> *mut c_void);
    let safe_set = c_fn!(c, "safe_set", extern "C" fn(*mut c_void, i32, i32, f32));
    let safe_get = c_fn!(c, "safe_get", extern "C" fn(*mut c_void, i32, i32) -> f32);
    let safe_tick = c_fn!(c, "safe_tick", extern "C" fn(*mut c_void));
    let safe_undo = c_fn!(c, "safe_undo", extern "C" fn(*mut c_void));
    let dt = (1.0 / HZ as f64) as f32;
    let (hand, safe) = (make(n as i32, dt), safe_make(n as i32, dt));
    let mut rust = in_rust::guards::Game::new(&start, dt);
    let mut guest = invite(Start::Guards(&start));
    let mut all =
        |kind: &str| -> Vec<_> { (0..n).map(|_| juke.each_mut().map(|w| w.spawn(kind, "x", 0).unwrap())).collect() };
    let (mages, guards) = (all("Mage"), all("Guard"));
    for (i, ((target, delay), g)) in start.iter().zip(&guards).enumerate() {
        for (w, g) in juke.iter_mut().zip(g) {
            assert!(w.set(*g, "target", Value::Link(mages[*target][0])) && w.set(*g, "delay", Value::Num(*delay)));
        }
        set(hand, i as i32, *target as i32, *delay);
        safe_set(safe, i as i32, *target as i32, *delay)
    }
    let [undo, plain, edit] = &mut juke;
    race(
        "Guards and mages, everyday gameplay",
        (2 * n, "objects"),
        ticks,
        &mut guest,
        vec![
            lane("Juke", |_| assert!(undo.tick(&[]))),
            lane("Juke, if errors undid nothing", |_| assert!(plain.tick(&[]))),
            lane("Juke, compiled for editing", |_| assert!(edit.tick(&[]))),
            lane("C by hand", |_| tick(hand)),
            lane("C by hand, with links and undoing", |_| safe_tick(safe)),
            lane("Rust, with links and undoing", |_| rust.tick()),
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
            let (m, g) = (&rust.mages[i], &rust.guards[i]);
            let same = [safe_get(safe, i as i32, what as i32), [m.amount, m.walked, g.hits, g.age][what]];
            assert_eq!(same.map(f32::to_bits), [want.to_bits(); 2], "{f} of {i}");
            for (w, h) in juke.iter().zip(who) {
                assert_eq!(num(w.get(*h, f)).to_bits(), want.to_bits(), "{f} of {i}")
            }
            agrees(&guest, i, what, want);
            if what == 2 {
                hits += want
            }
        }
    }
    // the last step can still be undone, and that comes to the same in C and in Rust
    let last = rust.guards[n - 1].age;
    rust.undo();
    safe_undo(safe);
    let same = |(i, g): (usize, &in_rust::guards::Guard)| {
        [g.age, g.hits, rust.mages[i].amount] == [3, 2, 0].map(|what| safe_get(safe, i as i32, what))
    };
    assert!(rust.guards.iter().enumerate().all(same) && rust.guards[n - 1].age <= last);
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
        (n, "objects"),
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

/// Everybody looks at everybody. Nobody comes or goes, and nobody but Juke checks whether the others are still there.
fn crowd(n: usize, ticks: usize) {
    // as it is, and with other numbers of enemies who are asked at once whether they are close
    let ways = [
        ("Juke", Speed::Play, None, true),
        ("Juke, asking 32 at once, with every root", Speed::Play, Some(32), false),
        ("Juke, asking one by one", Speed::Play, Some(0), true),
        ("Juke, asking 8 at once", Speed::Play, Some(8), true),
        ("Juke, asking 16 at once", Speed::Play, Some(16), true),
        ("Juke, asking 64 at once", Speed::Play, Some(64), true),
        ("Juke, compiled for editing", Speed::Edit, None, true),
    ];
    use in_rust::crowd::{Columns, Foe, Tower, structs as in_structs};
    let mut some = some_numbers();
    let wide = (n as f32).sqrt(); // so that about two others are close to everyone, however many there are
    let mut place = || [some(0.0, wide), 0.0, some(0.0, wide)];
    let foes: Vec<Foe> = (0..n).map(|_| Foe { place: place(), goal: place() }).collect();
    let towers: Vec<Tower> = (0..n / 5).map(|_| Tower { place: place(), target: None, closest: 0.0 }).collect();
    let dt = (1.0 / HZ as f64) as f32;
    let mut juke = ways.map(|(_, speed, many, guards)| {
        World::new(include_str!("crowd.jk"), Options { hz: HZ, speed, many, guards, ..Default::default() }).unwrap()
    });
    let (_folder, c) = by_hand("crowd", include_str!("crowd.c"));
    let make = c_fn!(c, "make", extern "C" fn(i32, i32, f32) -> *mut c_void);
    let set_foe = c_fn!(c, "set_foe", extern "C" fn(*mut c_void, i32, *const f32));
    let set_tower = c_fn!(c, "set_tower", extern "C" fn(*mut c_void, i32, *const f32));
    let foe = c_fn!(c, "foe", extern "C" fn(*mut c_void, i32, i32) -> f32);
    let tower = c_fn!(c, "tower", extern "C" fn(*mut c_void, i32, i32) -> f32);
    let (structs, columns) =
        (c_fn!(c, "structs", extern "C" fn(*mut c_void)), c_fn!(c, "columns", extern "C" fn(*mut c_void)));
    let hand = [0, 1].map(|_| make(n as i32, towers.len() as i32, dt));
    let (mut in_juke, mut towers_in_juke) = (vec![], vec![]);
    for (i, f) in foes.iter().enumerate() {
        let values = [f.place, f.goal].concat();
        hand.iter().for_each(|h| set_foe(*h, i as i32, values.as_ptr()));
        in_juke.push(juke.each_mut().map(|w| {
            let link = w.spawn("Foe", "f", 0).unwrap();
            for (name, v) in ["place.x", "place.y", "place.z", "goal.x", "goal.y", "goal.z"].iter().zip(&values) {
                assert!(w.set(link, name, Value::Num(*v)))
            }
            link
        }))
    }
    for (i, t) in towers.iter().enumerate() {
        hand.iter().for_each(|h| set_tower(*h, i as i32, t.place.as_ptr()));
        towers_in_juke.push(juke.each_mut().map(|w| {
            let link = w.spawn("Tower", "t", 0).unwrap();
            assert!(["place.x", "place.y", "place.z"].iter().zip(t.place).all(|(name, v)| w.set(
                link,
                name,
                Value::Num(v)
            )));
            link
        }))
    }
    let (mut a, mut towers_a) = (foes.clone(), towers.clone());
    let (mut b, mut towers_b) = (Columns::new(&foes), towers.clone());
    let mut lanes: Vec<Lane> =
        juke.iter_mut().zip(ways).map(|(w, (name, ..))| lane(name, |_| assert!(w.tick(&[])))).collect();
    lanes.extend([
        lane("C by hand, structs", |_| structs(hand[0])),
        lane("C by hand, columns, 64 at a time", |_| columns(hand[1])),
        lane("Rust, structs", |_| in_structs(&mut a, &mut towers_a, dt)),
        lane("Rust, columns, 64 at a time", |_| b.tick(&mut towers_b, dt)),
    ]);
    race(
        &format!("A crowd of {n} enemies and {} towers, everybody looks at every enemy", towers.len()),
        (n * n + towers.len() * n, "looks"),
        ticks,
        &mut None,
        lanes,
    );
    for (i, links) in in_juke.iter().enumerate() {
        for (axis, f) in ["place.x", "place.y", "place.z"].iter().enumerate() {
            let want = foe(hand[0], i as i32, axis as i32).to_bits();
            let native = [foe(hand[1], i as i32, axis as i32), a[i].place[axis], b.place(i)[axis]].map(f32::to_bits);
            assert_eq!(native, [want; 3], "{f} of {i}");
            for (w, l) in juke.iter().zip(links) {
                assert_eq!(num(w.get(*l, f)).to_bits(), want, "{f} of {i}")
            }
        }
    }
    for (i, links) in towers_in_juke.iter().enumerate() {
        let (closest, target) = (tower(hand[0], i as i32, 0), tower(hand[0], i as i32, 1) as usize);
        assert_eq!([tower(hand[1], i as i32, 0), tower(hand[1], i as i32, 1)], [closest, target as f32]);
        assert_eq!([&towers_a[i], &towers_b[i]].map(|t| (t.closest, t.target)), [(closest, Some(target)); 2]);
        for (j, (w, l)) in juke.iter().zip(links).enumerate() {
            assert_eq!(num(w.get(*l, "closest")).to_bits(), closest.to_bits());
            assert_eq!(w.get(*l, "target"), Some(Value::Link(in_juke[target][j])))
        }
    }
    println!("  every value is the same in all of these")
}

/// Somebody who plays the game in examples/gems badly: runs in circles and uses everything there is. Gives back whether
/// this tick begins a new game.
fn play(game: Link, playing: bool, t: usize) -> (Input, bool) {
    let (y, x) = (t as f32 / 40.0).sin_cos();
    let press = |every: usize| t % every == 0;
    let jump = if playing { press(90) } else { press(60) };
    (Input::new(game, x, y, true, jump, press(50)), !playing && press(60))
}
fn how_many(w: &World) -> usize {
    ["Hero", "Wolf", "Archer", "Bolt", "Arrow", "Gem"].iter().map(|k| w.all(k).len()).sum()
}
fn whole_game() {
    println!("\nA whole game: examples/gems, microseconds for one tick with everything in it");
    for speed in [Speed::Play, Speed::Edit] {
        let mut w = world(include_str!("../../examples/gems/gems.jk"), true, speed);
        let game = w.spawn("Game", "Game", 0).unwrap();
        let (mut us, mut most, mut games) = (vec![], 0, 0);
        for t in 0..20_000 {
            let (input, begins) = play(game, w.get(game, "playing") == Some(Value::Bool(true)), t);
            games += begins as u32;
            let from = Instant::now();
            assert!(w.tick(&[input]));
            us.push(from.elapsed().as_nanos() as f64 / 1e3);
            most = most.max(how_many(&w));
        }
        us.sort_by(f64::total_cmp);
        println!(
            "  Juke, {speed:?}: median {:.2}, 95% under {:.2}, all under {:.0}. {games} games, up to {most} objects",
            us[us.len() / 2],
            us[us.len() * 95 / 100],
            us[us.len() - 1].ceil()
        )
    }
}

/// What is changed in a text: every pair is something that is in it, and what stands there afterward.
type Change = Vec<(&'static str, String)>;
/// A program in the middle of its work, and what somebody changes in it.
struct Edited {
    name: &'static str,
    text: String,
    /// Hands over the world, and how many objects are in it.
    world: fn(&str, Speed) -> (World, usize),
    /// The number is another one every time, so that no text comes twice.
    number: fn(usize) -> Change,
    logic: fn(usize) -> Change,
    /// Everyone gets a new part with a field, and a call to it.
    structure: fn(usize) -> Change,
    /// Where that can be seen: the number, and the field of the new part.
    looks: [(&'static str, &'static str); 2],
}
const TIRED: &str = "part Stamina {\n    left = 0\n    function tire() { left += 1 }\n}\n";
/// The jump lab, the game in examples/gems, and 40 times the guards. Each with somebody in it.
fn programs() -> [Edited; 3] {
    let guards = include_str!("guards.jk");
    let many =
        |i: usize| ["Health", "Mage", "Guard"].iter().fold(guards.to_string(), |s, n| s.replace(n, &format!("{n}{i}")));
    [
        Edited {
            name: "The jump lab",
            text: include_str!("../../examples/player.jk").into(),
            world: |text, speed| {
                let mut w = world(text, true, speed);
                w.spawn("Player", "Player", 0).unwrap();
                (w, 1)
            },
            number: |i| vec![("run_speed = 6m/s", format!("run_speed = 6.{:03}m/s", i + 1))],
            logic: |i| vec![("can_jump and wants_jump {", format!("can_jump and wants_jump and dt < {}s {{", i + 1))],
            structure: |i| {
                vec![
                    ("object Player {", format!("{TIRED}// {i}\nobject Player {{\n    stamina: Stamina")),
                    ("body.gravity = gravity", "body.gravity = gravity\n        stamina.tire()".into()),
                ]
            },
            looks: [("Player", "run_speed"), ("Player", "stamina.left")],
        },
        Edited {
            name: "The game in examples/gems",
            text: include_str!("../../examples/gems/gems.jk").into(),
            // in the middle of a game, with everything in it
            world: |text, speed| {
                let mut w = world(text, true, speed);
                let game = w.spawn("Game", "Game", 0).unwrap();
                let mut t = 0;
                while how_many(&w) < 15 || w.all("Archer").is_empty() {
                    let playing = w.get(game, "playing") == Some(Value::Bool(true));
                    assert!(w.tick(&[play(game, playing, t).0]) && t < 100_000);
                    t += 1
                }
                let n = how_many(&w) + 1;
                (w, n)
            },
            number: |i| vec![("pause = 1.5s ", format!("pause = 1.{:03}s ", i + 1))],
            logic: |i| vec![("if far < closest {", format!("if far < closest and foe.speed < {}m/s {{", i + 9))],
            structure: |i| {
                vec![
                    ("part Foe {", format!("{TIRED}// {i}\npart Foe {{\n    stamina: Stamina")),
                    ("    function is_free() {", "    function is_free() {\n        stamina.tire()".into()),
                ]
            },
            looks: [("Game", "pause"), ("Wolf", "foe.stamina.left")],
        },
        Edited {
            name: "40 times the guards",
            text: (0..40).map(many).collect::<Vec<_>>().join("\n"),
            // 25 of each of the 80 kinds
            world: |text, speed| {
                let mut w = world(text, true, speed);
                for i in 0..1000 {
                    let mage = w.spawn(&format!("Mage{}", i / 25), &format!("m{i}"), 0).unwrap();
                    let guard = w.spawn(&format!("Guard{}", i / 25), &format!("g{i}"), 0).unwrap();
                    assert!(w.set(guard, "target", Value::Link(mage)))
                }
                (w, 2000)
            },
            number: |i| vec![("damage = 10", format!("damage = {}", i + 11))],
            logic: |i| vec![("cooldown.finished() {", format!("cooldown.finished() and hits < {} {{", i + 1000))],
            structure: |i| {
                vec![
                    ("object Guard0 {", format!("{TIRED}// {i}\nobject Guard0 {{\n    stamina: Stamina")),
                    ("        age += dt", "        age += dt\n        stamina.tire()".into()),
                ]
            },
            looks: [("Guard0", "damage"), ("Guard0", "stamina.left")],
        },
    ]
}
fn changed(text: &str, how: Change) -> String {
    how.into_iter().fold(text.to_string(), |s, (from, to)| {
        assert!(s.contains(from), "{from:?} is not in the text");
        s.replacen(from, &to, 1)
    })
}
/// How long it takes until a world is there, if there is none: the first one of this process, for which the runtime has to
/// be compiled, and others later on, as in an editor that starts and stops a game. This has to come before everything else.
pub fn opening() {
    println!("\nOpening a world when there is none, milliseconds");
    for (i, p) in programs().iter().enumerate() {
        let mut open = || {
            let from = Instant::now();
            let w = World::new(&p.text, Options { speed: Speed::Edit, ..Default::default() });
            let ms = from.elapsed().as_nanos() as f64 / 1e6;
            w.map(|_| ms).unwrap_or_else(|e| panic!("line {}: {}", e.line, e.message))
        };
        if i == 0 {
            println!("  {}, the first one: {:.0}", p.name, open())
        }
        let mut next: Vec<f64> = (0..11).map(|_| open()).collect();
        next.sort_by(f64::total_cmp);
        println!("  {}, the next ones: {:.0} ({:.0} to {:.0})", p.name, next[5], next[0], next[10])
    }
}
/// From a changed text to the end of the next tick with the new code, for four kinds of changes. Each is made to the same
/// text, and then taken back. That compiles nothing, because the code from before is still loaded, so it shows what it
/// costs to take code into the world. A comment changes nothing that runs: it shows what the tools cost by themselves.
pub fn edits() {
    const TIMES: usize = 7;
    println!("\nA live edit, milliseconds from the changed text to the end of the next tick");
    for p in programs() {
        for speed in [Speed::Edit, Speed::Play] {
            let (mut w, objects) = (p.world)(&p.text, speed);
            println!("  {}, {} lines, {objects} objects, compiled for {speed:?}", p.name, p.text.lines().count());
            let [(who, number), (tired, left)] = p.looks;
            let looks = |w: &World| w.tuning(w.all(who)[0], number).unwrap().0;
            for kind in ["a comment", "a number", "logic", "a new part"] {
                let (mut there, mut front, mut back) = (vec![], vec![], vec![]);
                for i in 0..TIMES {
                    let text = match kind {
                        "a comment" => format!("{}\n// {i}", p.text),
                        "a number" => changed(&p.text, (p.number)(i)),
                        "logic" => changed(&p.text, (p.logic)(i)),
                        _ => changed(&p.text, (p.structure)(i)),
                    };
                    let ms = |from: Instant| from.elapsed().as_nanos() as f64 / 1e6;
                    let before = looks(&w);
                    let from = Instant::now();
                    w.reload(&text).unwrap_or_else(|e| panic!("line {}: {}", e.line, e.message));
                    assert!(w.tick(&[]));
                    there.push(ms(from));
                    // the new code is what runs
                    assert_eq!(looks(&w) != before, kind == "a number", "{kind}");
                    let left = w.get(w.all(tired)[0], left);
                    assert_eq!(left, (kind == "a new part").then_some(Value::Num(1.0)), "{kind}");
                    // Juke's own work: reading the text, checking it, and writing the C
                    let from = Instant::now();
                    std::hint::black_box(juke::c::write(&juke::check::check(&text).unwrap(), "game.jk"));
                    front.push(ms(from));
                    let from = Instant::now();
                    w.reload(&p.text).unwrap_or_else(|e| panic!("{}", e.message));
                    back.push(ms(from));
                    assert_eq!(looks(&w), before)
                }
                let [there, front, back] = [there, front, back].map(|mut all| {
                    all.sort_by(f64::total_cmp);
                    all
                });
                println!(
                    "    {kind}: {:.0} ({:.0} to {:.0}). Of that, Juke itself {:.1}, and into the world {:.2}",
                    there[TIMES / 2],
                    there[0],
                    there[TIMES - 1],
                    front[TIMES / 2],
                    back[TIMES / 2]
                )
            }
        }
    }
    let mut w = (programs()[0].world)(include_str!("../../examples/player.jk"), Speed::Edit).0;
    let me = w.all("Player")[0];
    let from = Instant::now();
    (0..10_000).for_each(|i| assert!(w.tune(me, "run_speed", Some(i as f32))));
    println!("  One tuned value of one object, while it runs: {:.5}", from.elapsed().as_nanos() as f64 / 1e10);
    into_the_world()
}
/// The part of an edit that depends on how much there is in the world. Both versions are compiled already, and the world goes
/// from one to the other and back.
fn into_the_world() {
    let fields = |n: usize| (0..n).map(|i| format!("    f{i} = {i}\n")).collect::<String>();
    let one_more = "    one_more = 3\n";
    let thing = |size: u32, more: &str, step: u32| {
        let state = fields(12) + more;
        format!(
            "object Thing {{\n    tuning {{ size = {size} }}\n    n = 0\n{state}    on update {{ n += {step} * size }}\n}}"
        )
    };
    let lists = |more: &str, many: u32| {
        let part = format!("part Piece {{\n{}{more}}}\n", fields(32));
        part + &format!("object Thing {{\n    pieces: list of Piece\n    on update {{ pieces.resize({many}) }}\n}}")
    };
    let texts = |step: u32| {
        let says: String = (1..=2000).map(|i| format!("        if n == -{i} {{ say(\"text {i}\") }}\n")).collect();
        format!("object Thing {{\n    n = 0\n    on update {{\n        n += {step}\n{says}    }}\n}}")
    };
    let now = thing(1, "", 1);
    println!("\nTaking compiled code into a world with a lot in it, milliseconds: there, and back");
    for (what, objects, a, b) in [
        ("50,000 objects, other logic", 50_000, now.clone(), thing(1, "", 2)),
        ("50,000 objects, a new field", 50_000, now.clone(), thing(1, one_more, 1)),
        ("50,000 objects, another tuning value", 50_000, now, thing(2, "", 1)),
        ("4,096 lists of a part with 32 fields, 1 in each, a new field", 4096, lists("", 1), lists(one_more, 1)),
        ("the same with 24 in each", 4096, lists("", 24), lists(one_more, 24)),
        ("2,000 texts, other logic", 1, texts(1), texts(2)),
    ] {
        let mut w = world(&a, true, Speed::Edit);
        (0..objects).for_each(|_| assert!(w.spawn("Thing", "t", 0).is_some()));
        let mut times = [vec![], vec![]];
        for i in 0..64 {
            assert!(w.tick(&[]));
            let from = Instant::now();
            w.reload([&b, &a][i % 2]).unwrap_or_else(|e| panic!("line {}: {}", e.line, e.message));
            // the first time, it has to be compiled
            if i >= 2 {
                times[i % 2].push(from.elapsed().as_nanos() as f64 / 1e6)
            }
        }
        let [there, back] = times.map(|mut all| {
            all.sort_by(f64::total_cmp);
            all[all.len() / 2]
        });
        println!("  {what}: {there:.3}, {back:.3}")
    }
}

pub fn everything(invite: Invite) {
    println!(
        "{} with -O2, {} processors",
        toolchain::compiler().unwrap(),
        std::thread::available_parallelism().unwrap()
    );
    opening();
    sparks(10_000, 100, invite);
    sparks(100_000, 20, invite);
    guards(1_000, 300, invite);
    guards(10_000, 60, invite);
    players(1_000, 300, invite);
    crowd(20, 3_000);
    crowd(100, 300);
    crowd(1_000, 20);
    whole_game();
    edits();
}
