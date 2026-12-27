//! Distances without the root (compiler/shortcuts.md): a loop that asks many at once who is near first leaves out whoever is
//! too far away for certain. The answer itself stays what it was, to the last bit. So most of what is asked in here is right
//! next to the limit, where rounding decides.
#[path = "model/mod.rs"]
#[allow(dead_code)]
mod model;
use juke::ir::{Expr, Program, Quick, St, Stmt};
use juke::toolchain::{Folder, Library, compile};
use juke::{Input, Options, Speed, World, shortcuts};
use model::ways::{Game, program};
use model::{Cell, Model};
use std::ffi::c_void;

/// As in near.c.
#[repr(C)]
#[derive(Default, Debug, PartialEq)]
struct Count {
    all: i64,
    passes: i64,
    left_out: i64,
    in_vain: i64,
    fooled: i64,
    fooled_too: i64,
    cases: u64,
}
macro_rules! c_fn {
    ($lib:expr, $name:expr, $t:ty) => {
        // SAFETY: the types are those in near.c.
        unsafe { std::mem::transmute::<*mut c_void, $t>($lib.find($name)) }
    };
}
/// The runtime's quick question against the real one, in millions of cases. They are the same ones with every C compiler, and
/// the first number for that comes from the independent experiment itself.
#[test]
fn nobody_who_passes_is_left_out() {
    for speed in [Speed::Play, Speed::Edit] {
        let folder = Folder::new().unwrap();
        let library = Library::open(&compile(&folder.0, "near", include_str!("near.c"), speed).unwrap()).unwrap();
        let mut c = Count::default();
        c_fn!(library, "of_the_experiment", extern "C" fn(&mut Count))(&mut c);
        assert_eq!((c.all, c.cases), (1_028_562, 0x861f_5d5c_321c_1757), "{speed:?}, other cases: {c:?}");
        assert_eq!((c.fooled, c.left_out), (122_048, 0), "{speed:?}: {c:?}");

        let mut c = Count::default();
        c_fn!(library, "the_hardest", extern "C" fn(&mut Count))(&mut c);
        assert_eq!((c.all, c.passes, c.left_out), (35, 14, 0), "{speed:?}: {c:?}");

        let around = c_fn!(library, "around_the_limit", extern "C" fn(&mut Count, i32, i32, i32));
        // everyday distances, squares that are nearly too large, and squares that are too small to be exact, or 0
        for (low, high, cases) in [
            (-20, 20, 0xb840_d58e_5eeb_6e02),
            (55, 64, 0x0a95_d352_c4eb_6e02),
            (-65, -58, 0x5014_520b_24eb_6e02),
            (-76, -62, 0x10de_0ddf_8aeb_6e02),
            (-149, -74, 0xe4fe_cce4_3d34_b109),
        ] {
            let mut c = Count::default();
            around(&mut c, low, high, 400_000);
            assert_eq!(c.cases, cases, "{speed:?}, 2^{low} to 2^{high}, other cases: {c:?}");
            assert_eq!(c.left_out, 0, "{speed:?}, 2^{low} to 2^{high}: {c:?}");
            let at_the_limit = c.passes > 100_000 && c.fooled > 10_000 && c.fooled_too > 10_000;
            assert!(at_the_limit || low < -140, "{c:?}")
        }
        let mut c = Count::default();
        c_fn!(library, "anywhere", extern "C" fn(&mut Count, i32))(&mut c, 1_000_000);
        assert!(c.passes > 50_000 && c.left_out == 0 && c.in_vain < 10, "{speed:?}: {c:?}");
        for name in ["of_all_limits", "too_little_room"] {
            assert_eq!(c_fn!(library, name, extern "C" fn(i32) -> i64)(1021), 0, "{speed:?}, {name}")
        }
    }
}
/// The same for every limit that there is, and there are 2,139,095,040 of them. shortcuts.md says why that is a proof.
#[test]
#[ignore = "takes half a minute"]
fn every_single_limit_has_room_enough() {
    let folder = Folder::new().unwrap();
    let library = Library::open(&compile(&folder.0, "near", include_str!("near.c"), Speed::Play).unwrap()).unwrap();
    assert_eq!(c_fn!(library, "too_little_room", extern "C" fn(i32) -> i64)(1), 0)
}

/// Everybody who is near gets a turn, and which one that is shows in the numbers.
const FIELD: &str = "object Foe { place: Place\nturns = 0 }
object Eye {
    place: Place
    reach = 0.8
    seen = 0
    order = 0
    or_same = 0
    on update {
        seen = 0
        for each foe in all(Foe) {
            if (foe.place - place).length() < reach * 1m {
                seen += 1
                foe.turns += 1
                order = (order + seen * foe.turns) / 3
            }
        }
        or_same = 0
        for each foe in all(Foe) { if reach * 1m >= (foe.place - place).length() { or_same += 1 } }
    }
}";
const AXES: [&str; 3] = ["place.x", "place.y", "place.z"];
/// So many foes around one eye.
struct Field {
    game: Game,
    at: Vec<[f32; 3]>,
}
impl Field {
    fn new(n: usize) -> Field {
        let mut game = Game::new(FIELD);
        game.spawn("Eye");
        (0..n).for_each(|_| game.spawn("Foe"));
        Field { game, at: vec![[0.0; 3]; n] }
    }
    fn put(&mut self, i: usize, at: [f32; 3]) {
        for (a, axis) in AXES.iter().enumerate() {
            if at[a].to_bits() != self.at[i][a].to_bits() {
                self.game.set("Foe", i, axis, at[a])
            }
        }
        self.at[i] = at
    }
    /// One tick. Gives back how many had a turn, and that has to be as many as are near.
    fn look(&mut self, reach: f32) -> usize {
        self.game.set("Eye", 0, "reach", reach);
        assert!(self.game.tick().is_empty());
        let far = |v: &[f32; 3]| v.iter().map(|v| *v as f64 * *v as f64).sum::<f64>().sqrt() as f32;
        let near = |is: fn(f32, f32) -> bool| self.at.iter().filter(|v| is(far(v), reach)).count() as f32;
        let got = ["seen", "or_same"].map(|c| self.game.all("Eye", c)[0]);
        assert_eq!(got, [near(|far, reach| far < reach), near(|far, reach| far <= reach)], "a reach of {reach}");
        got[0] as usize
    }
}
/// The square of this one is less than the one of 0.8, and it is 0.8 long all the same.
const ROUNDED_UP: [f32; 3] = [0.79999995, 0.00025, 0.0];
/// Few who may be near, and many, and in each picture one of them who is not, at every kind of place among those who are
/// asked together. This is the second half of the independent experiment, in real games.
#[test]
fn sparse_and_dense() {
    let square = |v: [f32; 3]| v.iter().map(|v| *v as f64 * *v as f64).sum::<f64>();
    assert!(square(ROUNDED_UP) < 0.8f32 as f64 * 0.8f32 as f64 && square(ROUNDED_UP).sqrt() as f32 == 0.8);
    for n in [8, 16, 31, 32, 64, 70] {
        let mut f = Field::new(n);
        let mut some = vec![0, 1, 2, n / 8, n / 8 + 1, n / 4, n / 2, n * 2 / 3, n * 2 / 3 + 1, n - 1, n];
        some.sort();
        some.dedup();
        for near in some {
            for first in [0, 1, n / 2, n - 1] {
                for k in 0..n {
                    let at = match k {
                        _ if k >= near => [1.0, 0.0, 0.0],
                        0 => ROUNDED_UP,
                        _ => [0.0; 3],
                    };
                    f.put((k + first) % n, at)
                }
                assert_eq!(f.look(0.8), near.saturating_sub(1), "{near} of {n}, from {first} on")
            }
        }
    }
}
/// Everybody is next to the limit, as near as rounding can be, for limits of every size.
#[test]
fn right_at_the_limit() {
    let mut f = Field::new(64);
    let mut seed = 1234567u32;
    let mut unit = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        (seed >> 8) as f32 / 16777216.0
    };
    let (mut near, mut all) = (0, 0);
    for t in 0..150 {
        let power = [0, 3, -8, 20, -30, 63, -64, -70, -74, 40][t % 10];
        let reach = (0.5 + unit() / 2.0) * 2f32.powi(power);
        for i in 0..64 {
            let at = if i % 2 == 0 {
                let x = reach.next_down();
                let rest = (reach as f64 * reach as f64 - x as f64 * x as f64).sqrt() * 1.2;
                [x, (rest * unit() as f64) as f32, 0.0]
            } else {
                let v = [unit(), unit(), unit()].map(|v| v as f64 * 2.0 - 1.0);
                let long = v.iter().map(|v| v * v).sum::<f64>().sqrt();
                v.map(|v| (v * reach as f64 / long * (1.0 + (unit() as f64 - 0.5) * 2f64.powi(-22))) as f32)
            };
            f.put(i, at)
        }
        (near, all) = (near + f.look(reach), all + 64)
    }
    assert!(near * 5 > all && near * 5 < all * 4, "{near} of {all} pass, so this is not at the limit")
}
/// Limits and places that are none, or as large and as small as they can be.
#[test]
fn numbers_at_the_end() {
    let odd = [
        0.0,
        -0.0,
        0.8,
        -0.8,
        1.0,
        100_000.0,
        f32::from_bits(1),
        f32::MIN_POSITIVE,
        1e-23,
        1e19,
        f32::MAX,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NAN,
    ];
    let n = odd.len();
    let mut f = Field::new(n * n);
    for (t, reach) in odd.into_iter().enumerate() {
        for i in 0..n * n {
            f.put(i, [odd[i % n], odd[i / n], odd[(i / n + i + t) % n]])
        }
        f.look(reach);
    }
}

const YARD: &str = "part Spot { x = 0m\ny = 0m\non = true }
object Mouse { n = 0\nat: Place\non = false }
object Cat { n = 1\nlimit = 2\nat: Place\ngoal: Place\non = true\nspots: list of Spot
    COUNTS
    on update {
        CODE
    }
}
";
/// What is asked before the question itself: everything, but without the roots, and in how many places. Or the first half,
/// or nothing.
#[derive(PartialEq, Debug)]
enum Before {
    WithoutRoots(usize),
    FirstHalf,
    Nothing,
}
use Before::*;
/// What a loop asks for, by the question that it begins with. Everybody who passes counts one up, in `cN`.
const QUESTIONS: [(&str, Before); 32] = [
    ("(m.at - at).length() < 1m", WithoutRoots(1)),
    ("1m > (m.at - at).length()", WithoutRoots(1)),
    ("(m.at - at).length() <= 1m", WithoutRoots(1)),
    ("m.on and 1m >= (m.at - at).length()", WithoutRoots(1)),
    // whatever the limit is
    ("(m.at - at).length() < limit * 1m / 2", WithoutRoots(1)),
    ("(m.at - at).length() < m.n * 1m", WithoutRoots(1)),
    ("(m.at - at).length() < (m.at - goal).length()", WithoutRoots(1)),
    ("((m.at - at) / 2).length() < 1m", WithoutRoots(1)),
    // together with others, wherever it stands
    ("m.on and (m.at - at).length() < 1m", WithoutRoots(1)),
    ("(m.at - at).length() < 1m and m.on", WithoutRoots(1)),
    ("m.on and (m.at - at).length() < 2m and m.n > 2", WithoutRoots(1)),
    ("(m.at - at).length() < 2m and (m.at - goal).length() < 2m", WithoutRoots(2)),
    ("(m.on or m.n > 2) and 2m > (m.at - at).length()", WithoutRoots(1)),
    // it got a name before
    ("let gap = m.at - at | gap.length() < 1m", WithoutRoots(1)),
    ("let far = (m.at - at).length() | far < 1m", WithoutRoots(1)),
    ("let gap = m.at - at\nlet far = gap.length() | m.on and far < 2m", WithoutRoots(1)),
    ("let gap = m.at - at\nif m.on { gap = m.at - goal } | gap.length() < 1m", WithoutRoots(1)),
    // what it was worked out from, or the length itself, is another one by then
    ("let gap = m.at - at\nlet far = gap.length()\ngap = m.at - goal | far < gap.x + 1m", Nothing),
    ("let far = (m.at - at).length()\nfar += 0.5m | far < 1m", Nothing),
    ("let far = (m.at - at).length()\nif m.on { far = 0m } | far < 1m", Nothing),
    ("let gap = m.at - at\nlet far = gap.length()\nif m.on { gap = m.at } | far < gap.x + 1m", Nothing),
    // the root is needed all the same
    ("let far = (m.at - at).length() | far < 2m and far > 1m", Nothing),
    // it is about those who are far away, or whoever does not pass this can pass all the same
    ("(m.at - at).length() > 1m", Nothing),
    ("1m <= (m.at - at).length()", Nothing),
    ("not ((m.at - at).length() < 1m)", Nothing),
    ("(m.at - at).length() < 1m or m.on", Nothing),
    ("(m.at - at).length() == 1m", Nothing),
    // other work is in it, so it is asked as before
    ("(m.at - at).length() < 2m and m.n / limit > 1", Nothing),
    ("m.on and (m.at - at).length() < 2m and m.n / limit > 1", FirstHalf),
    ("m.on and m.n / limit > 1", FirstHalf),
    ("m.n > 2", Nothing),
    ("m.on and (m.at - at).length() > 1m", FirstHalf),
];
fn everything() -> String {
    let (mut counts, mut code) = (String::new(), String::new());
    for (i, (question, _)) in QUESTIONS.iter().enumerate() {
        let (before, question) = question.split_once(" | ").unwrap_or(("", question));
        counts += &format!("c{i} = 0\n");
        code += &format!("for each m in all(Mouse) {{ {before}\nif {question} {{ c{i} += 1 }} }}\n")
    }
    counts += "in_list = 0";
    code += "for each s in spots { if vec(s.x, s.y, 0m).length() < 1m { in_list += 1 } }";
    YARD.replace("COUNTS", &counts).replace("CODE", &code)
}
/// The quick questions of a program, in the order of its loops.
fn quick_ones(p: &Program) -> Vec<&Option<Quick>> {
    fn go<'a>(b: &'a [Stmt], out: &mut Vec<&'a Option<Quick>>) {
        for s in b {
            if let St::Sift { quick, .. } = &s.kind {
                out.push(quick)
            }
            s.kind.inner().into_iter().for_each(|b| go(b, out))
        }
    }
    let mut out = vec![];
    p.funs.iter().for_each(|f| go(&f.body, &mut out));
    out
}
fn count(x: &Expr) -> usize {
    match x {
        Expr::And(x, y) => count(x) + count(y),
        Expr::Near(..) => 1,
        _ => 0,
    }
}
#[test]
fn which_questions_need_no_root() {
    let mut p = program(&everything());
    let loops = shortcuts::take(&mut p, 4);
    let quick = quick_ones(&p);
    assert_eq!(quick.len(), QUESTIONS.len() + 1, "each of them asks many at once");
    for (((question, want), quick), l) in QUESTIONS.iter().zip(&quick).zip(&loops) {
        let got = match quick {
            None => Nothing,
            Some(q) if q.nearly => WithoutRoots(count(&q.question)),
            Some(_) => FirstHalf,
        };
        assert_eq!(got, *want, "{question}");
        assert_eq!(l.without_root, matches!(want, WithoutRoots(_)), "{question}");
        // the length itself is not worked out any more, and what it is the length of still is
        if let Some(q) = quick.as_ref().filter(|q| q.nearly) {
            let steps = question.split_once(" | ").map_or(0, |(b, _)| b.matches("let gap").count());
            assert_eq!(q.before.iter().filter(|s| matches!(s.kind, St::Let(..))).count(), steps, "{question}")
        }
    }
    assert!(quick.last().unwrap().as_ref().is_some_and(|q| q.nearly), "in a list as well");
    // each of them is asked in one function in C, instead of the question itself, and that one has no root
    let c = juke::c::write(&p, "");
    let asks: Vec<&str> = c.split("V_APART ").skip(1).map(|f| f.split("return in_;").next().unwrap()).collect();
    let near = asks.iter().filter(|f| f.contains("v_near(")).count();
    assert_eq!(near, loops.iter().filter(|l| l.without_root).count());
    assert_eq!(
        asks.iter().filter(|f| f.contains("v_near(") && f.contains("v_length(")).count(),
        1,
        "a limit with a root"
    );

    // whatever is recorded or saved goes by this number, and it stays the same
    assert_eq!(p.id(), program(&everything()).id());
    // without guards, all of them are as they were
    let mut p = program(&everything());
    assert!(shortcuts::take_some(&mut p, 4, false).iter().all(|l| !l.without_root));
    assert!(!juke::c::write(&p, "").contains("v_near("))
}
/// All of these questions in one game, in every way. Many of the distances are exactly as long as the limit.
#[test]
fn all_of_them_go_the_same_way() {
    // a list that grows, with spots that are further away one by one
    let grow = "if spots.count < 90 { spots.add(Spot(x: spots.count * 0.025m, y: 0.5m)) }";
    let mut g = Game::new(&everything().replace("for each s in spots", &format!("{grow}\nfor each s in spots")));
    g.spawn("Cat");
    let mut n = 7u32;
    let mut some = |all: u32| {
        n = n.wrapping_mul(1_103_515_245).wrapping_add(12345);
        (n >> 16) % all
    };
    for i in 0..75 {
        g.spawn("Mouse");
        g.set("Mouse", i, "on", (i % 3 != 0) as u8 as f32);
        g.set("Mouse", i, "n", some(6) as f32)
    }
    for t in 0..40 {
        for i in 0..75 {
            if t == 0 || some(4) == 0 {
                g.set("Mouse", i, "at.x", some(9) as f32 * 0.5 - 2.0);
                g.set("Mouse", i, "at.z", some(7) as f32 * 0.5 - 1.0)
            }
        }
        g.set("Cat", 0, "goal.x", some(5) as f32 * 0.5);
        g.set("Cat", 0, "limit", some(5) as f32 * 0.5);
        assert!(g.tick().is_empty())
    }
    // everybody has counted something, and nobody has counted all
    for (i, (question, _)) in QUESTIONS.iter().enumerate() {
        let got = g.all("Cat", &format!("c{i}"))[0];
        assert!((1.0..75.0 * 40.0).contains(&got), "{question}: {got}")
    }
}

/// If the turns run out on the way, the step stops at the same one, whoever is left out. And an error puts everything back.
#[test]
fn turns_and_errors_stay_where_they_were() {
    let src = "object Foe { place: Place\nturns = 0\nn = 0 }
object Eye {
    place: Place
    spend = 0
    seen = 0
    xs: list of number
    on update {
        if xs.count == 0 { xs.add(3) }
        for each i in 1 to spend { }
        for each foe in all(Foe) {
            if (foe.place - place).length() < 0.8m {
                foe.turns += 1
                seen += xs[foe.n]
            }
        }
    }
}";
    let mut g = Game::new(src);
    g.spawn("Eye");
    for i in 0..70 {
        g.spawn("Foe");
        // near for certain, only in the rounding, and far away
        let at = [[0.1, 0.0, 0.0], ROUNDED_UP, [2.0, 0.0, 0.0]][i * 7 % 3];
        AXES.iter().zip(at).for_each(|(axis, v)| g.set("Foe", i, axis, v))
    }
    assert!(g.tick().is_empty());
    assert_eq!(g.all("Eye", "seen"), [3.0 * 24.0]);
    for left in 0..75 {
        g.set("Eye", 0, "spend", (1_000_000 - left) as f32);
        let before = (g.all("Foe", "turns"), g.all("Eye", "seen"));
        let said = g.tick();
        let after = (g.all("Foe", "turns"), g.all("Eye", "seen"));
        assert_eq!(before == after, left < 70, "{left} turns left: {said:?}")
    }
    g.set("Eye", 0, "spend", 0.0);
    // the second one of these is not reached, and the one before them is put back
    g.set("Foe", 42, "n", 5.0);
    g.set("Foe", 45, "n", 7.0);
    let before = g.all("Foe", "turns");
    let want = "Eye.update stopped at line 15: There is no item 5 in this list. It has 1, and the first one is 0";
    assert_eq!(g.tick(), [want]);
    assert_eq!(g.all("Foe", "turns"), before);
    // whoever is not near may have any number
    g.set("Foe", 42, "place.x", 0.8);
    g.set("Foe", 45, "place.x", 0.9);
    assert!(g.tick().is_empty())
}
/// Live edits that change the limit, or which side it belongs to, in the middle of the game.
#[test]
fn a_live_edit_goes_the_same_way() {
    let versions = ["< reach * 1m", "<= reach * 1m", "< reach * 1m / 2", "> reach * 1m"]
        .map(|how| FIELD.replace("< reach * 1m", how).replace("seen = 0\n        for", "for"));
    let mut g = Game::new(&versions[0]);
    g.spawn("Eye");
    for i in 0..70 {
        g.spawn("Foe");
        let at = [[0.8, 0.0, 0.0], ROUNDED_UP, [0.3, 0.0, 0.2], [0.0, 5.0, 0.0]][i % 4];
        AXES.iter().zip(at).for_each(|(axis, v)| g.set("Foe", i, axis, v))
    }
    let mut seen = 0.0;
    for t in 1..16 {
        let mut all = vec![];
        for (_, w) in &mut g.worlds {
            w.reload(&versions[t % 4]).unwrap();
            assert!(w.tick(&[]));
            all.push((w.hash(), w.numbers("Eye", "seen").unwrap()[0]))
        }
        assert!(all.iter().all(|a| *a == all[0]), "tick {t}: {all:?}");
        // 18 and 18 are right at the limit, 17 are nearer, and 17 are further away
        seen += [17.0, 17.0 + 36.0, 17.0, 17.0][t % 4];
        assert_eq!(all[0].1, seen, "tick {t}")
    }
}
/// The game in examples/gems, with and without guards, and asking one by one. Four of its loops begin with a distance. There
/// are 40 wolves around a hero whom nobody can hurt for long.
#[test]
fn a_whole_game_goes_the_same_way() {
    let ways = [(Speed::Play, 32, true), (Speed::Play, 32, false), (Speed::Play, 0, true), (Speed::Check, 8, true)];
    let changes = [("first_wave = 3 ", "first_wave = 40 "), ("wait 0.4s", "wait 0.02s"), ("lives: 2)", "lives: 900)")];
    let src = changes.iter().fold(include_str!("../examples/gems/gems.jk").to_string(), |s, (from, to)| {
        assert!(s.contains(from), "{from}");
        s.replace(from, to)
    });
    let mut all = ways.map(|(speed, many, guards)| {
        let mut w = World::new(&src, Options { speed, many: Some(many), guards, ..Default::default() }).unwrap();
        let game = w.spawn("Game", "Game", 0).unwrap();
        (w, game)
    });
    let mut most = 0;
    for t in 0..3000 {
        let (y, x) = (t as f32 / 40.0).sin_cos();
        for (w, game) in &mut all {
            assert!(w.tick(&[Input::new(*game, x, y, t % 7 > 0, t % 45 == 0, t % 50 == 0)]))
        }
        let hashes = all.each_ref().map(|(w, _)| w.hash());
        assert_eq!(hashes, [hashes[0]; 4], "tick {t}");
        most = most.max(all[0].0.all("Wolf").len())
    }
    assert!(most >= 40, "{most} wolves")
}

/// Wrong quick questions, written by hand. The model notices each of them.
#[test]
fn a_wrong_quick_question_is_noticed() {
    let play = |code: &str, plant: &dyn Fn(&mut Quick)| -> Result<(), String> {
        let mut p = program(&YARD.replace("COUNTS", "").replace("CODE", code));
        shortcuts::take(&mut p, 4);
        let f = p.funs.iter().position(|f| f.name == "Cat.update").unwrap();
        let St::Sift { quick: Some(quick), .. } = &mut p.funs[f].body[0].kind else { panic!("a quick question") };
        plant(quick);
        let quiet = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut m = Model::new(p, 60);
            m.spawn("Cat", "c");
            for i in 0..20 {
                let id = m.spawn("Mouse", "m");
                for (field, v) in
                    [("at.x", Cell::Num(i as f32 * 0.25)), ("n", Cell::Num(i as f32)), ("on", Cell::Bool(i % 3 == 0))]
                {
                    let c = m.column(m.kind("Mouse"), field);
                    m.obj_mut(id).cells[c] = v
                }
            }
            (0..3).for_each(|_| m.tick())
        }));
        std::panic::set_hook(quiet);
        done.map_err(|e| {
            e.downcast_ref::<String>().cloned().unwrap_or_else(|| e.downcast_ref::<&str>().unwrap().to_string())
        })
    };
    let near = "for each m in all(Mouse) { let gap = m.at - at\nif m.on and gap.length() < 2m { n += 1 } }";
    let half = "for each m in all(Mouse) { if m.on and m.n / 2 < 5 { n += 1 } }";
    let limit = |q: &mut Quick, to: f32| {
        let Expr::And(_, near) = &mut q.question else { unreachable!() };
        let Expr::Near(_, _, than) = &mut **near else { unreachable!() };
        **than = Expr::Num(to)
    };
    play(near, &|_| {}).unwrap();
    play(half, &|_| {}).unwrap();
    for (code, plant, want) in [
        // a smaller limit leaves out somebody, and with a larger one it is another question
        (near, &(|q: &mut Quick| limit(q, 1.0)) as &dyn Fn(&mut Quick), "leaves out somebody who passes"),
        (near, &|q| limit(q, 3.0), "not nearly the same question"),
        // what it asks about has not been worked out
        (near, &|q| q.before.clear(), "not nearly the same question"),
        // it only asks for the first half, or for the opposite
        (half, &|q| q.nearly = true, "not nearly the same question"),
        (half, &|q| q.question = Expr::Not(Box::new(q.question.clone())), "leaves out somebody who passes"),
    ] {
        let why = play(code, plant).unwrap_err();
        assert!(why.contains(want), "{want}: {why}")
    }
}
