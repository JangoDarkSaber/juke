//! What the compiler says to a C compiler, and what has to be true for that: that everybody of a kind can have a turn at once
//! (compiler/shortcuts.md), and that something stays where it is in memory for as long as a loop runs (compiler/facts.md).
//! With `Speed::Check`, such turns go from the last object to the first, so whoever is wrong about them ends up elsewhere.
#[path = "model/mod.rs"]
#[allow(dead_code)]
mod model;
use InTurn::*;
use juke::ir::{Facts, Program, St, Stmt};
use juke::shortcuts::{self, InTurn};
use juke::toolchain::{Folder, Library, compile, compile_and_ask, is_gcc};
use juke::{Options, Speed, Value, World, check::check, facts};
use model::pair::Pair;
use model::{Cell, Model};
use std::ffi::c_void;

fn program(src: &str) -> Program {
    check(src).unwrap_or_else(|e| {
        let line = src.lines().nth(e.at.line as usize - 1).unwrap_or_default();
        panic!("line {}: {}\n{line}", e.at.line, e.message)
    })
}
const FIELD: &str = "part Life { hp = 3
    function hurt() { hp -= 1 }
}
object Wolf {
    n = 0
    awake = true
    at: Place
    way: Direction
    prey: Sheep?
    life: Life
    rested: Countdown
    since: Stopwatch
    xs: list of number
    on update {
        CODE
    }
    function grow() { xs.add(1) }
    function breed() { make Sheep }
    function howl() { let all = 0\nfor each i in 1 to 3 { all += i }\nreturn all }
    task sleep() { for each i in 1 to 3 { wait 1s } }
}
object Sheep { wool = 1
    function split() { make Sheep(wool: wool / 2) }
}
";
fn field(code: &str) -> Program {
    program(&FIELD.replace("CODE", code))
}

/// Which updates everybody has at once, and why the others go one after the other.
#[test]
fn who_has_a_turn_at_once() {
    for (code, want) in [
        // working out values, choosing between them, and keeping them
        ("n += 1", Ok(())),
        ("at += way * 2m/s * dt", Ok(())),
        ("if n > 3 { n = 0 } else { if awake { n += 2 } }\nawake = not awake", Ok(())),
        ("let far = at.length()\nif far > 3m { at = vec(0m, 0m, 0m)\nway = -way }", Ok(())),
        ("n = max(n, life.hp) / 2", Ok(())),
        ("if rested.finished() { life.hp = 3 }", Ok(())),
        ("prey = none", Ok(())),
        // somebody else, or something that shows in which order things happen
        ("if prey { n = prey.wool }", Err(Others)),
        ("if prey { prey.wool = n }", Err(Others)),
        ("n = all(Sheep).count", Err(Others)),
        ("say(\"a\")", Err(Others)),
        ("destroy self", Err(Others)),
        ("make Sheep", Err(Others)),
        ("xs.add(1)", Err(Others)),
        ("if xs.has(1) { n = 1 }", Err(Others)),
        ("start sleep()", Err(Others)),
        // loops can run too long
        ("for each i in 1 to 3 { n += i }", Err(CanFail)),
        ("while n < 3 { n += 1 }", Err(CanFail)),
        ("n = howl()", Err(CanFail)),
        // these could, but nobody has written it down
        ("life.hurt()", Err(DoesMore)),
        ("rested.start(1s)", Err(DoesMore)),
        ("if n > 3 { life.hurt() } else { n += 1 }", Err(DoesMore)),
        ("if n > 3 { n = 0 } else { life.hurt() }", Err(DoesMore)),
    ] {
        let mut p = field(code);
        let updates = shortcuts::updates(&p);
        assert_eq!((updates.len(), &*updates[0].function, updates[0].line), (1, "Wolf.update", 14), "{code}");
        assert_eq!(updates[0].at_once, want, "{code}");
        // nobody goes by it before the shortcuts are taken, and it does not make another program of it
        let id = p.id();
        assert!(p.at_once.is_empty() && !juke::c::write(&p, "").contains("V_MANY_AT_ONCE"), "{code}");
        shortcuts::take(&mut p, 32);
        assert_eq!((p.at_once.len(), p.id()), (want.is_ok() as usize, id), "{code}");
        assert_eq!(juke::c::write(&p, "").contains("V_MANY_AT_ONCE"), want.is_ok(), "{code}");
        // if nothing is known about any function, everything could have to do with others
        let mut p = field(code);
        facts::forget(&mut p);
        assert_eq!(shortcuts::updates(&p)[0].at_once, Err(Others), "{code}")
    }
}

/// Everybody at once, one after the other, from the last one to the first, and in the model: the same after every tick.
#[test]
fn they_go_the_same_way() {
    let src = "object Spark {
    at: Place
    speed: Velocity
    heat = 1
    lit = true
    falls = false
    worst = 0
    on update {
        speed.y -= 9.8m/s / 1s * dt
        at += speed * dt
        if at.y < 0m { at.y = -at.y\nspeed.y = -speed.y * 0.5 }
        heat = max(heat - dt / 1s, 0)
        if heat > 0.5 { lit = true } else { if lit and at.y > 1m { heat += 1\nlit = false } }
        falls = speed.y < -9m/s or at.y > 1m and (at.x / at.y > 0.5 or not lit)
        worst = max(worst, speed.length() / 1m * 1s)
    }
}
object Leaf {
    n = 0
    way: Direction
    on update { let old = n\nn = way.x * 3 + old / 2\nway = vec(way.z, old, n).normalized() }
}";
    let make = |speed, shortcuts| {
        let how = Options { speed, shortcuts, ..Default::default() };
        World::new(src, how).unwrap_or_else(|e| panic!("line {}: {}", e.line, e.message))
    };
    let ways = [(Speed::Play, false), (Speed::Edit, true), (Speed::Edit, false), (Speed::Check, true)];
    let mut worlds = ways.map(|(speed, shortcuts)| make(speed, shortcuts));
    let mut p = program(src);
    shortcuts::take(&mut p, 32);
    assert_eq!(p.at_once.len(), 2);
    let mut g = Pair { model: Model::new(p, 60), world: make(Speed::Play, true) };
    let mut n = 7u32;
    let mut some = || {
        n = n.wrapping_mul(1_103_515_245).wrapping_add(12345);
        (n >> 16) as f32 / 8192.0 - 4.0
    };
    let odd = [0.0, -0.0, f32::NAN, f32::INFINITY, 1e-42, 3e38];
    for t in 0..150 {
        if t % 2 == 0 {
            let (kind, fields) =
                if t % 4 == 0 { ("Spark", ["at.x", "at.y", "speed.y"]) } else { ("Leaf", ["n", "way.x", "way.z"]) };
            let id = g.model.spawn(kind, "S");
            let link = g.world.spawn(kind, "S", 0).unwrap();
            let links = worlds.each_mut().map(|w| w.spawn(kind, "S", 0).unwrap());
            for field in fields {
                let v = if t % 18 == 0 { odd[t / 18 % odd.len()] } else { some() };
                let c = g.model.column(g.model.kind(kind), field);
                g.model.obj_mut(id).cells[c] = Cell::Num(v);
                assert!(g.world.set(link, field, Value::Num(v)));
                worlds.iter_mut().zip(links).for_each(|(w, l)| assert!(w.set(l, field, Value::Num(v))))
            }
        }
        g.model.tick();
        assert!(g.world.tick(&[]) && worlds.iter_mut().all(|w| w.tick(&[])));
        g.compare().unwrap_or_else(|e| panic!("tick {t}, the model: {e}"));
        let want = g.world.hash();
        for (w, how) in worlds.iter().zip(ways) {
            assert_eq!(w.hash(), want, "tick {t}, {how:?}")
        }
    }
}

/// Whether the C compiler does as it is told, whichever one it is: each of these loops has to become one that does several
/// objects with one instruction. Both compilers say so if they are asked. One word less in what they are told, and nobody
/// would notice, because everything stays right and only takes longer.
#[test]
fn several_at_once() {
    let loops = |p: &Program| -> usize {
        let folder = Folder::new().unwrap();
        let ask = if is_gcc() { "-fopt-info-vec-optimized" } else { "-Rpass=loop-vectorize" };
        let (_, said) = compile_and_ask(&folder.0, "game", &juke::c::write(p, "game.jk"), Speed::Play, &[ask]).unwrap();
        said.lines().filter(|l| l.contains("loop vectorized using") || l.contains("remark: vectorized loop")).count()
    };
    let everywhere = [
        "n += 1",
        "at += way * 2m/s * dt\nif at.y < 0m { at.y = -at.y\nway.y = -way.y }",
        "n = max(n - dt / 1s, 0)\nif n == 0 { awake = false }",
        "n = min(n, life.hp) + 1",
        "if awake and life.hp > 0 { life.hp = min(life.hp + dt / 1s, 3) }",
        "if n > 3 { n = 0 } else { if awake or n < 1 { n += 2 } }\nawake = not awake",
        "awake = way.x == way.y or not awake",
        "if rested.finished() { n += 1\nawake = true }",
        "awake = not since.within(n * 1s)",
        "n += 1\nif n > 5 { prey = none }",
    ];
    // clang passes these over, at least on some systems
    let with_gcc = [
        "way = way.normalized()",
        "if way.is_zero() { if way.is_zero() { awake = not awake } else { n += 1 } }",
        "at += way.normalized() * dt * 1m/s\nawake = way.length() < 1",
    ];
    for code in everywhere.iter().chain(with_gcc.iter().filter(|_| is_gcc())) {
        let mut p = field(code);
        shortcuts::take(&mut p, 32);
        assert!(p.at_once.len() == 1 && loops(&p) > 0, "{code}")
    }
    // the questions that many are asked. Clang and GCC know them as functions of their own
    for ask in [
        "(w.at - at).length() < 2m",
        "w.awake",
        "w.awake and (w.at - at).length() < 2m",
        "max(w.n, -w.n) < 3",
        "w.n > n and not w.awake",
    ] {
        let mut p = field(&format!("for each w in all(Wolf) {{ if {ask} {{ n += 1\nsay(\"a\") }} }}"));
        assert!(matches!(shortcuts::take(&mut p, 32)[0].at_once, Ok(_)), "{ask}");
        assert!(p.at_once.is_empty() && loops(&p) > 0, "{ask}. Before GCC 11, that is to be expected")
    }
}

/// The functions in at_once.c.
struct Even {
    without_jumps: extern "C" fn(i32) -> i64,
    in_vain: extern "C" fn() -> i64,
    forget_notes: extern "C" fn(),
    notes: extern "C" fn() -> i32,
    // they are in there, so it goes last
    _library: Library,
    _folder: Folder,
}
fn even(speed: Speed) -> Even {
    let folder = Folder::new().unwrap();
    let library = Library::open(&compile(&folder.0, "even", include_str!("at_once.c"), speed).unwrap()).unwrap();
    // SAFETY: the types are those in at_once.c.
    unsafe {
        Even {
            without_jumps: std::mem::transmute::<*mut c_void, extern "C" fn(i32) -> i64>(library.find("without_jumps")),
            in_vain: std::mem::transmute::<*mut c_void, extern "C" fn() -> i64>(library.find("in_vain")),
            forget_notes: std::mem::transmute::<*mut c_void, extern "C" fn()>(library.find("forget_notes")),
            notes: std::mem::transmute::<*mut c_void, extern "C" fn() -> i32>(library.find("notes")),
            _library: library,
            _folder: folder,
        }
    }
}
/// What the runtime works out without jumps is what it works out with them, whatever goes in. The processor takes a note if
/// something is not a number, is divided by 0 or gets too large, and it does not find more of that either.
#[test]
fn without_jumps_the_same_comes_out() {
    for speed in [Speed::Play, Speed::Edit] {
        let even = even(speed);
        assert_eq!((even.without_jumps)(200), 0, "{speed:?}");
        // clang does not promise that, not even for the usual code
        assert!(!is_gcc() || (even.in_vain)() == 0, "{speed:?}")
    }
}
/// A host can have itself stopped by such a note, so whoever does more than a game asks for must not cause one. GCC does so
/// for whole groups. They are played against a single object that is the same as each of them, and is done exactly as it is
/// written, because GCC may leave out a note when it makes something faster.
#[test]
fn nothing_is_noted_in_vain() {
    if !is_gcc() {
        return;
    }
    let even = even(Speed::Play);
    let _keep = keep_runtimes();
    // the notes for one of them, and for 48
    let play = |src: &str, kind: &str, ticks: &mut dyn FnMut() -> Vec<(&'static str, f32)>| -> Vec<(i32, i32)> {
        let mut worlds = [(1, Speed::Edit), (48, Speed::Play)].map(|(n, speed)| {
            let mut w = World::new(src, Options { speed, ..Default::default() })
                .unwrap_or_else(|e| panic!("line {}: {}\n{src}", e.line, e.message));
            let all: Vec<_> = (0..n).map(|_| w.spawn(kind, "a", 0).unwrap()).collect();
            (w, all)
        });
        (0..8)
            .map(|_| {
                let fields = ticks();
                let [one, many] = worlds.each_mut().map(|(w, all)| {
                    for a in all {
                        fields.iter().for_each(|(f, v)| assert!(w.set(*a, f, Value::Num(*v)), "{f}"))
                    }
                    (even.forget_notes)();
                    assert!(w.tick(&[]));
                    (even.notes)()
                });
                (one, many)
            })
            .collect()
    };
    // nothing is wrong with any of these, however they are done
    let (nan, max) = (f32::NAN, f32::MAX);
    for (code, fields) in [
        ("way = way.normalized()", vec![("way.x", 0.0), ("way.y", 0.0), ("way.z", -0.0)]),
        ("way = way.normalized()", vec![("way.x", max), ("way.y", max), ("way.z", max)]),
        ("way = way.normalized()", vec![("way.x", nan), ("way.y", 1.0), ("way.z", 0.0)]),
        ("n = min(n, 3) + max(n, 4)", vec![("n", nan)]),
        ("awake = since.within(n * 1s)", vec![("n", nan)]),
        ("awake = life.hp > 0 and n / life.hp < 0.3", vec![("n", 0.0), ("life.hp", 0.0)]),
        ("awake = life.hp > 0 and n / life.hp < 0.3", vec![("n", 5.0), ("life.hp", 0.0)]),
        ("awake = life.hp == 0 or n / life.hp < 0.3", vec![("n", 5.0), ("life.hp", 0.0)]),
        ("awake = life.hp > 0 and n < 3", vec![("n", nan), ("life.hp", 0.0)]),
        ("awake = life.hp > 0 and n * n + 1 < n - 3", vec![("n", max), ("life.hp", 0.0)]),
        ("awake = life.hp > 0 and (way / life.hp).length() < 1", vec![("way.x", max), ("life.hp", 0.0)]),
        ("awake = life.hp > 0 and lerp(n, 1, 1 / life.hp) < 1", vec![("n", max), ("life.hp", 0.0)]),
        ("awake = life.hp > 0 and (n > 9 or 1 / (n - n) > 3)", vec![("n", 2.0), ("life.hp", 0.0)]),
        (
            "awake = life.hp > 0 and (n + 300000000000000000000000000000000000000) * 10 < 1",
            vec![("n", 1.0), ("life.hp", 0.0)],
        ),
        ("awake = (life.hp == 0 or 1 / life.hp > 9) and (n == 0 or 1 / n > 3)", vec![("n", 0.0), ("life.hp", 0.0)]),
        (
            "awake = life.hp > 0 and n < 300000000000000000000000000000000000000 * 10",
            vec![("n", 1.0), ("life.hp", 0.0)],
        ),
    ] {
        let src = FIELD.replace("CODE", code);
        let notes = play(&src, "Wolf", &mut || fields.clone());
        assert_eq!(notes, [(0, 0); 8], "{code}, {fields:?}")
    }
    // and for random ones, a group has no other notes than a single one
    let (from, games) = (setting("FROM", 0), setting("GAMES", 24) / 2);
    let mut some = 0;
    for seed in from..from + games {
        let mut r = Rng((seed + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let src = random_game(&mut r);
        let notes = play(&src, "A", &mut || {
            ["a", "b", "c", "way.x", "way.y", "way.z", "life.hp"].map(|f| (f, some_number(&mut r))).to_vec()
        });
        some += notes.iter().filter(|n| n.0 != 0).count();
        assert!(notes.iter().all(|(one, many)| many & !one == 0), "game {seed}: {notes:?}\n{src}")
    }
    assert!(some > 0)
}

struct Rng(u64);
impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % n
    }
    fn one_in(&mut self, n: usize) -> bool {
        self.below(n) == 0
    }
    fn pick(&mut self, all: &[&str]) -> String {
        all[self.below(all.len())].to_string()
    }
}
fn number(r: &mut Rng, deep: usize) -> String {
    if deep == 0 || r.one_in(4) {
        return r.pick(&[
            "a",
            "b",
            "c",
            "life.hp",
            "way.x",
            "way.y",
            "old",
            "a",
            "0",
            "1",
            "0.5",
            "-2",
            "(dt / 1s)",
            "limit",
        ]);
    }
    let (x, y) = (number(r, deep - 1), number(r, deep - 1));
    match r.below(9) {
        0 | 1 => format!("({x} + {y})"),
        2 => format!("({x} - {y})"),
        3 => format!("({x} * {y})"),
        4 => format!("({x} / {y})"),
        5 => format!("min({x}, {y})"),
        6 => format!("max({x}, {y})"),
        7 => format!("lerp({x}, {y}, {})", number(r, deep - 1)),
        _ => format!("{}.length()", way(r, deep - 1)),
    }
}
fn way(r: &mut Rng, deep: usize) -> String {
    if deep == 0 || r.one_in(4) {
        return "way".into();
    }
    match r.below(5) {
        0 => format!("vec({}, {}, {})", number(r, deep - 1), number(r, deep - 1), number(r, deep - 1)),
        1 => format!("({} + {})", way(r, deep - 1), way(r, deep - 1)),
        2 => format!("({} * {})", way(r, deep - 1), number(r, deep - 1)),
        3 => format!("lerp({}, {}, {})", way(r, deep - 1), way(r, deep - 1), number(r, deep - 1)),
        _ => format!("{}.normalized()", way(r, deep - 1)),
    }
}
fn yes_or_no(r: &mut Rng, deep: usize) -> String {
    if deep == 0 || r.one_in(4) {
        return r.pick(&["on", "off", "life.sick", "rest.finished()", "since.within(0.07s)", "since.within(b * 0.1s)"]);
    }
    match r.below(6) {
        0 => format!("({} and {})", yes_or_no(r, deep - 1), yes_or_no(r, deep - 1)),
        1 => format!("({} or {})", yes_or_no(r, deep - 1), yes_or_no(r, deep - 1)),
        2 => format!("(not {})", yes_or_no(r, deep - 1)),
        _ => format!("({} {} {})", number(r, 1), r.pick(&["<", "<=", ">", ">=", "==", "!="]), number(r, 1)),
    }
}
/// Everything that can be in an update that everybody has at once.
fn update(r: &mut Rng, deep: usize) -> String {
    let mut out = String::new();
    for _ in 0..1 + r.below(4) {
        out += &match r.below(if deep == 0 { 7 } else { 10 }) {
            0..3 => format!("{} = {}", r.pick(&["a", "b", "c", "life.hp", "old"]), number(r, 2)),
            3 => format!("way = {}", way(r, 2)),
            4 | 5 => format!("{} = {}", r.pick(&["on", "off", "life.sick"]), yes_or_no(r, 2)),
            6 => r.pick(&["one = two", "two = none", "way.y += a", "one = one"]),
            _ if r.one_in(2) => format!("if {} {{\n{}}}", yes_or_no(r, 2), update(r, deep - 1)),
            _ => format!("if {} {{\n{}}} else {{\n{}}}", yes_or_no(r, 2), update(r, deep - 1), update(r, deep - 1)),
        };
        out.push('\n')
    }
    out
}
const ODD: [f32; 8] = [0.0, -0.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1e-42, -3e38, 1e30];
fn some_number(r: &mut Rng) -> f32 {
    if r.one_in(5) { ODD[r.below(ODD.len())] } else { r.below(4000) as f32 / 500.0 - 4.0 }
}
fn random_game(r: &mut Rng) -> String {
    format!(
        "part Life {{ hp = 3\nsick = false }}
object Boss {{
made = 0
on update {{
made += 1\nif made < 6 {{ make A(a: made) }}
for each x in all(A) {{ if x.a > 1 and x.rest.finished() {{ x.rest.start(0.05s) }}\nif x.b > 2 {{ x.since.restart() }} }}
}}
}}
object A {{
tuning {{ limit = 1.5 }}
a = 1\nb = 2\nc = 0.5\non = true\noff = false
way: Direction\nrest: Countdown\nsince: Stopwatch\nlife: Life\none: A?\ntwo: A?
on update {{\nlet old = a\n{}}}
}}",
        update(r, 3)
    )
}
/// A number that whoever starts the tests can set, such as how many random games there are.
fn setting(name: &str, usual: u64) -> u64 {
    std::env::var(name).ok().and_then(|n| n.parse().ok()).unwrap_or(usual)
}
/// The compiled runtime stays for as long as there is a world, so with these it is only compiled once.
fn keep_runtimes() -> [World; 3] {
    [Speed::Play, Speed::Edit, Speed::Check].map(|speed| {
        let how = Options { speed, ..Default::default() };
        World::new("object Nobody { n = 0 }", how).unwrap_or_else(|e| panic!("{}", e.message))
    })
}
/// Random updates that everybody has at once, for few objects and for many. However they are done, everything is the same
/// after every tick, bit for bit. Whoever has been made in the same tick is there already, but has no turn yet.
#[test]
fn random_updates() {
    let (from, games) = (setting("FROM", 0), setting("GAMES", 24));
    let _keep = keep_runtimes();
    for seed in from..from + games {
        let mut r = Rng((seed + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let src = random_game(&mut r);
        let mut p = program(&src);
        shortcuts::take(&mut p, 32);
        assert_eq!(p.at_once.len(), 1, "game {seed}\n{src}");
        let make = |speed, shortcuts| {
            let how = Options { speed, shortcuts, ..Default::default() };
            World::new(&src, how).unwrap_or_else(|e| panic!("game {seed}, line {}: {}\n{src}", e.line, e.message))
        };
        let mut g = Pair { model: Model::new(p, 60), world: make(Speed::Play, true) };
        let mut others = [make(Speed::Play, false), make(Speed::Edit, true), make(Speed::Check, true)];
        g.model.spawn("Boss", "boss");
        g.world.spawn("Boss", "boss", 0).unwrap();
        others.iter_mut().for_each(|w| _ = w.spawn("Boss", "boss", 0).unwrap());
        // whoever is left over after 4, 8 or 16 at a time has a turn as well
        let n = [1, 2, 3, 4, 5, 7, 8, 9, 13, 16, 17, 23, 31, 33, 50][seed as usize % 15];
        let all: Vec<_> = (0..n)
            .map(|_| {
                let id = g.model.spawn("A", "a");
                (id, g.world.spawn("A", "a", 0).unwrap(), others.each_mut().map(|w| w.spawn("A", "a", 0).unwrap()))
            })
            .collect();
        let kind = g.model.kind("A");
        for t in 0..12 {
            for (id, link, links) in &all {
                let friend = &all[r.below(n)];
                let c = g.model.column(kind, "two");
                g.model.obj_mut(*id).cells[c] = Cell::Link(friend.0);
                assert!(g.world.set(*link, "two", Value::Link(friend.1)));
                for (i, w) in others.iter_mut().enumerate() {
                    assert!(w.set(links[i], "two", Value::Link(friend.2[i])))
                }
                for field in ["a", "b", "c", "way.x", "way.y", "way.z", "life.hp"] {
                    if t > 0 && !r.one_in(4) {
                        continue;
                    }
                    let v = some_number(&mut r);
                    let c = g.model.column(kind, field);
                    g.model.obj_mut(*id).cells[c] = Cell::Num(v);
                    assert!(g.world.set(*link, field, Value::Num(v)));
                    others.iter_mut().zip(links).for_each(|(w, l)| assert!(w.set(*l, field, Value::Num(v))))
                }
            }
            g.model.tick();
            assert!(g.world.tick(&[]) && others.iter_mut().all(|w| w.tick(&[])));
            g.compare().unwrap_or_else(|e| panic!("game {seed}, {n} objects, tick {t}: {e}\n{src}"));
            let same = others.iter().map(|w| w.hash() == g.world.hash()).collect::<Vec<_>>();
            assert_eq!(same, [true; 3], "game {seed}, {n} objects, tick {t}\n{src}")
        }
    }
}

/// Somebody says about an update that everybody can have it at once, and it is not so. The model notices.
#[test]
fn a_wrong_word_about_everybody_is_noticed() {
    let play = |code: &str| -> Result<(), String> {
        let mut p = field(code);
        p.at_once.extend(p.kinds.iter().filter_map(|k| k.update));
        let quiet = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut m = Model::new(p, 60);
            let (wolf, sheep) = (m.spawn("Wolf", "w"), m.spawn("Sheep", "s"));
            let c = m.column(m.kind("Wolf"), "prey");
            m.obj_mut(wolf).cells[c] = Cell::Link(sheep);
            (0..3).for_each(|_| m.tick())
        }));
        std::panic::set_hook(quiet);
        done.map_err(|e| {
            e.downcast_ref::<String>().cloned().unwrap_or_else(|| e.downcast_ref::<&str>().unwrap().to_string())
        })
    };
    play("n += 1\nif n > 2 { awake = false }").unwrap();
    for (code, want) in [
        ("if prey { n = prey.wool }", "it can have to do with others"),
        ("if prey { prey.wool = n }", "it can have to do with others"),
        ("n = all(Sheep).count", "it can have to do with others"),
        ("make Sheep", "it can have to do with others"),
        ("xs.add(1)", "it can make Wolf.xs longer or shorter"),
        ("for each i in 1 to 3 { n += i }", "it can go on for longer than allowed"),
        ("life.hurt()", "it can call Wolf.life.hurt"),
    ] {
        let why = play(code).unwrap_err();
        assert!(why.contains("wrong shortcut: everybody has the turn of Wolf.update at once"), "{code}: {why}");
        assert!(why.ends_with(want), "{code}: {why}")
    }
}

/// The first loop in here.
fn a_loop(b: &[Stmt]) -> Option<&Stmt> {
    b.iter().find_map(|s| match &s.kind {
        St::While(..) | St::Count { .. } | St::Each { .. } | St::All { .. } | St::Items { .. } => Some(s),
        s => s.inner().into_iter().find_map(a_loop),
    })
}
/// What stays where it is in memory while a loop runs: the fields of a kind, and a list.
#[test]
fn what_stays_where_it_is() {
    let said = |p: &Program, function: &str| -> String {
        let f = p.funs.iter().position(|f| f.name == function).unwrap();
        let Some(does) = facts::during(p, f, a_loop(&p.funs[f].body).expect("a loop")) else { return "nothing".into() };
        let kind = |name: &str| p.kinds.iter().position(|k| &*k.name == name).unwrap();
        let xs = (kind("Wolf"), p.kinds[kind("Wolf")].columns.iter().position(|c| c.name == "xs").unwrap());
        let all = [
            (does.fields_stay(kind("Wolf")), "Wolf"),
            (does.fields_stay(kind("Sheep")), "Sheep"),
            (does.list_stays(&xs), "xs"),
        ];
        all.iter().filter(|a| a.0).map(|a| a.1).collect::<Vec<_>>().join(" ")
    };
    for (code, want) in [
        ("for each i in 1 to 3 { n += i }", "Wolf Sheep xs"),
        ("for each x in xs { n += x }", "Wolf Sheep xs"),
        ("for each i in 0 to xs.count - 1 { xs[i] = i }", "Wolf Sheep xs"),
        ("while n > 0 { n -= 1\nif prey { destroy prey } }", "Wolf Sheep xs"),
        ("for each i in 1 to 3 { make Sheep }", "Wolf xs"),
        ("for each i in 1 to 3 { if n > 7 { make Wolf } }", "Sheep xs"),
        ("for each i in 1 to 3 { xs.add(i) }", "Wolf Sheep"),
        ("for each i in 1 to 3 { xs.clear() }", "Wolf Sheep"),
        // whoever is called, and whoever has the list
        ("for each i in 1 to 3 { grow() }", "Wolf Sheep"),
        ("for each w in all(Wolf) { w.grow() }", "Wolf Sheep"),
        ("for each s in all(Sheep) { s.split() }", "Wolf xs"),
        ("for each i in 1 to 3 { breed()\ngrow() }", "Wolf"),
        // what comes before and after the loop does not count
        ("make Sheep\nxs.add(1)\nfor each i in 1 to 3 { n += i }\nmake Wolf", "Wolf Sheep xs"),
    ] {
        assert_eq!(said(&field(code), "Wolf.update"), want, "{code}")
    }
    // this one goes on in a later step
    assert_eq!(said(&field("n = 1"), "Wolf.sleep"), "nothing");
    let mut p = field("for each i in 1 to 3 { n += i }");
    facts::forget(&mut p);
    assert_eq!(said(&p, "Wolf.update"), "Wolf Sheep xs", "arithmetic is arithmetic");
    let mut p = field("for each i in 1 to 3 { n += howl() }");
    facts::forget(&mut p);
    assert_eq!(said(&p, "Wolf.update"), "", "whoever is called could do anything")
}

/// Somebody says about a loop that nothing moves in it, and it is not so.
#[test]
fn a_wrong_word_about_a_loop_is_noticed() {
    let play = |code: &str, says: &dyn Fn(&mut Facts)| -> Result<(), String> {
        let mut m = Model::new(field(code), 60);
        m.believe(says);
        m.spawn("Wolf", "w");
        m.spawn("Sheep", "s");
        let quiet = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| (0..2).for_each(|_| m.tick())));
        std::panic::set_hook(quiet);
        done.map_err(|e| e.downcast_ref::<String>().cloned().unwrap_or_default())
    };
    let nothing = |_: &mut Facts| {};
    let makes_nobody = |f: &mut Facts| f.makes.clear();
    let lists_stay = |f: &mut Facts| f.reshapes.clear();
    // in the loop itself, in a function that it calls, and in one that belongs to somebody else
    for code in [
        "for each i in 1 to 2 { make Sheep }",
        "for each i in 1 to 2 { breed() }",
        "for each s in all(Sheep) { s.split() }",
    ] {
        play(code, &nothing).unwrap();
        play(code, &lists_stay).unwrap();
        let why = play(code, &makes_nobody).unwrap_err();
        assert_eq!(why, "wrong facts: the loop in line 15 can make a new Sheep, and they do not say so", "{code}")
    }
    for code in ["for each i in 1 to 2 { xs.add(1) }", "while xs.count < 3 { grow() }"] {
        play(code, &nothing).unwrap();
        play(code, &makes_nobody).unwrap();
        let why = play(code, &lists_stay).unwrap_err();
        assert_eq!(
            why, "wrong facts: the loop in line 15 can make Wolf.xs longer or shorter, and they do not say so",
            "{code}"
        )
    }
    // it is over by then, however that came about
    for code in [
        "for each i in 1 to 2 { n += i }\nmake Sheep\nxs.add(1)",
        "for each i in 1 to 9 { if i > 1 { break } }\nmake Sheep\nxs.add(1)",
        "while n < 3 { n += 1\ncontinue }\nmake Sheep",
        "n = howl()\nmake Sheep\nxs.add(1)",
    ] {
        play(code, &|f| {
            f.makes.clear();
            f.reshapes.clear()
        })
        .unwrap()
    }
}
