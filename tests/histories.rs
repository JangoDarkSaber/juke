//! Two worlds with the same hash go on in the same way, whatever they have been through. Room that a list still has from
//! before, links to those who are gone, and effects that are over cannot be seen by a game. So they must not decide
//! anything either: not a value, not a message, and not where a step is stopped that does too much.
use juke::{Link, Options, Speed, Value, World};

const LONG: &str = "This ran too long and was stopped";

fn world(src: &str, speed: Speed) -> World {
    World::new(src, Options { speed, ..Options::default() })
        .unwrap_or_else(|e| panic!("line {}: {}", e.line, e.message))
}
fn set(w: &mut World, who: Link, field: &str, v: f32) {
    assert!(w.set(who, field, Value::Num(v)), "{field}")
}
fn said(w: &mut World) -> Vec<String> {
    let mut all: Vec<_> = std::iter::from_fn(|| w.next_message()).map(|m| m.text).collect();
    all.extend(std::iter::from_fn(|| w.next_ending()).map(|m| m.text));
    all
}
/// The line of the code that has this in it.
fn line_of(src: &str, text: &str) -> usize {
    assert_eq!(src.matches(text).count(), 1, "{text}");
    src.lines().position(|l| l.contains(text)).unwrap() + 1
}
/// Both go on, and everything has to be the same in every tick. Gives back what was said in the first one.
fn both(what: &str, a: &mut World, b: &mut World, ticks: usize) -> Vec<String> {
    assert_eq!(a.hash(), b.hash(), "{what}: they have to begin the same");
    let mut first = None;
    for t in 1..=ticks {
        assert!(a.tick(&[]) && b.tick(&[]));
        let (x, y) = (said(a), said(b));
        assert_eq!(x, y, "{what}, tick {t}");
        assert_eq!(a.hash(), b.hash(), "{what}, tick {t}");
        first.get_or_insert(x);
    }
    first.unwrap()
}

/// Tells the same object in both worlds to do something for one tick. Then they go on for two more.
fn do_it(what: &str, a: &mut World, b: &mut World, who: Link, order: i32, n: f32) -> Vec<String> {
    for w in [&mut *a, &mut *b] {
        set(w, who, "order", order as f32);
        set(w, who, "n", n)
    }
    let text = both(what, a, b, 1);
    for w in [&mut *a, &mut *b] {
        set(w, who, "order", 0.0)
    }
    both(what, a, b, 2);
    text
}

/// Everything that makes a list longer or shorter, or goes through a copy of it.
const LISTS: &str = "
part Coin {
    worth = 1
    way: Direction
    heavy = false
}
object Collector {
    once = 0                // how long the lists have been before
    order = 0
    n = 0
    seen = 0
    numbers: list of number
    ways: list of Direction
    coins: list of Coin
    on update {
        if once > 0 {
            numbers.resize(once)
            ways.resize(once)
            coins.resize(once)
            numbers.clear()
            ways.clear()
            coins.clear()
        }
        once = 0
        if order == 1 { for each i in 1 to n { numbers.add(i) } }
        if order == 2 { for each i in 1 to n { ways.add(vec(i, 1, 2)) } }
        if order == 3 { for each i in 1 to n { coins.add(Coin(worth: i, way: vec(1, i, 2), heavy: true)) } }
        if order == 4 {
            // longer and longer, so that a list without room has to move again and again
            for each i in 1 to n {          // 4
                numbers.resize(i * 60)
                numbers[i * 60 - 1] = i
            }
        }
        if order == 5 {
            numbers.resize(80)
            for each i in 1 to n {
                for each x in numbers {     // needs a copy every time
                    numbers.add(x)
                    seen += 1
                    break
                }
                numbers.remove(0)
            }
        }
    }
}";

#[test]
fn room_from_before_does_not_change_how_long_a_step_can_go_on() {
    let orders = [
        // what to do, how often, how long the lists are then, and whether that is too much
        (1, 65.0, [65, 0, 0], None),
        (1, 900_000.0, [900_000, 0, 0], None),
        (1, 1_000_000.0, [1_000_000, 0, 0], None),
        (1, 1_000_001.0, [0, 0, 0], Some("numbers.add(i) } }")),
        (2, 950_000.0, [0, 950_000, 0], None),
        (2, 1_000_001.0, [0, 0, 0], Some("ways.add(vec(i, 1, 2))")),
        (3, 950_000.0, [0, 0, 950_000], None),
        (3, 1_000_001.0, [0, 0, 0], Some("coins.add(Coin(worth: i, way")),
        // every turn counts one, and one more for every 8 items that the list is to have
        (4, 516.0, [30_960, 0, 0], None),
        (4, 517.0, [0, 0, 0], Some("// 4")),
        // 10 to begin with, and in every turn 1 for each loop, 10 for the copy and 10 to find what is to be removed
        (5, 45_454.0, [80, 0, 0], None),
        (5, 45_455.0, [0, 0, 0], Some("needs a copy every time")),
    ];
    for speed in [Speed::Edit, Speed::Play] {
        let make = |once: f32| {
            let mut w = world(LISTS, speed);
            let all = orders.map(|_| w.spawn("Collector", "one", 1).unwrap());
            for who in all {
                set(&mut w, who, "once", once);
                w.tick(&[]);
            }
            assert!(said(&mut w).is_empty());
            (w, all)
        };
        let ((mut a, all), (mut b, _)) = (make(0.0), make(1_000_000.0));
        for (one, (order, n, long, line)) in all.into_iter().zip(orders) {
            let what = format!("{speed:?}, order {order}, {n} times");
            let text = do_it(&what, &mut a, &mut b, one, order, n);
            let want = line.map(|l| format!("Collector.update stopped at line {}: {LONG}", line_of(LISTS, l)));
            assert_eq!(text, Vec::from_iter(want), "{what}");
            let now = ["numbers", "ways", "coins.worth"].map(|l| a.list(one, l).unwrap().len());
            assert_eq!(now, long, "{what}");
        }
    }
}

/// Lists of others, and everything that looks at a whole list of them.
const NEST: &str = "
object Nest {
    birds: list of Bird
    numbers: list of number
    one: Bird?
    many = false
    ready = false
    order = 0
    n = 0
    score = 0
    on update {
        if not ready {
            for each bird in all(Bird) { if many or bird.points > 1 { birds.add(bird) } }
            ready = true
            many = false
        }
        if one {
            if order == 1 {
                for each i in 1 to n {
                    for each bird in birds { score += bird.points }    // 1
                }
            }
            if order == 2 { for each i in 1 to n { score += birds.count } }
            if order == 3 { for each i in 1 to n { if birds.has(one) { score += 1 } } }
            if order == 4 {
                for each i in 1 to n {              // 4
                    birds.remove(one)
                    birds.add(one)
                }
            }
            if order == 5 {
                for each i in 1 to n {
                    for each bird in birds {        // needs a copy every time
                        if i > n { birds.add(bird) }
                        score += 1
                        break
                    }
                }
            }
            if order == 6 {
                birds.add(one)                      // the same one twice
                birds.remove(one)
                birds.add(one)
                for each bird in birds {
                    score += birds.count            // whoever is destroyed is there until the step is over
                    if bird.points > 2 { destroy bird }
                }
                make Bird(points: 5)
            }
            if order == 7 {
                birds.add(one)
                for each bird in birds { score += bird.points }
                birds.remove(one)
                birds.clear()
                score = numbers[0]
            }
        }
    }
}
object Bird { points = 1 }";

/// A nest with 128 birds in its list. If there have been `many`, 896 more were in it, everywhere in between.
fn nest(src: &str, speed: Speed, nests: usize, many: bool) -> (World, Vec<Link>) {
    let mut w = world(src, speed);
    let all: Vec<_> = (0..nests).map(|i| w.spawn("Nest", "nest", i as u64).unwrap()).collect();
    let birds: Vec<_> = (0..1024).map(|i| w.spawn("Bird", "", i).unwrap()).collect();
    for (i, bird) in birds.iter().enumerate() {
        if i % 8 == 5 {
            set(&mut w, *bird, "points", (2 + i % 3) as f32)
        }
    }
    for n in &all {
        assert!(w.set(*n, "many", Value::Bool(many)))
    }
    w.tick(&[]);
    for bird in birds.iter().enumerate().filter(|(i, _)| i % 8 != 5).map(|b| b.1) {
        assert!(w.despawn(*bird))
    }
    for n in &all {
        assert!(w.set(*n, "one", Value::Link(birds[5 + 8 * 40])));
        assert_eq!(w.list(*n, "birds").unwrap().len(), 128)
    }
    assert!(said(&mut w).is_empty());
    (w, all)
}

#[test]
fn whoever_is_gone_does_not_change_how_long_a_step_can_go_on() {
    let empty = "There is no item 0 in this list. It is empty";
    let orders = [
        // what to do, how often, what the score is then, and what is wrong with it. In each turn:
        (1, 7_751.0, 385.0 * 7_751.0, None), // 1, and 1 for each of the 128 birds
        (1, 7_752.0, 0.0, Some(("for each bird in birds { score += bird.points }    // 1", LONG))),
        (2, 58_824.0, 128.0 * 58_824.0, None), // 1, and 16 to count 128 birds
        (2, 58_825.0, 0.0, Some(("score += birds.count } }", LONG))),
        (3, 58_824.0, 58_824.0, None), // the same to find one
        (3, 58_825.0, 0.0, Some(("birds.has(one)", LONG))),
        (4, 58_824.0, 0.0, None),
        (4, 58_825.0, 0.0, Some(("// 4", LONG))),
        (5, 55_555.0, 55_555.0, None), // 1 for each loop, and 16 for the copy
        (5, 55_556.0, 0.0, Some(("needs a copy every time", LONG))),
        (7, 1.0, 0.0, Some(("score = numbers[0]", empty))),
        (6, 1.0, 129.0 * 129.0, None), // comes last, because it destroys most of them
    ];
    for speed in [Speed::Edit, Speed::Play] {
        let ((mut a, all), (mut b, _)) =
            (nest(NEST, speed, orders.len(), false), nest(NEST, speed, orders.len(), true));
        for (one, (order, n, score, line)) in all.into_iter().zip(orders) {
            let what = format!("{speed:?}, order {order}, {n} times");
            let before = a.list(one, "birds");
            let text = do_it(&what, &mut a, &mut b, one, order, n);
            let want = line.map(|(l, why)| format!("Nest.update stopped at line {}: {why}", line_of(NEST, l)));
            assert_eq!(text, Vec::from_iter(want), "{what}");
            assert_eq!(a.get(one, "score"), Some(Value::Num(score)), "{what}");
            if text.len() > 0 {
                assert_eq!(a.list(one, "birds"), before, "{what}")
            }
        }
    }
}

/// Four of them use up nearly everything that a tick has. The fifth is stopped, and at the same turn in both worlds.
#[test]
fn a_tick_ends_for_everyone_in_the_same_place() {
    for speed in [Speed::Edit, Speed::Play] {
        let ((mut a, all), (mut b, _)) = (nest(NEST, speed, 7, false), nest(NEST, speed, 7, true));
        for w in [&mut a, &mut b] {
            for (i, one) in all.iter().enumerate() {
                set(w, *one, "order", 1.0);
                // 4 times 7,751 turns of 129 leave 484, which is enough for one more turn of three, but not for five
                set(w, *one, "n", [7_751.0, 7_751.0, 7_751.0, 7_751.0, 3.0, 5.0, 0.0][i])
            }
        }
        let text = both("many", &mut a, &mut b, 1);
        let line = line_of(NEST, "for each bird in birds { score += bird.points }    // 1");
        assert_eq!(text, [format!("Nest.update stopped at line {line}: All loops of this tick together ran too long")]);
        let scores = Vec::from_iter(all.iter().map(|one| a.get(*one, "score").unwrap()));
        let many = 385.0 * 7_751.0;
        assert_eq!(scores, [many, many, many, many, 385.0 * 3.0, 0.0, 0.0].map(Value::Num));
        both("many", &mut a, &mut b, 2);
    }
}

/// A task that began before an edit goes on in the old code. It is counted in the same way.
#[test]
fn an_older_task_can_go_on_for_just_as_long() {
    let src = NEST.replace(
        "    on update {\n        if not ready {",
        "    task look(rounds: number) {
        wait 0.1s
        for each i in 1 to rounds {
            for each bird in birds { score += 1 }   // in a task
        }
        for each i in 1 to 100 { numbers.add(i) }
    }
    on update {
        if order == 9 { start look(n) }
        if not ready {",
    );
    let newer = src.replace("score += 1 }   // in a task", "score += 100 }   // in a task");
    for speed in [Speed::Edit, Speed::Play] {
        // 100 turns are for the numbers, so the last round of 129 does not fit any more
        for (n, fits) in [(7_750.0, true), (7_752.0, false)] {
            let ((mut a, one), (mut b, _)) = (nest(&src, speed, 1, false), nest(&src, speed, 1, true));
            for w in [&mut a, &mut b] {
                assert!(w.set_numbers_in(one[0], "numbers", &[]));
                set(w, one[0], "order", 9.0);
                set(w, one[0], "n", n);
                w.tick(&[]);
                set(w, one[0], "order", 0.0);
                w.reload(&newer).unwrap_or_else(|e| panic!("{}", e.message));
            }
            let mut text = vec![];
            for _ in 0..8 {
                text.extend(both("an older task", &mut a, &mut b, 1))
            }
            let line = line_of(&src, "// in a task");
            let (score, want) = match fits {
                true => (128.0 * n, vec![]),
                false => (
                    0.0,
                    vec![
                        format!("look stopped at line {line}: {LONG}"),
                        format!("look on nest stopped: an error at line {line}: {LONG}"),
                    ],
                ),
            };
            assert_eq!(text, want, "{n}");
            assert_eq!(a.get(one[0], "score"), Some(Value::Num(score)), "the old code counts by one");
            assert_eq!(a.list(one[0], "numbers").unwrap().len(), if fits { 100 } else { 0 });
        }
    }
}

/// Effects that are over stay in memory until somebody looks. That is nothing that a game could see.
#[test]
fn effects_that_are_over_do_not_count() {
    let src = "
object Runner {
    boost: Boost
    busy: Flag
    many = false
    order = 0
    n = 0
    score = 0
    numbers: list of number
    on update {
        // each one is weaker than the one before and lasts longer, so all of them stay until they are over
        if many { for each i in 1 to 500 { boost.add(\"speed\", 1000 - i, i * 0.016666667s) } }
        if many { for each h in all(Helper) { start h.help(self) } }
        many = false
        if order == 1 { for each i in 1 to n { score += boost.amount() } }
        if order == 2 { for each i in 1 to n { boost.add(\"speed\", 2, 1s) } }
        if order == 3 {
            boost.add(\"speed\", 2, 9s)
            boost.add(\"slow\", 0.5, 9s)
            boost.add(\"shoes\", 3, 9s)
            for each i in 1 to n { score += boost.amount() }        // three of them
        }
        if order == 4 { for each i in 1 to n { if not busy.is_on() { score += 1 } } }
        if order == 5 { start work() }
        if order == 6 {
            stop work
            score = boost.amount()          // without the one that work held
            score = numbers[0]              // but none of this has happened
        }
        if order == 7 { score = boost.amount() }
    }
    task work() {
        boost.hold(\"work\", 7)
        wait 9s
    }
}
object Helper {
    task help(who: Runner) {
        needs who
        who.busy.hold()
        who.boost.hold(\"help\", 2)
        wait 1s
    }
}";
    // each with somebody of its own, because whoever looks at effects also clears them up
    let orders = [
        (1, 1_000_000.0, 1_000_000.0, None), // nothing is active, so only turns count
        (1, 1_000_001.0, 0.0, Some("score += boost.amount() } }")),
        (4, 1_000_000.0, 1_000_000.0, None),
        (2, 500_001.0, 0.0, None), // 1 for the turn, and 1 for the effect that is replaced
        (2, 500_002.0, 0.0, Some("boost.add(\"speed\", 2, 1s) } }")),
        (3, 249_999.0, 3.0 * 249_999.0, None),
    ];
    for speed in [Speed::Edit, Speed::Play] {
        let make = |many: bool| {
            let mut w = world(src, speed);
            let all = Vec::from_iter((0..=orders.len()).map(|i| w.spawn("Runner", "one", i as u64).unwrap()));
            (0..300).for_each(|i| assert!(w.spawn("Helper", "", i).is_some()));
            for one in &all {
                assert!(w.set(*one, "many", Value::Bool(many)));
                (0..100).for_each(|_| assert!(w.tick(&[])));
            }
            (0..600).for_each(|_| assert!(w.tick(&[])));
            // the helpers of one runner end when the next one asks for them
            let ends = said(&mut w);
            assert!(ends.iter().all(|m| m.ends_with("stopped: it was started again")), "{:?}", ends.first());
            (w, all)
        };
        let ((mut a, all), (mut b, _)) = (make(false), make(true));
        for (one, (order, n, score, line)) in all.iter().copied().zip(orders) {
            let what = format!("{speed:?}, order {order}, {n} times");
            let text = do_it(&what, &mut a, &mut b, one, order, n);
            let want = line.map(|l| format!("Runner.update stopped at line {}: {LONG}", line_of(src, l)));
            assert_eq!(text, Vec::from_iter(want), "{what}");
            assert_eq!(a.get(one, "score"), Some(Value::Num(score)), "{what}");
        }
        // a task that a step has stopped goes on if that step fails, and so does what it held
        let one = all[orders.len()];
        do_it("work", &mut a, &mut b, one, 5, 0.0);
        let text = do_it("stop it and fail", &mut a, &mut b, one, 6, 0.0);
        assert!(text.len() == 1 && text[0].ends_with("There is no item 0 in this list. It is empty"), "{text:?}");
        do_it("look", &mut a, &mut b, one, 7, 0.0);
        assert_eq!(a.get(one, "score"), Some(Value::Num(7.0)));
    }
}

/// What a step changes is written down, in case that it fails, and there is a limit to it. It is about the fields of
/// objects. Whether a list had to get other memory on the way does not count.
#[test]
fn how_much_a_step_can_change_does_not_depend_on_memory() {
    let set_all =
        |to: &str, n: usize| (0..n).map(|i| format!("{}\n", to.replace('#', &i.to_string()))).collect::<String>();
    let src = format!(
        "
object Writer {{
    once = 0
    order = 0
    n = 0
    values: list of number
    more: list of number
    {}
    on update {{
        if once > 0 {{
            values.resize(once)
            more.resize(once)
            values.clear()
            more.clear()
            once = 0
        }}
        if order == 1 {{
            values.resize(870000)
            for each i in 0 to 869999 {{ {} }}
        }}
        if order >= 2 {{
            if order == 2 {{
                for each i in 1 to 9 {{
                    values.add(i)           // moves, if there is no room
                    more.add(i)
                }}
            }}
            for each i in 1 to 932067 {{ {} }}
            for each i in 1 to n {{ x0 = i }}   // a little more
        }}
    }}
}}",
        set_all("x# = 0", 12),
        set_all("values[i] = #", 13),
        set_all("x# = i", 12)
    );
    for speed in [Speed::Edit, Speed::Play] {
        let make = |once: f32| {
            let mut w = world(&src, speed);
            let one = w.spawn("Writer", "one", 1).unwrap();
            set(&mut w, one, "once", once);
            w.tick(&[]);
            assert!(said(&mut w).is_empty());
            (w, one)
        };
        let ((mut a, one), (mut b, _)) = (make(0.0), make(900_000.0));
        // 256 MB have room for 11,184,810 numbers, each with where it belongs. 12 times 932,067 are 6 less. In order 3 it
        // is the same without the lists, and it must not have more room because of what came before
        let line = line_of(&src, "// a little more");
        let why = format!("Writer.update stopped at line {line}: This changed too much at once and was stopped");
        let mut long = 0;
        for (order, n, fits) in [(2, 5.0, true), (2, 6.0, true), (3, 6.0, true), (3, 7.0, false), (2, 7.0, false)] {
            let text = do_it("fields", &mut a, &mut b, one, order, n);
            long += if order == 2 && fits { 9 } else { 0 };
            assert_eq!(a.list(one, "values").unwrap().len(), long, "{speed:?}, order {order}, {n}");
            // the same error is told once
            assert_eq!(
                text,
                if !fits && order == 3 { vec![why.clone()] } else { vec![] },
                "{speed:?}, order {order}, {n}"
            );
        }
        for w in [&mut a, &mut b] {
            assert!(w.set_numbers_in(one, "values", &[]))
        }
        // more than eleven million values in a list, which is not limited
        assert!(do_it("a list", &mut a, &mut b, one, 1, 0.0).is_empty());
        assert_eq!(a.list(one, "values").unwrap().len(), 870_000);
    }
}

/// So much is changed in lists that the runtime does not write down every value any more, but keeps whole lists. After
/// an error, everything has to be as if nothing had happened.
#[test]
fn a_step_that_has_changed_very_much_in_lists_is_undone_as_well() {
    let src = "
part Cell {
    heat = 0
    wall = false
    next: Grid?
    way: Direction
}
object Grid {
    order = 0
    n = 0
    cells: list of Cell
    some: list of number
    spots: list of Direction
    on update {
        if n > 0 {
            for each i in 1 to n { spots.add(vec(i, 0, 0)) }
            n = 0
        }
        if order >= 1 {
            some[3] = 1000
            cells[2].heat = 1000
            for each cell in cells {
                cell.heat += 1
                cell.wall = not cell.wall
                cell.next = self
                cell.way = vec(cell.heat, 1, 2)
            }
            for each i in 0 to some.count - 1 { some[i] = some[i] * 2 }
            for each i in 0 to spots.count - 1 { spots[i].y = i }
        }
        if order >= 2 {
            for each cell in cells { cell.heat = 0 - cell.heat }        // again, in the same lists
            some.add(5)
            some.remove(8)
            for each i in 0 to some.count - 1 { some[i] += 1 }
        }
        if order >= 3 {
            cells.add(Cell(heat: 7))                                    // and now in other memory
            for each cell in cells { cell.heat = 3 }
            cells.resize(5)
            cells.resize(50)
            spots.clear()
        }
        if order < 9 and order > 0 { some[some.count] = 1 }
    }
}";
    for speed in [Speed::Edit, Speed::Play] {
        let make = || {
            let mut w = world(src, speed);
            let one = w.spawn("Grid", "one", 1).unwrap();
            let numbers = Vec::from_iter((0..40_000).map(|i| i as f32 / 4.0));
            assert!(w.set_numbers_in(one, "cells.heat", &numbers) && w.set_numbers_in(one, "some", &numbers));
            assert!(w.set_numbers_in(one, "cells.way.z", &numbers));
            set(&mut w, one, "n", 30_000.0);
            w.tick(&[]);
            assert!(said(&mut w).is_empty());
            (w, one)
        };
        let ((mut a, one), (mut b, _)) = (make(), make());
        for order in [1.0, 2.0, 3.0] {
            set(&mut a, one, "order", order);
            assert!(a.tick(&[]) && b.tick(&[]));
            let text = said(&mut a);
            assert!(text.len() == 1 && text[0].contains("There is no item 40000 in this list"), "{text:?}");
            set(&mut a, one, "order", 0.0);
            assert_eq!(a.hash(), b.hash(), "{speed:?}, order {order}: as if nothing had happened");
            // it can be told again
            (0..70).for_each(|_| assert!(a.tick(&[]) && b.tick(&[])));
            assert_eq!(a.hash(), b.hash());
        }
        set(&mut a, one, "order", 9.0);
        a.tick(&[]);
        assert!(said(&mut a).is_empty(), "the same without the error");
        let (cells, some) = (a.numbers_in(one, "cells.heat").unwrap(), a.numbers_in(one, "some").unwrap());
        assert_eq!((cells.len(), cells[0], cells[49]), (50, 3.0, 0.0));
        assert_eq!((some.len(), some[3], some[15], some[16], some[39_999]), (40_000, 2001.0, 8.5, 9.5, 6.0));
        assert_eq!(a.list(one, "spots").unwrap().len(), 0);
    }
}

/// The specification says how long a list can be. One item more used to be written over others.
#[test]
fn a_list_does_not_grow_past_its_longest() {
    let src = "
part Pair {
    a = 1
    b = 2
}
object Collector {
    pairs: list of Pair
    n = 0
    on update {
        n += 1
        pairs.add(Pair(a: 5, b: 6))
    }
}";
    let (mut w, most) = (world(src, Speed::Edit), 16_777_216);
    let one = w.spawn("Collector", "one", 1).unwrap();
    assert!(w.set_numbers_in(one, "pairs.a", &vec![3.0; most - 1]));
    let look = |w: &World| {
        let (a, b) = (w.numbers_in(one, "pairs.a").unwrap(), w.numbers_in(one, "pairs.b").unwrap());
        (a.len(), a[0], a[a.len() - 1], b[0], b[b.len() - 1], w.get(one, "n").unwrap())
    };
    let one_time = Value::Num(1.0);
    w.tick(&[]);
    assert_eq!((said(&mut w).len(), look(&w)), (0, (most, 3.0, 5.0, 2.0, 6.0, one_time)));
    w.tick(&[]);
    assert_eq!(said(&mut w), ["Collector.update stopped at line 11: A list cannot be this long"]);
    assert_eq!(look(&w), (most, 3.0, 5.0, 2.0, 6.0, one_time));
}

/// Links to those who are gone do not count, so nobody may have to go past them again and again. Otherwise a step could
/// take very long without ever using up its turns.
#[test]
fn whoever_is_gone_costs_no_time_either() {
    let src = "
object Nest {
    birds: list of Bird
    numbers: list of number
    last: Bird?
    ready = false
    n = 0
    seen = 0
    fail = false
    on update {
        if not ready { for each bird in all(Bird) { birds.add(bird) } }
        ready = true
        if n > 0 and last {
            for each i in 1 to n {
                seen += birds.count
                for each bird in birds { seen += 1 }
                if birds.has(last) { seen += 1 }
            }
        }
        if fail { seen = numbers[0] }
    }
}
object Bird {
    stays = false
    on update { if not stays { destroy self } }
}";
    let mut w = world(src, Speed::Play);
    let nest = w.spawn("Nest", "one", 1).unwrap();
    let birds = Vec::from_iter((0..50_000).map(|i| w.spawn("Bird", "", i).unwrap()));
    for bird in [birds[7], birds[30_000]] {
        assert!(w.set(bird, "stays", Value::Bool(true)));
    }
    assert!(w.set(nest, "last", Value::Link(birds[30_000])));
    w.tick(&[]);
    assert_eq!(w.all("Bird").len(), 2);
    let from = std::time::Instant::now();
    // the list still has 50,000 links in its memory, and two of them lead to somebody
    for (fail, messages, seen) in [(true, 1, 0.0), (true, 0, 0.0), (false, 0, 1_500_000.0)] {
        set(&mut w, nest, "n", 300_000.0);
        assert!(w.set(nest, "fail", Value::Bool(fail)));
        w.tick(&[]);
        assert_eq!((said(&mut w).len(), w.get(nest, "seen")), (messages, Some(Value::Num(seen))));
    }
    println!("{:?} for three ticks", from.elapsed());
    assert!(from.elapsed().as_secs() < 20, "this takes a few milliseconds, or minutes if nobody clears up");
}
