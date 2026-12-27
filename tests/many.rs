//! Loops that ask many at once who has a turn, as compiler/shortcuts.md says it. Every game in here goes in every way that
//! there is: one by one and so many at once, compiled for editing, for playing and for checking, and in the simple model.
//! The model asks everybody again when their turn comes, and `Speed::Check` lets nobody be left out who passes.
#[path = "model/mod.rs"]
#[allow(dead_code)]
mod model;
use juke::shortcuts::{self, OneByOne};
use juke::{Options, Speed, Value, World, check::check};
use model::pair::Pair;
use model::{Cell, Model};

fn program(src: &str) -> juke::ir::Program {
    check(src).unwrap_or_else(|e| {
        let line = src.lines().nth(e.at.line as usize - 1).unwrap_or_default();
        panic!("line {}: {}\n{line}", e.at.line, e.message)
    })
}
/// What became of the loops, by line: whether they ask again after every turn, or why they ask one by one.
fn loops(src: &str) -> Vec<(u32, Result<bool, OneByOne>)> {
    shortcuts::take(&mut program(src), 4).into_iter().map(|l| (l.line, l.at_once)).collect()
}
/// One game in many ways. After every tick all of them have to be the same.
struct Game {
    worlds: Vec<(String, World)>,
    /// The model, next to one more world.
    pair: Pair,
}
impl Game {
    fn new(src: &str) -> Game {
        let mut worlds = vec![];
        for speed in [Speed::Play, Speed::Edit, Speed::Check] {
            // two of them are enough for compiling without optimizing
            for many in if speed == Speed::Edit { vec![0, 3] } else { vec![0, 2, 3, 8, 32, 64] } {
                let how = Options { speed, many: Some(many), ..Default::default() };
                let w = World::new(src, how).unwrap_or_else(|e| panic!("line {}: {}", e.line, e.message));
                worlds.push((format!("{speed:?}, {many} at once"), w))
            }
        }
        let mut p = program(src);
        shortcuts::take(&mut p, 5);
        let world = World::new(src, Options { speed: Speed::Check, many: Some(5), ..Default::default() });
        Game {
            worlds,
            pair: Pair { model: Model::new(p, 60), world: world.unwrap_or_else(|e| panic!("{}", e.message)) },
        }
    }
    fn spawn(&mut self, kind: &str) {
        self.pair.model.spawn(kind, "S");
        self.pair.world.spawn(kind, "S", 0).unwrap();
        self.worlds.iter_mut().for_each(|w| _ = w.1.spawn(kind, "S", 0).unwrap())
    }
    fn set(&mut self, kind: &str, n: usize, field: &str, v: f32) {
        let m = &mut self.pair.model;
        let (k, c) = (m.kind(kind), m.column(m.kind(kind), field));
        let id = m.objects().iter().filter(|o| o.kind == k).nth(n).unwrap().id;
        m.obj_mut(id).cells[c] = match m.obj_mut(id).cells[c] {
            Cell::Bool(_) => Cell::Bool(v != 0.0),
            _ => Cell::Num(v),
        };
        let is_bool = matches!(m.obj_mut(id).cells[c], Cell::Bool(_));
        let v = if is_bool { Value::Bool(v != 0.0) } else { Value::Num(v) };
        for w in self.worlds.iter_mut().map(|w| &mut w.1).chain([&mut self.pair.world]) {
            assert!(w.set(w.all(kind)[n], field, v), "{field}")
        }
    }
    fn fill(&mut self, kind: &str, field: &str, all: &[f32]) {
        let m = &mut self.pair.model;
        let (k, c) = (m.kind(kind), m.column(m.kind(kind), field));
        let id = m.objects().iter().find(|o| o.kind == k).unwrap().id;
        m.obj_mut(id).cells[c] = Cell::Nums(all.to_vec());
        for w in self.worlds.iter_mut().map(|w| &mut w.1).chain([&mut self.pair.world]) {
            assert!(w.set_numbers_in(w.all(kind)[0], field, all))
        }
    }
    /// One tick. Gives back what was said.
    fn tick(&mut self) -> Vec<String> {
        self.pair.model.tick();
        assert!(self.pair.world.tick(&[]));
        let mut first = None;
        for (name, w) in &mut self.worlds {
            assert!(w.tick(&[]));
            let all: Vec<_> = std::iter::from_fn(|| w.next_message()).map(|m| m.text).collect();
            let ends: Vec<_> = std::iter::from_fn(|| w.next_ending()).map(|m| m.text).collect();
            let events = format!("{:?}", w.events());
            let now = (w.hash(), all, ends, events);
            let first = first.get_or_insert_with(|| now.clone());
            assert_eq!(now, *first, "{name}")
        }
        let (hash, said, ..) = first.unwrap();
        assert_eq!(self.pair.world.hash(), hash, "compiled for checking, 5 at once");
        self.pair.compare().unwrap_or_else(|e| panic!("the model: {e}"));
        said
    }
    fn all(&self, kind: &str, field: &str) -> Vec<f32> {
        self.pair.world.numbers(kind, field).unwrap().to_vec()
    }
}

/// Every loop in the examples and in what the benchmarks run.
#[test]
fn everyday_loops() {
    use OneByOne::*;
    assert_eq!(loops(include_str!("../benchmarks/gameplay/crowd.jk")), [(13, Ok(false)), (29, Ok(true))]);
    assert_eq!(loops(include_str!("../benchmarks/sprites/painter.jk")), [(75, Ok(false))]);
    let mut gems = loops(include_str!("../examples/gems/gems.jk"));
    gems.sort_by_key(|l| l.0);
    let want = [
        (32, Err(NoQuestion)),
        (65, Err(NoQuestion)),
        // whoever is closest, a blast, a gem that looks for a hero who is playing, and wolves and archers keeping apart
        (167, Ok(true)),
        (178, Ok(false)),
        (267, Err(Hard)),
        (301, Ok(false)),
        (301, Ok(false)),
    ];
    assert_eq!(gems, want);
    assert_eq!(loops(include_str!("../benchmarks/gameplay/guards.jk")), []);
}

const YARD: &str = "part Life { hp = 3
    function hurt() { hp -= 1 }
    function is_weak(than: number) { return hp < than and hp > 0 }
    function tired() { hp -= 1\nreturn hp < 2 }
    function loud() { say(\"a\")\nreturn true }
    function slow() { let all = 0\nfor each i in 1 to hp { all += i }\nreturn all > 2 }
}
part Spot { x = 0m\ny = 0m\non = true\nwho: Cat?
    function far() { return x * x + y * y > 1m * 1m }
}
object Cat { n = 0\nseen = 0\nlimit = 2\nat: Place\non = true\nnext: Cat?\nlife: Life\nrested: Countdown\nxs: list of number\nspots: list of Spot\nmice: list of Mouse
    CODE
}
object Mouse { n = 0\nat: Place\non = false\nlife: Life\nrested: Countdown\nhole: Cat? }
";
fn yard(code: &str) -> String {
    YARD.replace("CODE", &format!("on update {{ {code} }}"))
}
/// What can be asked of many at once, and what cannot, with the reason.
#[test]
fn which_questions_can_be_asked_of_many() {
    use OneByOne::*;
    let loops = |src: &str| -> Vec<_> { loops(src).into_iter().map(|l| l.1).collect() };
    let everyone = |question: &str| yard(&format!("let near = 2\nfor each m in all(Mouse) {{ {question} }}"));
    for (code, want) in [
        // fields, places, numbers, and what can be worked out of them
        ("if m.n > limit { n += 1 }", Ok(false)),
        ("if m.on { n += 1 }", Ok(false)),
        ("if not m.on and (m.n > 1 or m.n < near) { n += 1 }", Ok(false)),
        ("let gap = m.at - at\nif gap.length() < 1m { n += 1 }", Ok(false)),
        ("if (m.at - at).normalized().x > 0.5 or m.at.is_zero() { n += 1 }", Ok(false)),
        ("if max(m.n, min(n, 3)) > lerp(1, 2, 0.5) + dt / 1s { seen += 1 }", Ok(false)),
        ("if m.rested.finished() { n += 1 }", Ok(false)),
        ("if m.at == at { n += 1 }", Ok(false)),
        // a function that only looks at its own object
        ("if m.life.is_weak(limit) { n += 1 }", Ok(false)),
        ("if life.is_weak(m.n) { n += 1 }", Ok(false)),
        ("if m.on and m.life.is_weak(limit) { n += 1 }", Ok(false)),
        ("let far = 0\nif m.on { far = m.n } else { far = -m.n }\nif far > 1 { n += 1 }", Ok(false)),
        ("if m.life.tired() { n += 1 }", Err(Hard)),
        ("if m.life.loud() { n += 1 }", Err(Hard)),
        ("if m.life.slow() { n += 1 }", Err(Hard)),
        ("if m.life.hp > 1 and (next and m.n > next.n) { n += 1 }", Err(Hard)),
        // what can fail, and what the runtime has to be asked for
        ("if m.n > xs[0] { n += 1 }", Err(Hard)),
        ("if m.hole { n += 1 }", Err(Hard)),
        ("if xs.has(m.n) { n += 1 }", Err(Hard)),
        ("if m.n > xs.count { n += 1 }", Err(Hard)),
        ("if m.n > all(Cat).count { n += 1 }", Err(Hard)),
        // a turn that can change what was asked
        ("if m.n > n { n += 1 }", Ok(true)),
        ("if m.n > near { near = m.n }", Ok(true)),
        ("if m.life.hp > 1 { m.life.hurt() }", Ok(true)),
        ("if m.life.hp > 1 { life.hurt() }", Ok(false)),
        ("if m.life.hp > 1 { if next { next.life.hurt() } }", Ok(false)),
        ("if m.at.x > 1m { m.at.y = 0m }", Ok(false)),
        ("if m.at.x > 1m { m.at.x = 0m }", Ok(true)),
        // something for everybody
        ("m.n += 1", Err(NoQuestion)),
        ("n += 1\nif m.n > 1 { n += 1 }", Err(Hard)),
        ("if m.n > 1 { n += 1 } else { n -= 1 }", Err(NoQuestion)),
        ("if m.n > 1 { n += 1 }\nn += 1", Err(NoQuestion)),
        // something that is there for longer than a turn
        ("near = m.n\nif near > 1 { n += 1 }", Ok(false)),
        ("near += m.n\nif near > 1 { n += 1 }", Err(Keeps)),
        ("if m.on { near = m.n }\nif near > 1 { n += 1 }", Err(Keeps)),
    ] {
        assert_eq!(loops(&everyone(code)), [want], "{code}")
    }
    let link = "if next { for each m in all(Mouse) { if m.n > next.n { n += 1 } } }";
    assert_eq!(loops(&yard(link)), [Err(Hard)]);
    let last = "let last = 0\nfor each m in all(Mouse) { last = m.n\nif last > 1 { n += 1 } }\nseen = last";
    assert_eq!(loops(&yard(last)), [Err(Keeps)]);
    let other = "for each m in all(Mouse) { if m.n > 1 { if mice.count > 0 { for each o in mice { m = o } } } }";
    assert_eq!(loops(&yard(other)), [Err(NotByRow)]);
    // other cats, but not this one
    assert_eq!(loops(&yard("for each c in all(Cat) { if c != self and c.n < n { seen += 1 } }")), [Ok(false)]);
    assert_eq!(loops(&yard("for each c in all(Cat) { if c == self { seen += 1 } }")), [Ok(false)]);
    assert_eq!(loops(&yard("for each c in all(Cat) { if c != next { seen += 1 } }")), [Err(Hard)]);
    // several kinds, and a loop in a loop
    assert_eq!(loops(&yard("for each l in all(Life) { if l.hp < 2 { seen += 1 } }")), [Ok(false)]);
    let nested = "for each m in all(Mouse) { if m.on {
for each c in all(Cat) { if c.n < m.n { seen += 1 } } } }";
    assert_eq!(loops(&yard(nested)), [Ok(false), Ok(false)]);
    // lists
    for (code, want) in [
        ("for each s in spots { if s.x > 1m { n += 1 } }", vec![Ok(false)]),
        ("for each s in spots { if s.on and s.x > at.x { s.x = 0m } }", vec![Ok(true)]),
        ("for each s in spots { if s.x > 1m { spots.resize(2) } }", vec![Ok(true)]),
        // the question says nothing about the list, but whoever is behind its new end has no turn any more
        ("for each s in spots { if limit > 1 { spots.resize(2) } }", vec![Ok(true)]),
        ("for each s in spots { if s.far() { n += 1 } }", vec![Err(Hard)]),
        ("for each i in 0 to spots.count - 1 { let s = spots[i]\nif s.x > 1m { seen += i } }", vec![Ok(false)]),
        ("for each i in 1 to xs.count - 1 { if xs[i] > 1 { seen += i } }", vec![Ok(false)]),
        ("for each i in 0 to xs.count - 1 { if xs[i] > 1 { xs[i] = 0 } }", vec![Ok(true)]),
        ("for each i in 0 to xs.count - 1 { if xs[i] > 1 { xs.add(2) } }", vec![Err(List)]),
        ("for each i in 0 to xs.count - 1 { if xs[i + 1] > 1 { seen += i } }", vec![Err(Hard)]),
        ("for each i in 0 to xs.count - 1 { i = 0\nif xs[i] > 1 { seen += i } }", vec![Err(List)]),
        ("for each i in 0 to xs.count - 1 { if spots[i].on { seen += i } }", vec![Err(Hard)]),
        // a list of somebody else is not held, so it is looked up in every turn
        ("if next { for each s in next.spots { if s.x > 1m { n += 1 } } }", vec![Err(Hard)]),
        ("if next { for each s in next.spots { if limit > 1 { n += 1 } } }", vec![Err(Hard)]),
        // another item than the one that the loop is at may not be there
        ("let j = 3\nfor each i in 0 to spots.count - 1 { let s = spots[j]\nif s.x > 1m { n += 1 } }", vec![Err(Hard)]),
        // these say nothing about how long the list is
        ("for each i in 0.5 to xs.count - 1 { if xs[i] > 1 { seen += i } }", vec![]),
        ("for each i in -1 to xs.count - 1 { if xs[i] > 1 { seen += i } }", vec![]),
        ("for each i in 0 to 3 { if xs[i] > 1 { seen += i } }", vec![]),
        ("for each i in 0 to xs.count { if xs[i] > 1 { seen += i } }", vec![]),
    ] {
        assert_eq!(loops(&yard(code)), want, "{code}")
    }
    // what a task remembers is a part of the state, and a loop that waits is none of these
    let task = YARD
        .replace("CODE", "task look() { wait 1s\nfor each m in all(Mouse) { let far = m.n\nif far > 1 { n += 1 } } }");
    assert_eq!(loops(&task), [Err(InTask)]);
}

/// Whoever is there comes to the same as with every other way, with more and fewer than are asked at once.
#[test]
fn everybody_who_passes_has_a_turn_and_nobody_else() {
    let src = yard(
        "seen = 0
        for each m in all(Mouse) { if m.n > limit { seen = seen * 3 + m.n } }
        for each m in all(Mouse) { let gap = m.at - at\nif gap.length() < 3m { n += gap.x / 1m } }
        for each c in all(Cat) { if c != self and c.n < n { seen += 0.25 } }
        for each l in all(Life) { if l.is_weak(3) { seen += l.hp } }",
    );
    let mut g = Game::new(&src);
    g.spawn("Cat");
    for i in 0..70 {
        g.spawn("Mouse");
        g.set("Mouse", i, "n", (i * 7 % 5) as f32);
        g.set("Mouse", i, "at.x", (i * 13 % 11) as f32 * 0.5);
        g.set("Mouse", i, "life.hp", (i % 4) as f32);
        if i % 9 == 0 || i > 60 {
            g.tick();
        }
        if i == 20 {
            g.spawn("Cat");
            g.set("Cat", 1, "at.x", 4.0);
            g.set("Cat", 1, "life.hp", 2.0)
        }
    }
    assert!(g.pair.model.sifted.get() > 1000)
}
/// Every number of rows up to 140, so also fewer than are asked at once, and those where the runtime needs more memory. The
/// first ones all pass and the others do not, and the other way round, with the edge at another place in every tick.
#[test]
fn every_number_of_rows() {
    let src = yard(
        "limit += 17\nif limit > 150 { limit -= 150 }\nseen = 0\nn = 0\nlet odd = 0
        for each m in all(Mouse) { if m.n < limit { seen += 1 } }
        for each m in all(Mouse) { if not (m.n < limit) and (m.at - at).length() < 1000m { seen += 1000 } }
        for each m in all(Mouse) { if m.on and (m.at - at).length() < limit * 1m { odd += 1 } }
        for each m in all(Mouse) { if m.n + 1 >= all_mice { n += 1 } }
        n = n * 1000 + odd",
    );
    let src = src.replace("limit = 2", "limit = 2\nall_mice = 0");
    let mut g = Game::new(&src);
    g.spawn("Cat");
    let mut limit = 2;
    for i in 0..140 {
        g.spawn("Mouse");
        g.set("Mouse", i, "n", i as f32);
        g.set("Mouse", i, "at.z", i as f32);
        g.set("Mouse", i, "on", (i % 2) as f32);
        g.set("Cat", 0, "all_mice", (i + 1) as f32);
        assert!(g.tick().is_empty());
        limit += 17;
        limit -= if limit > 150 { 150 } else { 0 };
        let all = i + 1;
        let below = all.min(limit);
        // the odd ones among them, and exactly one is the last
        assert_eq!(g.all("Cat", "seen"), [(below + (all - below) * 1000) as f32], "{all} rows, limit {limit}");
        assert_eq!(g.all("Cat", "n"), [(1000 + below / 2) as f32], "{all} rows, limit {limit}");
    }
}

/// The edge of a question, and numbers that are none. Nobody may be asked differently than in their turn.
#[test]
fn numbers_that_are_hard_to_compare() {
    let src = yard(
        "seen = 0
        for each m in all(Mouse) { if m.at.length() < 1m { seen += 1 } }
        for each m in all(Mouse) { if m.at.length() <= 1m { seen += 100 } }
        for each m in all(Mouse) { if not (m.n >= 0) { seen += 10000 } }
        for each m in all(Mouse) { if max(m.n, 1) == m.n or -m.n > 1 { seen += 0.01 } }
        for each m in all(Mouse) { if m.n / m.at.x * 1m > 0 { n += 1 } }",
    );
    let mut g = Game::new(&src);
    g.spawn("Cat");
    let odd =
        [0.0, -0.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1e-42, 1.0, 3e38, 0.6, 0.8, 0.99999994, 1.0000001];
    for i in 0..odd.len() * odd.len() {
        g.spawn("Mouse");
        g.set("Mouse", i, "n", odd[i % odd.len()]);
        g.set("Mouse", i, "at.x", odd[i / odd.len()]);
        g.set("Mouse", i, "at.z", odd[(i + 3) % odd.len()])
    }
    g.tick();
    assert!(g.all("Cat", "seen")[0] > 10000.0)
}

/// A turn changes what the next ones are asked: only whoever is closer than all before, or only until somebody was found.
#[test]
fn a_turn_can_change_the_question() {
    let src = yard(
        "seen = 0\nn = 1000\nlet turns = 0
        for each m in all(Mouse) { if m.n < n { n = m.n\nseen += 1 } }
        for each m in all(Mouse) { if turns < 3 and m.n > 2 { turns += 1\nm.life.hp += 1 } }
        for each m in all(Mouse) { if m.on { m.on = false\nif next { next.life.hp += 1 } } }
        for each l in all(Life) { if l.hp > 3 { l.hurt()\nlife.hurt() } }",
    );
    for order in 0..3 {
        let mut g = Game::new(&src);
        g.spawn("Cat");
        for i in 0..80usize {
            g.spawn("Mouse");
            // closer and closer, which asks again every single time, further and further, and all mixed up
            let n = [500 - i, i, i * 37 % 80][order];
            g.set("Mouse", i, "n", n as f32);
            g.set("Mouse", i, "on", (i % 6 == 0) as u32 as f32)
        }
        for _ in 0..4 {
            g.tick();
        }
        assert_eq!(g.all("Cat", "n")[0], [421.0, 0.0, 0.0][order]);
        assert_eq!(g.all("Cat", "seen")[0], [80.0, 1.0, 1.0][order])
    }
}

/// Turns that leave the loop, go on with the next one, give something back, make, destroy, start, and loop again.
#[test]
fn turns_can_do_anything() {
    let src = "part Life { hp = 3
    function hurt() { hp -= 1\nif hp < 0 { destroy self } }
}
object Cat { n = 0\nseen = 0\nlimit = 2\nlife: Life\nbody: Body
    on update {
        for each m in all(Mouse) { if m.n > limit { seen += 1\nif seen > 40 { break }\nif m.n == 4 { continue }\nseen += 1 } }
        n = first(1)
        for each m in all(Mouse) { if m.n == 1 and all(Mouse).count < 60 { let o = make Mouse(n: 2) } }
        for each m in all(Mouse) { if m.n == 3 { m.life.hurt() } }
        for each m in all(Mouse) { if m.n == 2 { start m.run() } }
        for each m in all(Mouse) { if m.n > 3 { for each o in all(Mouse) { if o.n < 1 { seen += 0.5 } } } }
        for each l in all(Life) { if l.hp > 2 { if l.hp > 3 { break }\nl.hurt()\ncontinue } }
    }
    function first(from: number) {
        for each m in all(Mouse) { if m.n > from { return m.n } }
        return -1
    }
}
object Mouse { n = 0\nlife: Life\nbody: Body
    task run() { wait 0.03s\nn += 1\nif n > 5 { n = 0 } }
}";
    let mut g = Game::new(src);
    g.spawn("Cat");
    for i in 0..45 {
        g.spawn("Mouse");
        g.set("Mouse", i, "n", (i * 11 % 6) as f32)
    }
    for _ in 0..25 {
        g.tick();
    }
    assert!(g.pair.model.sifted.get() > 1000)
}

/// Everybody who is left out has been a turn. So the turns run out at the same one, wherever that is, and everything that
/// the step has done is put back.
#[test]
fn the_turns_run_out_at_the_same_one() {
    let src = yard(
        "for each i in 1 to limit { }
        seen += 1
        for each m in all(Mouse) { if m.n > 3 { seen += 1\nfor each i in 1 to 3 { n += 1 } } }
        for each s in spots { if s.x > 1m { n += 1 } }
        for each m in all(Mouse) { if m.n > n { n = m.n } }",
    );
    let mut g = Game::new(&src);
    g.spawn("Cat");
    for i in 0..40 {
        g.spawn("Mouse");
        g.set("Mouse", i, "n", (i % 9) as f32)
    }
    // 40 turns for the first loop and three more for each of the 20 who pass, and 40 for the last one
    let mut stopped = 0;
    for left in [0, 1, 5, 11, 39, 40, 47, 51, 60, 84, 99, 100, 101, 120, 139, 140, 141, 200] {
        g.set("Cat", 0, "limit", (1_000_000 - left) as f32);
        for _ in 0..2 {
            let before = g.all("Cat", "seen");
            g.tick();
            stopped += (before == g.all("Cat", "seen")) as u32
        }
    }
    assert_eq!(stopped, 2 * 15)
}

/// An error in the middle of a loop: whoever had a turn before it is put back, and nobody after it has had one.
#[test]
fn an_error_in_a_turn() {
    let src = yard("for each m in all(Mouse) { if m.n > 3 { m.life.hp += 1\nseen += xs[m.n] } }");
    let mut g = Game::new(&src);
    g.spawn("Cat");
    g.fill("Cat", "xs", &[1.0; 6]);
    for i in 0..40 {
        g.spawn("Mouse");
        g.set("Mouse", i, "n", (i % 6) as f32)
    }
    assert_eq!(g.tick(), [""; 0]);
    assert_eq!(g.all("Cat", "seen"), [12.0]);
    let before = g.all("Mouse", "life.hp");
    g.set("Mouse", 25, "n", 6.0);
    g.set("Mouse", 31, "n", 9.0);
    // the first of the two, and not the second
    assert_eq!(
        g.tick(),
        ["Cat.update stopped at line 30: There is no item 6 in this list. It has 6, and the first one is 0"]
    );
    assert_eq!(g.all("Mouse", "life.hp"), before)
}

/// Those who have left in this tick are still in their rows, and those who come are behind everybody.
#[test]
fn some_leave_and_some_come() {
    let src = "object Cat { n = 0\nseen = 0
    on update { for each m in all(Mouse) { if m.n > 2 { seen += m.n } } }
}
object Dog { n = 0
    on update {
        for each m in all(Mouse) { if m.n > 3 { destroy m } }
        for each m in all(Mouse) { if m.n < 1 and all(Mouse).count < 90 { make Mouse(n: 5)\nmake Mouse(n: 1) } }
    }
}
object Mouse { n = 0\nage = 0
    on update { age += 1\nif age > 2 { n = age * 7 - n\nwhile n > 6 { n -= 7 } } }
}
object Fox { seen = 0
    on update { for each m in all(Mouse) { if m.n > 2 { seen += m.n } } }
}";
    let mut g = Game::new(src);
    for kind in ["Cat", "Dog", "Fox"] {
        g.spawn(kind)
    }
    for i in 0..50 {
        g.spawn("Mouse");
        g.set("Mouse", i, "n", (i % 7) as f32)
    }
    let mut most = 0;
    for _ in 0..30 {
        g.tick();
        most = most.max(g.pair.model.objects().len())
    }
    assert!(most > 60, "{most}");
    assert_ne!(g.all("Cat", "seen"), g.all("Fox", "seen"))
}

/// Whoever has left stays in memory for a while, behind the last row, and others get their places. Nobody may take them for
/// somebody who is there, also if they are asked together with the last ones.
#[test]
fn rows_behind_the_last_one() {
    let src = "object Cat { t = 0\nseen = 0\nsum = 0
    on update {
        t += 1
        if t == 2 { for each i in 1 to 10 { make Dog(n: 1000) } }
        seen = 0
        for each m in all(Mouse) { if m.on { seen += 1\nsum += m.n } }
    }
}
object Dog { n = 0 }
object Mouse { n = 0\non = false\nold = false
    on update { if old { destroy self } }
}";
    for stay in [25, 30, 33, 60, 63] {
        let mut g = Game::new(src);
        g.spawn("Cat");
        for i in 0..stay + 10 {
            g.spawn("Mouse");
            g.set("Mouse", i, "n", 1.0);
            // the first one behind the others would not pass, and the rest of them would
            g.set("Mouse", i, "on", (i % 5 == 1 || i > stay) as u8 as f32);
            g.set("Mouse", i, "old", (i >= stay) as u8 as f32)
        }
        let on = (0..stay).filter(|i| i % 5 == 1).count() as f32;
        assert!(g.tick().is_empty());
        assert_eq!(g.all("Mouse", "n").len(), stay);
        for _ in 0..3 {
            assert!(g.tick().is_empty());
            assert_eq!(g.all("Cat", "seen"), [on], "{stay} stay")
        }
        assert_eq!(g.all("Cat", "sum"), [on * 4.0 + 9.0])
    }
}

/// A turn makes others of the same kind, so there has to be more memory, and all their fields move while the loop goes on.
#[test]
fn the_fields_move_on_the_way() {
    let src = "object Cat { sum = 0
    on update { sum = 0\nfor each m in all(Mouse) { if m.on {
        make Mouse(n: 100)\nm.n += 1\nmake Mouse(n: 100)\nm.n += 1\nsum += m.n
    } } }
}
object Mouse { n = 0\non = false }";
    let mut g = Game::new(src);
    g.spawn("Cat");
    for i in 0..35 {
        g.spawn("Mouse");
        g.set("Mouse", i, "on", 1.0)
    }
    // there is room for 64, 128, 256
    for t in 1..5 {
        assert!(g.tick().is_empty());
        let n = g.all("Mouse", "n");
        assert_eq!(n.len(), 35 + t * 70);
        assert!(n[..35].iter().all(|n| *n == 2.0 * t as f32) && n[35..].iter().all(|n| *n == 100.0), "{n:?}");
        assert_eq!(g.all("Cat", "sum"), [35.0 * 2.0 * t as f32])
    }
}

/// Lists: by item, by number, from the second one on, and with everything that can become of them.
#[test]
fn the_parts_in_a_list() {
    let src = yard(
        "seen = 0
        for each s in spots { if s.x > 1m and s.on { seen += s.x / 1m } }
        for each i in 0 to spots.count - 1 { let s = spots[i]\nif s.x + s.y < 1m { seen += i } }
        for each i in 2 to xs.count - 1 { if xs[i] > limit { seen += i * 100 } }
        for each i in 0 to xs.count - 1 { if xs[i] > 5 { xs[i] -= 5 } }
        for each s in spots { if s.x > 4m { s.x -= 3m\nif s.x > 3m { spots.resize(spots.count - 1) } } }
        for each s in spots { if s.x > 100m { spots.clear() } }
        for each i in 0 to spots.count - 1 { if spots[i].x > 2m { if i > 20 { break }\nspots[i] = Spot(x: 1.5m, on: false) } }
        if spots.count < 40 { spots.add(Spot(x: xs.count * 0.3m, y: n * 0.1m, on: n > 2))\nxs.add(n) }
        n += 1\nif n > 9 { n = 0 }",
    );
    let mut g = Game::new(&src);
    g.spawn("Cat");
    for t in 0..75 {
        if t == 50 {
            g.fill("Cat", "xs", &(0..70).map(|i| (i * 17 % 13) as f32).collect::<Vec<_>>())
        }
        g.tick();
    }
    assert!(g.pair.model.sifted.get() > 1000);
    // the list gets shorter with every turn, so half of them have none. The question knows nothing about that
    let src = yard(
        "seen = 0\nfor each i in 1 to 40 { spots.add(Spot(x: i * 1m)) }
        for each s in spots { if limit > 1 { spots.resize(spots.count - 1)\nseen += s.x / 1m } }
        spots.clear()",
    );
    let mut g = Game::new(&src);
    g.spawn("Cat");
    assert!(g.tick().is_empty());
    assert_eq!(g.all("Cat", "seen"), [(1..=20).sum::<i32>() as f32]);
    // the third one makes it much shorter. The next one who would pass is behind the new end
    let src = yard(
        "seen = 0\nspots.clear()\nfor each i in 1 to 90 { spots.add(Spot(x: i * 1m)) }
        for each s in spots { if s.x == 3m or s.x == 12m { spots.resize(10)\nseen += s.x / 1m } }",
    );
    let mut g = Game::new(&src);
    g.spawn("Cat");
    assert!(g.tick().is_empty());
    assert_eq!(g.all("Cat", "seen"), [3.0])
}

/// Code of a part in a list is told where in the list it is, also when it goes over everyone, and asks and calls the parts
/// that they have.
#[test]
fn a_part_in_a_list_goes_over_everyone() {
    let src = "part Life {
    hp = 9
    function hurt(by: number) { hp -= by }
    function left(of: number) { return of * hp }
}
part Bite {
    deep = 1
    bitten = 0
    function all_around(most: number) {
        let mine = deep
        for each m in all(Mouse) {
            if m.life.left(2) > most and m.n != mine { m.life.hurt(deep)
                bitten += 1 }
        }
    }
}
object Mouse { n = 0
    life: Life }
object Cat { bites: list of Bite
    on update {
        if bites.count < 3 { bites.add(Bite(deep: bites.count + 1)) }
        for each b in bites { b.all_around(4) }
    }
}";
    assert_eq!(loops(src), [(11, Ok(true)), (22, Err(OneByOne::NoQuestion))]);
    let mut g = Game::new(src);
    (0..2).for_each(|_| g.spawn("Cat"));
    for i in 0..70 {
        g.spawn("Mouse");
        g.set("Mouse", i, "n", (i % 5) as f32)
    }
    for _ in 0..6 {
        assert!(g.tick().is_empty())
    }
    let left = g.all("Mouse", "life.hp");
    assert!(left.iter().all(|hp| *hp <= 2.0) && left.iter().any(|hp| *hp < 2.0), "{left:?}");
    assert!(g.pair.model.sifted.get() > 1000)
}

/// A live edit while such loops run, from one by one to many at once and back. Nobody can tell the difference afterwards.
#[test]
fn an_edit_in_between() {
    let one =
        yard("for each m in all(Mouse) { m.n += 1 }\nfor each m in all(Mouse) { if m.n > 5 { m.n = 0\nseen += 1 } }");
    let two = one.replace("m.n > 5", "m.n > 7").replace("seen += 1", "seen += 2");
    let mut g = Game::new(&one);
    g.spawn("Cat");
    for i in 0..33 {
        g.spawn("Mouse");
        g.set("Mouse", i, "n", (i % 4) as f32)
    }
    let mut hashes = vec![];
    for t in 0..12 {
        for (_, w) in &mut g.worlds {
            if t % 4 == 3 {
                w.reload(if t % 8 == 3 { &two } else { &one }).unwrap()
            }
            assert!(w.tick(&[]));
        }
        hashes = g.worlds.iter().map(|w| w.1.hash()).collect();
        assert!(hashes.iter().all(|h| *h == hashes[0]), "tick {t}")
    }
    assert!(hashes.len() > 10)
}

/// If only the second half of a question is much work, the first half is asked before. And a turn is there twice, so that
/// ends somewhere: with very long turns, and with loops that are deep inside of others.
#[test]
fn halves_and_long_turns() {
    use juke::ir::{St, Stmt};
    fn half_of(p: &juke::ir::Program, b: &[Stmt]) -> Option<bool> {
        b.iter().find_map(|s| match &s.kind {
            St::Sift { each, .. } => {
                let (before, question, _) = each.kind.question().unwrap();
                Some(shortcuts::first_half(p, before, question).is_some())
            }
            s => s.inner().into_iter().find_map(|b| half_of(p, b)),
        })
    }
    for (question, has_half) in [
        ("(m.on and (m.at - at).length() < 1m) or m.n > 2", false),
        ("(m.on or m.n > 2) and (m.at - at).length() < 1m", true),
        ("m.on and (m.at - at).length() < 1m", true),
        ("m.on and m.n > 2 and (m.at - at).length() < 1m", true),
        ("m.on and (m.at - at).length() < 1m and m.n > 2", true),
        ("m.n > 2 and m.n / n > 2", true),
        // nothing that is much work, or everything, or it comes first
        ("m.on and m.n > 2", false),
        ("(m.at - at).length() < 1m", false),
        ("(m.at - at).length() < 1m and m.on", false),
        ("m.on or (m.at - at).length() < 1m", false),
        // in a list, every step of the way is a statement of its own
        ("s.on and s.x / limit > 2m", true),
        ("s.on and s.y > 1m and s.x / limit > 2m", true),
        ("(s.on and s.x / limit > 2m) or s.y > 1m", false),
        ("s.on or s.x / limit > 2m", false),
        ("s.on and s.y > 1m", false),
    ] {
        let who = if question.contains("s.") { "s in spots" } else { "m in all(Mouse)" };
        let mut p = program(&yard(&format!("for each {who} {{ if {question} {{ n += 1 }} }}")));
        shortcuts::take(&mut p, 4);
        let f = p.funs.iter().find(|f| f.name == "Cat.update").unwrap();
        assert_eq!(half_of(&p, &f.body), Some(has_half), "{question}");
        let first = juke::c::write(&p, "").contains("if (!v_few(");
        assert_eq!(first, has_half, "{question}")
    }
    // if the last step before the question is about something else, it is not the second half
    let steps = yard(
        "for each m in all(Mouse) { let close = false\nlet is_on = m.on\nif is_on { close = (m.at - at).length() < 1m }
        if close { n += 1 } }",
    );
    let mut p = program(&steps);
    assert_eq!(shortcuts::take(&mut p, 4)[0].at_once, Ok(false));
    assert!(!juke::c::write(&p, "").contains("if (!v_few("));
    // somebody else is nearly everybody, so asking for that first saves nothing
    let other = |more: &str| {
        let src = yard(&format!(
            "for each c in all(Cat) {{ if c != self and {more}(c.at - at).length() < 1m {{ n += 1 }} }}"
        ));
        let mut p = program(&src);
        shortcuts::take(&mut p, 4);
        juke::c::write(&p, "").contains("if (!v_few(")
    };
    assert!(!other("") && other("c.on and "));

    let loops = |src: &str| -> Vec<_> { loops(src).into_iter().map(|l| l.1).collect() };
    let long =
        |n: usize| loops(&yard(&format!("for each m in all(Mouse) {{ if m.on {{ {} }} }}", "n += 1\n".repeat(n))));
    assert_eq!(long(30), [Ok(false)]);
    assert_eq!(long(300), [Err(OneByOne::Long)]);
    let deep = |n: usize| {
        let (mut code, mut ends) = (String::new(), String::new());
        for i in 0..n {
            code += &format!("for each m{i} in all(Mouse) {{ if m{i}.on {{ ");
            ends += " } }"
        }
        loops(&yard(&(code + "n += 1" + &ends)))
    };
    assert_eq!(deep(2), [Ok(false); 2]);
    let five = deep(5);
    assert!(five[0] == Err(OneByOne::Long) && five[4] == Ok(false), "{five:?}")
}

/// More than 64 at once are too many for what the runtime keeps, and 0 and 1 mean one by one.
#[test]
fn how_many_can_be_asked() {
    let src = yard("for each m in all(Mouse) { if m.n > 1 { seen += 1 } }");
    let with = |many| World::new(&src, Options { many: Some(many), ..Default::default() }).map(|_| ());
    assert_eq!(with(65).unwrap_err().message, "a loop can ask 64 at once at most");
    assert!([0, 1, 2, 63, 64].into_iter().all(|n| with(n).is_ok()));
    for (many, asks) in [(0, false), (1, false), (2, true), (64, true)] {
        let mut p = program(&src);
        let all = shortcuts::take(&mut p, many);
        assert_eq!(juke::c::write(&p, "").contains("v_can_ask"), asks);
        assert_eq!(all[0].at_once.is_ok(), asks)
    }
}

/// Wrong shortcuts, written by hand. The model notices each of them.
#[test]
fn a_wrong_shortcut_is_noticed() {
    use juke::ir::{Program, St, Stmt};
    /// The first loop that asks many at once.
    fn sift(b: &mut [Stmt]) -> Option<&mut St> {
        b.iter_mut().find_map(|s| match &mut s.kind {
            k @ St::Sift { .. } => Some(k),
            St::If(_, a, _) => sift(a),
            _ => None,
        })
    }
    let play = |src: &str, plant: &dyn Fn(&mut St)| -> Result<(), String> {
        let mut p: Program = program(src);
        shortcuts::take(&mut p, 4);
        let f = p.funs.iter().position(|f| f.name == "Cat.update").unwrap();
        plant(sift(&mut p.funs[f].body).expect("a loop that asks many"));
        let quiet = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut m = Model::new(p, 60);
            m.spawn("Cat", "c");
            for i in 0..20 {
                let id = m.spawn("Mouse", "m");
                let c = m.column(m.kind("Mouse"), "n");
                m.obj_mut(id).cells[c] = Cell::Num((i * 7 % 10) as f32)
            }
            (0..3).for_each(|_| m.tick())
        }));
        std::panic::set_hook(quiet);
        done.map_err(|e| {
            e.downcast_ref::<String>().cloned().unwrap_or_else(|| e.downcast_ref::<&str>().unwrap().to_string())
        })
    };
    // it is said that no turn changes the question, but this one does
    let closest = yard("n = 100\nfor each m in all(Mouse) { if m.n < n { n = m.n } }");
    play(&closest, &|_| {}).unwrap();
    let why = play(&closest, &|s| {
        if let St::Sift { again, .. } = s {
            *again = false
        }
    })
    .unwrap_err();
    assert!(why.contains("wrong shortcut: asked before, the answer was"), "{why}");
    // the question changes something
    let simple = yard("for each m in all(Mouse) { let far = m.n\nif far > 5 { seen += 1 } }");
    play(&simple, &|_| {}).unwrap();
    let make = |s: &mut St| {
        let St::Sift { each, .. } = s else { unreachable!() };
        let (line, St::All { body, .. }) = (each.line, &mut each.kind) else { unreachable!() };
        body.insert(0, Stmt { line, kind: St::Make { into: 0, kind: 1, given: vec![] } })
    };
    let why = play(&simple, &make).unwrap_err();
    assert!(why.contains("wrong shortcut: this question can"), "{why}");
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
/// A number, in the words of whoever asks. `E` is whoever is asked, and `K` a local from outside.
fn number(r: &mut Rng, deep: usize) -> String {
    if deep == 0 || r.one_in(3) {
        let all = [
            "E.a",
            "E.a",
            "E.b",
            "(E.at.x / 1m)",
            "(E.at.z / 1m)",
            "a",
            "b",
            "(at.x / 1m)",
            "K",
            "1",
            "2.5",
            "E.life.hp",
            "life.hp",
        ];
        return r.pick(&all);
    }
    let (x, y) = (number(r, deep - 1), number(r, deep - 1));
    let how = [
        "(X + Y)",
        "(X - Y)",
        "(X * Y)",
        "(X / Y)",
        "min(X, Y)",
        "max(X, Y)",
        "lerp(X, Y, 0.3)",
        "(-X)",
        "(vec(X, Y, 1).length() + 0)",
        "vec(X, 0, Y).normalized().z",
    ];
    r.pick(&how).replace('X', &x).replace('Y', &y)
}
fn question(r: &mut Rng, deep: usize) -> String {
    if deep > 0 && r.one_in(2) {
        let (x, y) = (question(r, deep - 1), question(r, deep - 1));
        return r.pick(&["(X and Y)", "(X or Y)", "(not X)", "(X and Y)"]).replace('X', &x).replace('Y', &y);
    }
    match r.below(9) {
        0 => r.pick(&["E.on", "on", "E.rested.finished()", "(E.at - at).is_zero()"]),
        1 => "(E.at - at).length() < K * 1m".into(),
        2 => "E.life.is_weak(K)".into(),
        _ => {
            let (x, y) = (number(r, 2), number(r, 1));
            format!("{x} {} {y}", r.pick(&["<", ">", "<=", ">=", "==", "!="]))
        }
    }
}
/// What a turn does. Much of it changes what others are asked.
fn turn(r: &mut Rng, kind: &str, other: &str) -> String {
    let mut out = vec![];
    for _ in 0..1 + r.below(3) {
        out.push(
            r.pick(&[
                "a += 1",
                "b = E.a",
                "K = E.a",
                "K -= 1",
                "E.a -= 1",
                "E.b = b",
                "E.at.x += 1m",
                "at = E.at",
                "E.on = not E.on",
                "E.life.hurt()",
                "life.hurt()",
                "count += 1",
                "count = count * 1.5 + E.a",
                "E.rested.start(0.05s)",
                "say(\"x\")",
                "cue(\"x\")",
                "break",
                "continue",
                "if count > 3 { break }",
                "if E.a > 1 { continue }",
                "count += xs[E.a]",
                "if all(OTHER).count < 14 { make OTHER(a: count, on: true) }",
                "if all(KIND).count < 14 { let m = make KIND(b: 2) at at }",
                "if all(OTHER).count > 9 { destroy E }",
                "if count > 9 { destroy self }",
                "start E.wander(count)",
                "stop wander",
                "for each i in 1 to 2 { b += i }",
                "for each c in all(OTHER) { if c.a > b { b += 0.5 } }",
                "for each c in all(OTHER) { if c.a > E.b and c.on { b += 0.5 } }",
                "for each c in all(KIND) { if E.life.is_weak(c.a) { count += 1 } }",
                "for each c in all(Life) { if c.hp < E.a { count += 1\nE.a -= 1 } }",
                "if friend { friend.a += 1 }",
                "a = 100000000 * a",
                "xs.add(1)",
                "if xs.count > 6 { xs.clear() }",
                "say(\"y\")",
            ])
            .replace("KIND", kind)
            .replace("OTHER", other),
        )
    }
    // nothing can come after these
    if let Some(i) = out.iter().position(|l| l == "break" || l == "continue") {
        out.truncate(i + 1)
    }
    out.join("\n")
}
/// `most` is how long a list gets.
fn write_game(r: &mut Rng, most: usize) -> String {
    let mut out = "part Life { hp = 4
    function hurt() { hp -= 1\nif hp < -3 { hp = 5 } }
    function is_weak(than: number) { return hp < than or hp > 3 and than > 1 }
}
part Spot { a = 0\nb = 1\non = true\nat: Place\n}
"
    .to_string();
    for (kind, other) in [("Ant", "Bee"), ("Bee", "Ant")] {
        out += &format!(
            "object {kind} {{ a = 1\nb = 2\ncount = 0\nspend = 0\non = true\nat: Place\nbody: Body\nrested: Countdown\nlife: Life\nfriend: {other}?\nxs: list of number\nspots: list of Spot\ntask wander(k: number) {{ wait 0.03s\na += k * 0.1\nat.x += 1m }}\n"
        );
        out += "on update {\nif spend > 0 { for each i in 1 to spend { } }\nlet near = 2\nif not friend { for each f in all(OTHER) { friend = f } }\nif xs.count < 3 { xs.add(a) }\nfor each i in 0 to MOST / 5 { if spots.count < MOST { spots.add(Spot(a: a + i, b: count, at: at))\nspots.add(Spot(b: a, on: false)) } }\n"
            .replace("OTHER", other)
            .replace("MOST", &most.to_string())
            .as_str();
        for l in 0..2 + r.below(3) {
            let name = format!("e{l}");
            let let_first = r.one_in(2);
            let mut ask = question(r, 2);
            let mut does = turn(r, kind, other);
            let (head, of_list) = match r.below(9) {
                0..3 => (format!("for each E in all({other}) {{"), false),
                3..5 => (format!("for each E in all({kind}) {{"), false),
                5 => ("for each E in spots {".into(), true),
                6 => (format!("for each i{l} in 0 to spots.count - 1 {{\nlet E = spots[i{l}]"), true),
                7 => {
                    // a part that both kinds have
                    ask = r.pick(&["E.hp < K", "E.hp > a and E.hp < b", "E.is_weak(a)", "E.hp == life.hp"]);
                    does = r
                        .pick(&[
                            "E.hp += 1",
                            "count += E.hp",
                            "E.hurt()",
                            "make OTHER(a: 1)\nbreak",
                            "a += 1",
                            "K = E.hp",
                        ])
                        .replace("OTHER", other);
                    ("for each E in all(Life) {".into(), false)
                }
                _ => (format!("for each E in all({other}) {{\nlet x{l} = {}", number(r, 1)), false),
            };
            if !of_list && !head.contains("Life") && r.one_in(3) {
                ask = format!("{} and {ask}", r.pick(&["E != self", "not (E == self)", "E.on"]));
                if head.contains(&format!("all({other})")) {
                    ask = ask.replace("E != self and ", "").replace("not (E == self) and ", "")
                }
            }
            if of_list {
                // a part in a list has only its own fields
                ask = ask
                    .replace("E.life.is_weak(K)", "E.a > K")
                    .replace("E.life.hp", "E.b")
                    .replace("E.rested.finished()", "E.on");
                does = r.pick(&[
                    "E.a += 1",
                    "count += E.b",
                    "E.on = false",
                    "spots.resize(4)",
                    "spots.resize(spots.count / 2)",
                    "if spots.count > 7 { spots.resize(5) }",
                    "spots.clear()",
                    "E.at.x = 1m",
                    "count += 1\nbreak",
                    "if count > 5 { continue }\ncount += 1",
                    "a = E.a",
                    "count += xs[E.a]",
                    "K = E.b",
                ])
            }
            let (first, ask) =
                if let_first { (format!("let q{l} = {ask}\n"), format!("q{l}")) } else { (String::new(), ask) };
            out += &format!("{head}\n{first}if {ask} {{\n{does}\n}}\n}}\n").replace('E', &name).replace('K', "near")
        }
        out += "}\n}\n"
    }
    out
}
/// Random loops that begin with a question, played one by one and many at once.
#[test]
fn random_questions() {
    let number = |name: &str, usual: u64| std::env::var(name).ok().and_then(|n| n.parse().ok()).unwrap_or(usual);
    let (from, games) = (number("FROM", 0), number("GAMES", 40));
    let (mut sifted, mut at_once, mut again, mut one_by_one, mut errors, mut long, mut refused) = (0, 0, 0, 0, 0, 0, 0);
    // the compiled runtime stays for as long as there is a world, so with this one it is only compiled once
    let _keep = World::new("object Nobody { n = 0 }", Options::default()).unwrap_or_else(|e| panic!("{}", e.message));
    for seed in from..from + games {
        let mut r = Rng((seed + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15));
        // a few of them have so many objects and items that 64 can be asked at once
        let crowded = seed % 8 == 7;
        let src = write_game(&mut r, if crowded { 90 } else { 13 });
        let mut p = match check(&src) {
            Ok(p) => p,
            Err(e) => {
                refused += 1;
                if std::env::var("SHOW").is_ok() {
                    println!(
                        "game {seed}, line {}: {}\n    {}",
                        e.at.line,
                        e.message,
                        src.lines().nth(e.at.line as usize - 1).unwrap()
                    )
                }
                continue;
            }
        };
        let many = if crowded { [16, 32, 64][seed as usize / 8 % 3] } else { [2, 3, 4, 5, 8][seed as usize % 5] };
        for l in shortcuts::take(&mut p, many) {
            match l.at_once {
                Ok(a) => (at_once, again) = (at_once + 1, again + a as u32),
                Err(_) => one_by_one += 1,
            }
        }
        let speed = [Speed::Edit, Speed::Play, Speed::Check][seed as usize % 3];
        let facts = seed % 7 != 3;
        let how = |many| Options { speed, many: Some(many), facts, ..Default::default() };
        let mut slow = World::new(&src, how(0)).unwrap_or_else(|e| panic!("{}", e.message));
        let world = World::new(&src, how(many)).unwrap_or_else(|e| panic!("{}", e.message));
        let mut g = Pair { model: Model::new(p, 60), world };
        g.model.careful = !facts;
        for i in 0..if crowded { 40 + r.below(100) } else { 18 } {
            let kind = ["Ant", "Bee"][i % 2];
            let (a, b, _) =
                (g.model.spawn(kind, "S"), g.world.spawn(kind, "S", 0).unwrap(), slow.spawn(kind, "S", 0).unwrap());
            for (field, v) in [
                ("a", r.below(6) as f32 - 1.0),
                ("b", r.below(5) as f32),
                ("at.x", r.below(4) as f32),
                ("at.z", r.below(3) as f32),
            ] {
                let c = g.model.column(g.model.kind(kind), field);
                g.model.obj_mut(a).cells[c] = Cell::Num(v);
                assert!(g.world.set(b, field, Value::Num(v)) && slow.set(b, field, Value::Num(v)))
            }
        }
        for t in 0..if crowded { 8 } else { 25 } {
            // some have few turns left, and then the loops stop in the middle
            for (a, b) in g.all() {
                let left = if r.one_in(6) { 1_000_000 - r.below(120) as u32 } else { 0 };
                let kind = g.model.objects().iter().find(|o| o.id == a).unwrap().kind;
                let c = g.model.column(kind, "spend");
                g.model.obj_mut(a).cells[c] = Cell::Num(left as f32);
                assert!(
                    g.world.set(b, "spend", Value::Num(left as f32)) && slow.set(b, "spend", Value::Num(left as f32))
                )
            }
            g.model.tick();
            assert!(g.world.tick(&[]) && slow.tick(&[]));
            errors += g.model.messages.iter().filter(|m| m.contains(" stopped at line ")).count();
            long += g.model.messages.iter().filter(|m| m.contains("ran too long")).count();
            let save = |what: String| {
                let file = std::env::temp_dir().join("juke-many.jk");
                let _ = std::fs::write(&file, &src);
                panic!("game {seed}, {many} at once, tick {t}, written to {}: {what}", file.display())
            };
            if g.world.hash() != slow.hash() {
                save("asking many at once ends in another state".into())
            }
            if let Err(e) = g.compare() {
                save(e)
            }
        }
        sifted += g.model.sifted.get()
    }
    println!(
        "{sifted} were asked before their turn, in {at_once} loops, and {again} of these ask again. {one_by_one} loops ask one by one. {errors} errors, {long} of them because it ran too long. {refused} games refused"
    );
    assert!(refused * 10 <= games, "{refused} of {games} were not right");
    assert!(
        games < 40 || sifted > 50_000 && at_once > 100 && again > 30 && long > 100,
        "{sifted} {at_once} {again} {long}"
    )
}
