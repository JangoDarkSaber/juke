//! What the compiler leaves out because it is certain, as compiler/shortcuts.rs says it. Every game in here runs in every
//! way that there is: with the shortcuts and without, compiled for editing, for playing and for checking, and in the
//! simple model before and after. The model and `Speed::Check` look at every shortcut whether it leads to the right place.
#[path = "model/mod.rs"]
#[allow(dead_code)]
mod model;
use juke::ir::{Expr, Program, St, Stmt, Who, any};
use juke::shortcuts::{self, Why};
use juke::{Options, Speed, Value, World, check::check};
use model::{Cell, Id, Model};

/// So many are asked at once in these tests, because few objects are in them.
const MANY: u32 = 4;
fn program(src: &str) -> Program {
    check(src).unwrap_or_else(|e| panic!("line {}: {}", e.at.line, e.message))
}
/// One game in every way. After every tick they have to be the same.
struct Game {
    worlds: Vec<World>,
    models: [Model; 2],
    kinds: Vec<String>,
}
impl Game {
    fn new(src: &str) -> Game {
        let mut worlds = vec![];
        for speed in [Speed::Edit, Speed::Play, Speed::Check] {
            // with few objects, only a few can be asked at once
            for (shortcuts, many) in [(true, 3), (true, 0), (false, 0)] {
                let how = Options { speed, shortcuts, many: Some(many), ..Default::default() };
                worlds.push(World::new(src, how).unwrap_or_else(|e| panic!("line {}: {}", e.line, e.message)))
            }
        }
        let mut after = program(src);
        let loops = shortcuts::take(&mut after, MANY);
        assert!(loops.iter().any(|l| matches!(l.by_row, Some(Ok(1..)))), "nothing is read by row: {loops:?}");
        let kinds = after.kinds.iter().map(|k| k.name.to_string()).collect();
        Game { worlds, models: [program(src), after].map(|p| Model::new(p, 60)), kinds }
    }
    fn spawn(&mut self, kind: &str) {
        self.models.iter_mut().for_each(|m| _ = m.spawn(kind, "S"));
        self.worlds.iter_mut().for_each(|w| _ = w.spawn(kind, "S", 0).unwrap())
    }
    fn ids(m: &Model, kind: &str) -> Vec<Id> {
        let k = m.kind(kind);
        m.objects().iter().filter(|o| o.kind == k).map(|o| o.id).collect()
    }
    fn despawn(&mut self, kind: &str, n: usize) {
        self.models.iter_mut().for_each(|m| m.despawn(Game::ids(m, kind)[n]));
        self.worlds.iter_mut().for_each(|w| assert!(w.despawn(w.all(kind)[n])))
    }
    fn set(&mut self, kind: &str, n: usize, field: &str, v: f32) {
        for m in &mut self.models {
            let (id, c) = (Game::ids(m, kind)[n], m.column(m.kind(kind), field));
            m.obj_mut(id).cells[c] = Cell::Num(v)
        }
        self.worlds.iter_mut().for_each(|w| assert!(w.set(w.all(kind)[n], field, Value::Num(v))))
    }
    /// One field of everyone of a kind, the oldest first.
    fn all(&self, kind: &str, field: &str) -> Vec<f32> {
        self.worlds[0].numbers(kind, field).unwrap().to_vec()
    }
    /// One tick for everybody. Gives back what was said about errors.
    fn tick(&mut self) -> Vec<String> {
        let mut said = vec![];
        for (i, w) in self.worlds.iter_mut().enumerate() {
            assert!(w.tick(&[]));
            let all: Vec<_> = std::iter::from_fn(|| w.next_message()).map(|m| m.text).collect();
            let ends: Vec<_> = std::iter::from_fn(|| w.next_ending()).map(|m| m.text).collect();
            said.push((w.hash(), all, ends));
            assert_eq!(said[i], said[0], "way {i}")
        }
        for (i, m) in self.models.iter_mut().enumerate() {
            m.tick();
            for kind in &self.kinds {
                let (k, ids) = (m.kind(kind), Game::ids(m, kind));
                assert_eq!(ids.len(), self.worlds[0].all(kind).len(), "model {i}: how many of {kind}");
                for (c, column) in m.columns(k).iter().enumerate() {
                    let Some(there) = self.worlds[0].numbers(kind, &column.name) else { continue };
                    for (id, there) in ids.iter().zip(there) {
                        let o = m.objects().iter().find(|o| o.id == *id).unwrap();
                        let Cell::Num(v) = o.cells[c] else { continue };
                        assert_eq!(v.to_bits(), there.to_bits(), "model {i}: {}, {v} and {there}", column.name)
                    }
                }
            }
        }
        said.swap_remove(0).1
    }
}
fn by_row(src: &str) -> Vec<(u32, Result<usize, Why>)> {
    shortcuts::take(&mut program(src), MANY).into_iter().filter_map(|l| Some((l.line, l.by_row?))).collect()
}

/// Every loop in the examples and in what the benchmarks run.
#[test]
fn everyday_loops_read_by_row() {
    let gems = include_str!("../examples/gems/gems.jk");
    let all = by_row(gems);
    let line = |what: &str| gems.lines().position(|l| l.contains(what)).unwrap() as u32 + 1;
    // wolves and archers have a function each for walking
    for (what, n, times) in
        [("in all(Prop)", 1, 1), ("for each shot in", 1, 1), ("for each other in", 1, 2), ("in all(Hero)", 3, 1)]
    {
        assert_eq!(all.iter().filter(|l| **l == (line(what), Ok(n))).count(), times, "{what}: {all:?}")
    }
    assert_eq!(all.len(), 7, "{all:?}");
    assert!(all.iter().all(|l| matches!(l.1, Ok(1..))), "{all:?}");
}

/// Whoever is destroyed stays until the step is over, for the loop as well.
#[test]
fn somebody_who_is_destroyed_can_be_read_until_the_step_is_over() {
    let mut g = Game::new(
        "object Egg { n = 1 }
object Nest {
    sum = 0
    on update {
        for each egg in all(Egg) {
            if egg.n > 2 { destroy egg }
            egg.n += 1
            sum += egg.n
        }
    }
}",
    );
    g.spawn("Nest");
    for n in 1..4 {
        g.spawn("Egg");
        g.set("Egg", n - 1, "n", n as f32)
    }
    for (sum, left) in [(9.0, vec![2.0, 3.0]), (16.0, vec![3.0]), (20.0, vec![]), (20.0, vec![])] {
        assert!(g.tick().is_empty());
        assert_eq!((g.all("Nest", "sum"), g.all("Egg", "n")), (vec![sum], left))
    }
}

/// Making somebody can move every field of that kind in memory, in the middle of a turn of a loop.
#[test]
fn the_fields_can_move_while_a_loop_reads_them() {
    let mut g = Game::new(
        "object Cell {
    n = 1
    more = 0
    on update {
        for each cell in all(Cell) {
            cell.n += 1
            for each i in 1 to more { make Cell(n: 100) }
            cell.n += 1
            n += cell.n
        }
        more = 0
    }
}",
    );
    let mut n = [1.0; 3].to_vec();
    (0..3).for_each(|_| g.spawn("Cell"));
    // there is room for 64 at first, and then for twice as many each time. So the last ones move everything, up to three times
    for more in [1, 5, 0, 25, 45, 90] {
        g.set("Cell", 1, "more", more as f32);
        assert!(g.tick().is_empty());
        for me in 0..n.len() {
            for other in 0..n.len() {
                n[other] += 1.0;
                if me == 1 {
                    n.extend((0..more).map(|_| 100.0))
                }
                n[other] += 1.0;
                n[me] += n[other]
            }
        }
        assert_eq!(g.all("Cell", "n"), n, "with {more} more");
        // so that the numbers stay small enough to be exact
        for (i, n) in n.iter_mut().enumerate() {
            *n = 1.0;
            g.set("Cell", i, "n", 1.0)
        }
        while n.len() > 3 {
            n.pop();
            g.despawn("Cell", n.len())
        }
    }
}

/// The same object under three names: `self`, and what two loops call it.
#[test]
fn one_object_can_have_several_names() {
    let mut g = Game::new(
        "object A {
    n = 1
    seen = 0
    on update {
        for each a in all(A) {
            for each b in all(A) {
                a.n += 1
                b.n = b.n * 2 - a.n
                n -= b.n
                seen += a.n + b.n
            }
        }
    }
}",
    );
    (0..3).for_each(|i| {
        g.spawn("A");
        g.set("A", i, "n", i as f32)
    });
    let (mut n, mut seen) = ([0.0f32, 1.0, 2.0], [0.0f32; 3]);
    for _ in 0..3 {
        assert!(g.tick().is_empty());
        for me in 0..3 {
            for a in 0..3 {
                for b in 0..3 {
                    n[a] += 1.0;
                    n[b] = n[b] * 2.0 - n[a];
                    n[me] -= n[b];
                    seen[me] += n[a] + n[b]
                }
            }
        }
        assert_eq!((g.all("A", "n"), g.all("A", "seen")), (n.to_vec(), seen.to_vec()))
    }
}

/// A step that ends in an error puts back what it wrote by row, also if the fields have moved in between.
#[test]
fn a_step_that_fails_puts_everything_back() {
    let mut g = Game::new(
        "object Cell {
    n = 1
    wrong = 0
    spend = 0
    pause: Countdown
    on update {
        for each cell in all(Cell) {
            cell.n += 1
            for each i in 1 to spend { }
            if wrong > 0 {
                for each i in 1 to 100 { make Cell(n: 100) }
                cell.n += 1
                if cell.n > wrong { pause.start(5000000s) }
            }
        }
    }
}",
    );
    (0..3).for_each(|_| g.spawn("Cell"));
    assert!(g.tick().is_empty());
    assert_eq!(g.all("Cell", "n"), [4.0; 3]);
    // the second one fails in the last turn of its loop, after 300 have been made
    g.set("Cell", 1, "wrong", 6.0);
    g.set("Cell", 2, "n", 5.0);
    assert_eq!(g.tick(), ["Cell.update stopped at line 13: This duration is too long"]);
    assert_eq!(g.all("Cell", "n"), [6.0, 6.0, 7.0]);
    // and here one runs out of turns, for its third object
    g.set("Cell", 1, "wrong", 0.0);
    g.set("Cell", 1, "spend", 400_000.0);
    assert_eq!(g.tick(), ["Cell.update stopped at line 9: This ran too long and was stopped"]);
    assert_eq!(g.all("Cell", "n"), [8.0, 8.0, 9.0])
}

const LIVES: &str = "
part Life {
    tuning { most = 10 }
    left = most
    place: Place
    safe: Flag
    seen: list of number
    function hurt(by: number) {
        if not safe.is_on() { left -= by }
        return left
    }
    task heal(by: number) {
        safe.hold()
        wait 0.05s
        left += by
    }
}
object Ant { a = 0
    life: Life(most: 3) }
object Bee { b = 0
    c: Direction
    life: Life }
object Cat { life: Life(most: 30)
    d = 0 }
object Judge {
    sum = 0
    far = 0
    on update {
        for each life in all(Life) {
            sum += life.hurt(1)
            life.place.x += 1m
            life.place += vec(0m, life.left * 1m, 2m)
            far = max(far, (life.place - vec(1m, 1m, 1m)).length() / 1m)
            life.seen.add(life.left)
            sum += life.seen.count
            for each one in life.seen { sum += one }
            if life.left < 5 { start life.heal(4) }
            if life.left == 8 { stop life.heal }
            if life.seen.count > 7 { life.seen.clear() }
        }
    }
}";
/// Several kinds with the same part, and each keeps it somewhere else: values, vectors, lists, functions and tasks.
#[test]
fn a_loop_can_go_through_several_kinds() {
    let mut g = Game::new(LIVES);
    ["Cat", "Judge", "Ant", "Bee", "Ant", "Cat", "Bee", "Judge"].into_iter().for_each(|k| g.spawn(k));
    for t in 0..80 {
        assert!(g.tick().is_empty());
        if t % 20 == 10 {
            g.despawn("Ant", 0);
            g.spawn("Ant");
            g.spawn("Bee")
        }
    }
    let lives = |k| g.all(k, "life.left");
    assert!(g.all("Judge", "sum")[0] != 0.0 && lives("Ant").len() == 2 && lives("Bee").len() == 6);
}

/// A loop in a task comes to an end before the task waits. By the next one, somebody can have left, and everyone behind
/// is in another row.
#[test]
fn rows_can_change_between_two_steps_of_a_task() {
    let mut g = Game::new(
        "object Egg { n = 0 }
object Nest {
    sum = 0
    go = 1
    on update {
        if go > 0 { start count() }
        go = 0
    }
    task count() {
        for each i in 1 to 6 {
            for each egg in all(Egg) {
                egg.n += i
                sum += egg.n
            }
            wait 0.05s
            for each egg in all(Egg) { sum += egg.n * 100 }
        }
    }
}",
    );
    g.spawn("Nest");
    let mut eggs: Vec<f32> = (0..6).map(|i| i as f32 * 10.0).collect();
    for (i, n) in eggs.iter().enumerate() {
        g.spawn("Egg");
        g.set("Egg", i, "n", *n)
    }
    let mut sum = 0.0;
    for t in 0..18 {
        assert!(g.tick().is_empty());
        // 0.05 seconds are three ticks
        if t % 3 == 0 {
            if t > 0 {
                sum += eggs.iter().sum::<f32>() * 100.0
            }
            for n in &mut eggs {
                *n += (t / 3 + 1) as f32;
                sum += *n
            }
        } else {
            g.despawn("Egg", t % eggs.len());
            eggs.remove(t % eggs.len());
            g.spawn("Egg");
            eggs.push(0.0)
        }
        assert_eq!((g.all("Nest", "sum"), g.all("Egg", "n")), (vec![sum], eggs.clone()), "tick {t}")
    }
}

/// A task that began in older code goes on in it, where the fields have other numbers than in the new one, and where one
/// kind of object is not known.
#[test]
fn older_code_reads_the_right_fields_after_a_live_edit() {
    let game = |field: &str, how: &str, more: &str| {
        format!(
            "part Life {{ {field}
    left = 10 }}
object Ant {{ {field}
    life: Life }}
{more}
object Bee {{ life: Life
    {field} }}
object Judge {{
    {field}
    go = 1
    sum = 0
    on update {{
        if go > 0 {{ start count() }}
        go = 0
    }}
    task count() {{
        for each i in 1 to 4 {{
            for each life in all(Life) {{
                life.left -= 1
                sum {how}
            }}
            wait 0.05s
        }}
    }}
}}"
        )
    };
    let old = game("", "+= life.left", "");
    let new = game("extra = 7", "-= life.left", "object Cat {\n    life: Life\n}");
    let mut sums = vec![];
    for (speed, shortcuts) in [(Speed::Edit, false), (Speed::Edit, true), (Speed::Play, true), (Speed::Check, true)] {
        let how = Options { speed, shortcuts, ..Default::default() };
        let mut w = World::new(&old, how).unwrap_or_else(|e| panic!("line {}: {}", e.line, e.message));
        let judge = w.spawn("Judge", "J", 0).unwrap();
        ["Ant", "Bee", "Ant"].iter().for_each(|k| _ = w.spawn(k, k, 0).unwrap());
        let mut seen = vec![];
        for t in 0..24 {
            assert!(w.tick(&[]));
            if t == 4 {
                w.reload(&new).unwrap_or_else(|e| panic!("line {}: {}", e.line, e.message));
                // the new code knows this kind, and the task in the old one does not
                w.spawn("Cat", "C", 0).unwrap();
                w.spawn("Ant", "A", 0).unwrap();
            }
            if t == 13 {
                // now another task runs in the new code
                assert!(w.set(judge, "go", Value::Num(1.0)))
            }
            seen.push((w.get(judge, "sum"), w.hash()))
        }
        assert!(w.next_message().is_none());
        sums.push(seen)
    }
    let sum = |t: usize| sums[0][t].0;
    // two ants and a bee: 9, 8, 7 and 6 for each. The new ant comes after the second round, and the cat never counts
    assert_eq!((sum(0), sum(3)), (Some(Value::Num(27.0)), Some(Value::Num(51.0))));
    assert_eq!(sum(6), Some(Value::Num(51.0 + 21.0 + 9.0)));
    assert_eq!(sum(9), Some(Value::Num(81.0 + 18.0 + 8.0)));
    // the new code has another task by then, which takes away
    let [Some(Value::Num(before)), Some(Value::Num(after))] = [sum(13), sum(23)] else { panic!() };
    assert!(after < before, "{before} and {after}");
    sums.iter().for_each(|s| assert_eq!(s, &sums[0]))
}

/// A loop that gives its name to somebody else looks him up, and everything else in the program is as quick as before.
#[test]
fn a_name_that_can_stand_for_somebody_else_is_looked_up() {
    let src = "object A {
    n = 1
    big = 0
    on update {
        for each a in all(A) {
            if a.n > 4 { a = self }
            a.n += 1
        }
        for each a in all(A) { big = max(big, a.n) }
        for each a in all(A) {
            for each b in all(A) {
                b.n += 1
                a.n -= 1
                if b.n > a.n { b = a }
                b.big += 1
            }
        }
    }
}";
    // in the last pair of loops the outer name can be relied on, and the inner one cannot
    assert_eq!(by_row(src), [(5, Err(Why::Renamed)), (9, Ok(1)), (10, Ok(3)), (11, Err(Why::Renamed))]);
    let mut g = Game::new(src);
    (0..4).for_each(|i| {
        g.spawn("A");
        g.set("A", i, "n", (i * 2) as f32)
    });
    let (mut n, mut big) = ([0.0f32, 2.0, 4.0, 6.0], [0.0f32; 4]);
    for _ in 0..5 {
        assert!(g.tick().is_empty());
        for me in 0..4 {
            for a in 0..4 {
                let a = if n[a] > 4.0 { me } else { a };
                n[a] += 1.0
            }
            big[me] = n.iter().fold(big[me], |m, n| m.max(*n));
            for a in 0..4 {
                for b in 0..4 {
                    n[b] += 1.0;
                    n[a] -= 1.0;
                    big[if n[b] > n[a] { a } else { b }] += 1.0
                }
            }
        }
        assert_eq!((g.all("A", "n"), g.all("A", "big")), (n.to_vec(), big.to_vec()))
    }
}

/// The body of the first loop over everyone in this function, and the local for its name.
fn first_loop<'a>(p: &'a mut Program, function: &str) -> (&'a mut Vec<Stmt>, usize) {
    fn find(b: &mut [Stmt]) -> Option<(&mut Vec<Stmt>, usize)> {
        b.iter_mut().find_map(|s| match &mut s.kind {
            St::All { item, body, .. } => Some((body, *item)),
            St::Count { body, .. } => find(body),
            St::If(_, a, _) => find(a),
            _ => None,
        })
    }
    let f = p.funs.iter_mut().find(|f| f.name == function).unwrap();
    find(&mut f.body).unwrap()
}
const COUNT: &str = "object Egg { n = 0 }
object Nest {
    go = 1
    on update {
        if go > 0 { start count() }
        go = 0
    }
    task count() {
        for each egg in all(Egg) { egg.n += 1 }
    }
}";
/// The language does not let a loop over everyone wait. If it ever does, this is still right.
#[test]
fn a_loop_that_waits_looks_everybody_up() {
    let wait = || Stmt { line: 9, kind: St::Wait(Expr::Num(0.05)) };
    let nest = |kind| Stmt { line: 9, kind };
    let yes = || Expr::Bool(true);
    for deep in [
        wait(),
        nest(St::If(yes(), vec![], vec![wait()])),
        nest(St::While(vec![], yes(), vec![nest(St::If(yes(), vec![wait()], vec![]))])),
    ] {
        let mut p = program(COUNT);
        first_loop(&mut p, "Nest.count").0.push(deep);
        let loops = shortcuts::take(&mut p, MANY);
        assert_eq!(loops[0].by_row, Some(Err(Why::Waits)));
        assert!(!format!("{p:?}").contains("Row("));
    }
    assert_eq!(by_row(COUNT), [(9, Ok(2))])
}

/// Puts a shortcut into a loop where it is wrong, and says whether the model notices. After the first tick, somebody can
/// leave, and everyone behind moves up a row.
fn is_noticed(src: &str, change: impl Fn(&mut Vec<Stmt>, usize), leaves: bool) -> bool {
    let mut p = program(src);
    let (body, item) = first_loop(&mut p, "Nest.count");
    change(body, item);
    let mut wrong = 0;
    for s in body {
        if let St::Set(place, _) = &mut s.kind {
            place.who = Who::Row(item);
            wrong += 1
        }
    }
    assert!(wrong > 0, "nothing was planted");
    let run = std::panic::AssertUnwindSafe(|| {
        let mut m = Model::new(p, 60);
        m.spawn("Nest", "N");
        (0..3).for_each(|_| _ = m.spawn("Egg", "E"));
        for t in 0..6 {
            m.tick();
            if t == 0 && leaves {
                let first = Game::ids(&m, "Egg")[0];
                m.despawn(first)
            }
        }
    });
    std::panic::catch_unwind(run).is_err()
}
/// The checks check something: a shortcut that is wrong does not get past the model.
#[test]
fn a_wrong_shortcut_is_noticed() {
    let nothing = |_: &mut Vec<Stmt>, _| {};
    assert!(!is_noticed(COUNT, nothing, true), "this one is right");
    let renamed = COUNT.replace("{ egg.n += 1 }", "{ for each other in all(Egg) { egg = other }\n egg.n += 1 }");
    assert!(is_noticed(&renamed, nothing, false));
    let wait = |b: &mut Vec<Stmt>, _| b.insert(0, Stmt { line: 9, kind: St::Wait(Expr::Num(0.05)) });
    assert!(is_noticed(COUNT, wait, true));
    assert!(is_noticed(COUNT, wait, false), "it leads to the right row, but only by luck")
}

/// A shortcut changes how something is worked out, and not which program it is. Recorded games rely on that.
#[test]
fn a_program_keeps_its_number() {
    for src in [LIVES, include_str!("../examples/gems/gems.jk"), "object A { n = 1 }"] {
        let mut p = program(src);
        let id = p.id();
        shortcuts::take(&mut p, MANY);
        assert_eq!(p.id(), id)
    }
    assert_ne!(program(LIVES).id(), program(&LIVES.replace("hurt(1)", "hurt(2)")).id())
}

/// What the compiler finds out about loops, for every statement that sets a name or waits.
#[test]
fn every_way_to_set_a_name_is_seen() {
    let mut p = program(
        "part P { n = 0 }
object A {
    b: A?
    ps: list of P
    others: list of A
    on update {
        let x = 1
        let v = vec(1, 2, 3)
        v.x = 2
        let a = make A
        for each o in others { x += 1 }
        for each o in all(A) { x += 1 }
        for each q in ps { x += q.n }
        for each i in 1 to 3 { x += i }
        x = f()
        ps[0].n = 2
    }
    function f() { return 3 }
}",
    );
    let f = p.funs.iter_mut().find(|f| f.name == "A.update").unwrap();
    for (i, (name, _)) in f.locals.iter().enumerate() {
        assert!(any(&f.body, &|s| s.sets().contains(&i)), "nothing sets {name}")
    }
}
