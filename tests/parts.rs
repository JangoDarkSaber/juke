//! Lists of parts: plain data in rows, which a list owns. What they do is also compared with the simple model, in random
//! games in busy.rs.
use juke::{Link, Options, Speed, Value, World, check::check};

fn world(src: &str) -> World {
    World::new(src, Options::default()).unwrap_or_else(|e| panic!("line {}: {}", e.line, e.message))
}
fn run(w: &mut World, ticks: usize) {
    (0..ticks).for_each(|_| assert!(w.tick(&[])))
}
fn num(w: &World, who: Link, field: &str) -> f32 {
    let Some(Value::Num(v)) = w.get(who, field) else { panic!("{field}") };
    v
}
fn set(w: &mut World, who: Link, field: &str, v: f32) {
    assert!(w.set(who, field, Value::Num(v)), "{field}")
}
fn said(w: &mut World) -> Vec<String> {
    std::iter::from_fn(|| w.next_message()).map(|m| m.text).collect()
}

const SHOP: &str = "
part Offer {
    what = 0
    price = 3
    fresh = true
    shelf: Place
    buyer: Shop?
    function cost(some: number) { return price * some }
    function raise(by: number) {
        price += by
        fresh = is_cheap()
    }
    function is_cheap() { return self.price < 10 }
}
object Shop {
    order = 0
    n = 0
    out = 0
    offers: list of Offer
    amounts: list of number
    ways: list of Place
    on update {
        if order == 1 {
            offers.add(Offer(what: 7))
            offers.add(Offer(price: 5, shelf: vec(1m, 2m, 3m), buyer: self))
            offers.add(Offer())
        }
        if order == 2 {
            let first = offers[0]
            first.raise(4)                  // changes what is in the list, and not a copy
            offers[1].raise(20)
            offers[2] = offers[1]
            offers[1].shelf.y = 9m
            offers[2].what -= 1
            out = offers[0].cost(2) + offers[offers.count - 1].cost(1)
        }
        if order == 3 {
            for each o in offers {
                n += 1
                o.what = n
                if n == 1 { offers.add(Offer(what: 50)) }   // a newcomer waits for the next loop
                if n == 2 { offers.resize(2) }              // and nobody goes through what is gone
            }
        }
        if order == 4 { offers.clear() }
        if order == 5 { offers.resize(4) }
        if order == 6 { out = offers[n].price }
        if order == 7 {
            amounts.resize(3)
            amounts[1] = 5
            amounts[amounts[1] - 3] += amounts[1] * 2
            ways.resize(2)
            ways[1] = vec(1m, 2m, 3m)
            ways[1].z *= 2
            ways[0].x -= 1m
            out = (ways[1] - ways[0]).length() / 1m
        }
        order = 0
    }
}";
fn order(w: &mut World, who: Link, n: i32) {
    set(w, who, "order", n as f32);
    run(w, 1)
}
fn nums(w: &World, who: Link, field: &str) -> Vec<f32> {
    w.numbers_in(who, field).unwrap_or_else(|| panic!("{field}")).to_vec()
}

#[test]
fn a_list_keeps_whole_parts() {
    let mut w = world(SHOP);
    let s = w.spawn("Shop", "S", 0).unwrap();
    order(&mut w, s, 1);
    assert_eq!(nums(&w, s, "offers.what"), [7.0, 0.0, 0.0]);
    assert_eq!(nums(&w, s, "offers.price"), [3.0, 5.0, 3.0]);
    assert_eq!(nums(&w, s, "offers.shelf.y"), [0.0, 2.0, 0.0]);
    assert_eq!(w.list(s, "offers.fresh").unwrap(), [Value::Bool(true); 3]);
    assert_eq!(w.list(s, "offers.buyer").unwrap(), [Link(0), s, Link(0)].map(Value::Link));
    order(&mut w, s, 2);
    assert_eq!(nums(&w, s, "offers.price"), [7.0, 25.0, 25.0]);
    assert_eq!(w.list(s, "offers.fresh").unwrap(), [true, false, false].map(Value::Bool));
    assert_eq!(nums(&w, s, "offers.shelf.y"), [0.0, 9.0, 2.0], "a copy is a copy");
    assert_eq!(nums(&w, s, "offers.what"), [7.0, 0.0, -1.0]);
    assert_eq!(w.list(s, "offers.buyer").unwrap(), [Link(0), s, s].map(Value::Link));
    assert_eq!(num(&w, s, "out"), 14.0 + 25.0);
    order(&mut w, s, 3);
    assert_eq!((nums(&w, s, "offers.what"), num(&w, s, "n")), (vec![1.0, 2.0], 2.0));
    order(&mut w, s, 5);
    assert_eq!(nums(&w, s, "offers.price"), [7.0, 25.0, 3.0, 3.0], "what is new begins like every other");
    assert_eq!(nums(&w, s, "offers.what"), [1.0, 2.0, 0.0, 0.0], "and not with what was there before");
    order(&mut w, s, 4);
    assert_eq!(nums(&w, s, "offers.price"), []);
    order(&mut w, s, 7);
    assert_eq!(nums(&w, s, "amounts"), [0.0, 5.0, 10.0]);
    assert_eq!(w.list(s, "ways").unwrap(), [[-1.0, 0.0, 0.0], [1.0, 2.0, 6.0]].map(Value::Vec));
    assert_eq!(num(&w, s, "out"), (4.0f32 + 4.0 + 36.0).sqrt());
    assert!(said(&mut w).is_empty());
}

/// Whoever asks for something that is not there gets a message that says what there is, and nothing has changed.
#[test]
fn asking_for_what_is_not_there_ends_the_step() {
    let src = "
part P { a = 1 }
object A {
    at = 0
    out = 0
    long = 0
    ps: list of P
    ns: list of number
    on update {
        out += 1
        ns.add(1)
        ps.add(P(a: 5))
        ns[0] = 9
        if long != 0 { ns.resize(long) }
        out = ps[at].a
        ps[at] = P(a: 7)
        ns[at] += 1
    }
}";
    for speed in [Speed::Edit, Speed::Play] {
        let there = "There is no item 3 in this list. It has 3, and the first one is 0";
        let whole = "An item is found by a whole number from 0 on";
        for (at, long, line, why) in [
            (3.0, 0.0, 15, there),
            (-1.0, 0.0, 15, whole),
            (0.5, 0.0, 15, whole),
            (f32::NAN, 0.0, 15, whole),
            (f32::INFINITY, 0.0, 15, whole),
            (16777216.0, 0.0, 15, whole),
            (0.0, -1.0, 14, "A list cannot be this long"),
            (0.0, 1.5, 14, "A list cannot be this long"),
            (0.0, 1e9, 14, "A list cannot be this long"),
            (2.0, 1.0, 17, "There is no item 2 in this list. It has 1, and the first one is 0"),
        ] {
            let mut w = World::new(src, Options { speed, ..Default::default() }).unwrap();
            let a = w.spawn("A", "a", 0).unwrap();
            run(&mut w, 2);
            let before = (nums(&w, a, "ns"), nums(&w, a, "ps.a"), num(&w, a, "out"));
            assert_eq!(before, (vec![10.0, 1.0], vec![7.0, 5.0], 7.0));
            set(&mut w, a, "at", at);
            set(&mut w, a, "long", long);
            run(&mut w, 1);
            assert_eq!(said(&mut w), [format!("A.update stopped at line {line}: {why}")], "{at} {long}");
            assert_eq!((nums(&w, a, "ns"), nums(&w, a, "ps.a"), num(&w, a, "out")), before, "{at} {long}");
        }
    }
    let mut w = world("object A {\n ns: list of number\n on update { ns[0] = 1 }\n}");
    w.spawn("A", "a", 0).unwrap();
    run(&mut w, 1);
    assert_eq!(said(&mut w), ["A.update stopped at line 3: There is no item 0 in this list. It is empty"]);
}
/// Every way to change a list of parts, with room to spare and without, each in a step that fails afterwards.
#[test]
fn a_failing_step_leaves_lists_of_parts_as_they_were() {
    let ways = [
        "ps.add(P(a: 9))",
        "for each i in 1 to 100 { ps.add(P(a: i)) }",
        "ps.clear()\n for each i in 1 to 100 { ps.add(P(a: i)) }",
        "ps.resize(1)\n ps.add(P(a: 9))\n ps[1].on = false\n ps.add(P())",
        "ps.resize(200)\n ps[2].a = 7\n ps.resize(2)\n ps.resize(50)",
        "ps[1] = P(who: self, a: 8)\n ps[1] = ps[2]\n ps[0].where = vec(1m, 1m, 1m)",
        "ps[2].a = 5\n ps.add(P())\n ps.add(P())\n ps.add(P())\n ps[2].a = 6\n ps[0].on = false",
        "for each p in ps { p.a = 0\n p.who = none }",
        "ps.clear()\n ps.resize(3)\n ps[2].a = 4\n ps.clear()\n ps.add(P())",
        "ns.resize(1)\n ns.add(4)\n ns[1] = 3\n ns.resize(77)\n ns.clear()\n ns.resize(2)",
    ];
    for way in ways {
        let src = format!(
            "
part P {{ a = 1
 on = true
 where: Place
 who: A? }}
object A {{
    order = 0
    zero = 0
    ps: list of P
    ns: list of number
    pause: Countdown
    on update {{
        if order == 1 {{
            for each i in 1 to 3 {{
                ps.add(P(a: i, who: self, where: vec(i * 1m, 0m, 0m)))
                ns.add(i)
            }}
        }}
        if order == 2 {{
            {way}
            pause.start(1s / zero)
        }}
    }}
}}"
        );
        let mut w = world(&src);
        let a = w.spawn("A", "a", 0).unwrap();
        order(&mut w, a, 1);
        let look = |w: &World| {
            let fields = ["ps.a", "ps.on", "ps.where.x", "ps.where.y", "ps.where.z", "ps.who", "ns"];
            (fields.map(|f| w.list(a, f).unwrap()), w.numbers_in(a, "ps.a").unwrap().to_vec())
        };
        let before = look(&w);
        assert_eq!(before.1, [1.0, 2.0, 3.0]);
        for _ in 0..3 {
            order(&mut w, a, 2);
            assert_eq!(look(&w), before, "{way}")
        }
        let why = "This duration is too long";
        assert!(matches!(&said(&mut w)[..], [one] if one.ends_with(why)), "{way}, and it is told once")
    }
}

/// An edit can give the parts in a list new fields, and take some away. What is in the list stays.
#[test]
fn parts_in_a_list_can_change_while_the_game_runs() {
    let game = |part: &str, more: &str| {
        format!(
            "part P {{ {part} }}\nobject A {{\n n = 0\n ps: list of P\n on update {{\n if n == 0 {{ ps.resize(3)\n ps[1].a = 5 }}\n n += 1\n {more}\n }}\n task hold() {{\n for each i in 1 to 9 {{ wait 1s\n ps[0].a += 1 }}\n }}\n}}"
        )
    };
    let mut w = world(&game("a = 1\n on = true", ""));
    let a = w.spawn("A", "a", 0).unwrap();
    run(&mut w, 2);
    w.reload(&game("big: A?\n b = 7\n on = false\n a = 4", "ps[2].b += 1\n ps[2].big = self")).unwrap();
    assert_eq!((nums(&w, a, "ps.a"), nums(&w, a, "ps.b")), (vec![1.0, 5.0, 1.0], vec![7.0; 3]));
    assert_eq!(w.list(a, "ps.on").unwrap(), [Value::Bool(true); 3], "whoever is there keeps what it has");
    run(&mut w, 1);
    assert_eq!(nums(&w, a, "ps.b"), [7.0, 7.0, 8.0]);
    assert_eq!(w.list(a, "ps.big").unwrap(), [Link(0), Link(0), a].map(Value::Link));
    // taken away, and back with its first value
    w.reload(&game("a = 4", "")).unwrap();
    assert_eq!((nums(&w, a, "ps.a"), w.numbers_in(a, "ps.b")), (vec![1.0, 5.0, 1.0], None));
    w.reload(&game("a = 4\n b = 2", "ps.add(P(b: 3))")).unwrap();
    run(&mut w, 1);
    assert_eq!((nums(&w, a, "ps.a"), nums(&w, a, "ps.b")), (vec![1.0, 5.0, 1.0, 4.0], vec![2.0, 2.0, 2.0, 3.0]));
    // the same field with another meaning
    let e = w.reload(&game("a = 4\n b = 2m", "")).unwrap_err();
    assert_eq!(e.message, "A.ps: b changed from a plain number to a distance, which needs a migration");
    // a task that is in the middle of its work knows the old rows
    w.reload(&game("a = 4\n b = 2", "if n == 5 { start hold() }")).unwrap();
    run(&mut w, 1);
    assert_eq!(w.live_tasks(), 1);
    let e = w.reload(&game("a = 4\n b = 2\n c = 3", "")).unwrap_err();
    assert_eq!(e.message, "A.ps is still used by \"hold\", which is running on a. Save again when it finishes");
    w.reload(&game("a = 4\n b = 9", "")).expect("other first values do no harm");
    run(&mut w, 61);
    assert_eq!(nums(&w, a, "ps.a")[0], 2.0, "and the task goes on");
    // an edited world is as good as a new one with the same in it
    assert_eq!(nums(&w, a, "ps.b"), [2.0, 2.0, 2.0, 3.0]);
}

/// The hash covers what is in the list, and the world outside can read and fill it.
#[test]
fn the_world_outside_reads_and_fills_lists() {
    let mut w = world(SHOP);
    let s = w.spawn("Shop", "S", 0).unwrap();
    assert!(w.set_numbers_in(s, "offers.price", &[1.0, 2.0, 3.0, 4.0]));
    assert_eq!((nums(&w, s, "offers.price"), nums(&w, s, "offers.what")), (vec![1.0, 2.0, 3.0, 4.0], vec![0.0; 4]));
    assert_eq!(w.list(s, "offers.fresh").unwrap(), [Value::Bool(true); 4]);
    let before = w.hash();
    assert!(w.set_numbers_in(s, "offers.what", &[0.0, 1.0, 0.0, 0.0]) && w.hash() != before);
    assert!(w.set_numbers_in(s, "offers.what", &[0.0; 4]) && w.hash() == before);
    assert!(w.set_numbers_in(s, "offers.shelf.z", &[1.0; 2]) && nums(&w, s, "offers.price") == [1.0, 2.0]);
    assert!(w.set_numbers_in(s, "amounts", &[4.0; 9]) && nums(&w, s, "amounts") == [4.0; 9]);
    assert!(w.set_numbers_in(s, "amounts", &[]) && nums(&w, s, "amounts").is_empty());
    for no in ["offers", "offers.fresh", "offers.buyer", "offers.nothing", "order", "nothing.at.all", "ways", ""] {
        assert!(!w.set_numbers_in(s, no, &[1.0]) && w.numbers_in(s, no).is_none(), "{no}")
    }
    let mut twin = world(SHOP);
    let s2 = twin.spawn("Shop", "S", 0).unwrap();
    for w in [&mut w, &mut twin] {
        let s = w.all("Shop")[0];
        w.set_numbers_in(s, "offers.price", &[8.0; 5]);
        w.set_numbers_in(s, "offers.what", &[0.0; 5]);
        w.set_numbers_in(s, "offers.shelf.z", &[0.0; 5]);
        order(w, s, 2);
    }
    assert_eq!((w.now(), s), (twin.now(), s2));
    assert_eq!(w.hash(), twin.hash(), "how much room there is makes no difference")
}

/// A link inside of a part in a list is a link like any other, and an item stays when the one it leads to goes.
#[test]
fn links_in_a_list_of_parts_can_become_empty() {
    let src = "
part Seat { who: Guest?
 number = 0 }
object Guest { age = 5 }
object Table {
    seats: list of Seat
    ages = 0
    on update {
        ages = 0
        for each seat in seats {
            let who = seat.who
            if who { ages += who.age } else { seat.number = -1 }
        }
    }
}";
    let mut w = world(src);
    let t = w.spawn("Table", "t", 0).unwrap();
    let guests: Vec<_> = (0..3).map(|i| w.spawn("Guest", "g", i).unwrap()).collect();
    assert!(w.set_numbers_in(t, "seats.number", &[1.0, 2.0, 3.0]));
    run(&mut w, 1);
    assert_eq!((num(&w, t, "ages"), nums(&w, t, "seats.number")), (0.0, vec![-1.0; 3]));
    let src = src.replace(
        "ages = 0\n        for",
        "ages = 0\n for each g in all(Guest) { seats.add(Seat(who: g, number: 7)) }\n        for",
    );
    w.reload(&src).unwrap();
    run(&mut w, 1);
    assert_eq!(num(&w, t, "ages"), 15.0);
    w.despawn(guests[1]);
    w.reload(src.replace("seats.add(Seat(who: g, number: 7))", "").as_str()).unwrap();
    run(&mut w, 1);
    assert_eq!((num(&w, t, "ages"), nums(&w, t, "seats.number")), (10.0, vec![-1.0, -1.0, -1.0, 7.0, -1.0, 7.0]));
}

#[test]
fn mistakes_with_lists_of_parts_are_found_before_the_game_runs() {
    let message = |part: &str, fields: &str, code: &str, task: &str| {
        let src = format!(
            "part P {{ a = 1\n on = true\n at: Place\n who: B?\n {part} }}\nobject B {{ hp = 1 }}\nobject A {{\n ps: list of P\n ns: list of number\n bs: list of B\n n = 0\n {fields}\n on update {{\n {code}\n }}\n task t() {{\n {task}\n }}\n}}"
        );
        match check(&src) {
            Ok(_) => String::new(),
            Err(e) => e.message,
        }
    };
    for (code, want) in [
        ("ps[0].b = 1", "a P has no b"),
        ("ps[0] = 3", "this needs a P, as in P(...), but this is a plain number"),
        ("ps.add(3)", "this needs a P, as in P(...), but this is a plain number"),
        ("ps.add(P(a: 1, a: 2))", "a is given twice"),
        ("ps.add(P(b: 2))", "P has no b"),
        ("ps.add(P(a: 1m))", "a needs a plain number, but this is a distance"),
        ("ps.add(P(who: self))", "who needs a B that may be missing, but this is an A"),
        ("ps.add(B(hp: 1))", "B is an object. Write make B(...) for a new one"),
        ("ps.add(Q(hp: 1))", "there is no part called Q"),
        ("ps.add()", "add takes 1 value, not 0"),
        (
            "ps.remove(1)",
            "a list of parts has no function called remove. Go through it with for each, or use [ ], add(...), resize(...), clear() and count",
        ),
        ("ps[0].who.hp = 1", "ps[...].who may be missing. Keep it with \"let\", and check that first"),
        ("if ps[0].who { ps[0].who.hp = 1 }", "ps[...].who may be missing. Keep it with \"let\", and check that first"),
        ("let p = P(a: 1)", "P(...) is for a list. Write it into add(...), or behind sprites[3] ="),
        (
            "let p = ps[0]\n p = P(a: 1)",
            "p stands for something in a list. Change its fields, or write to its place, as in sprites[3] =",
        ),
        ("ps[0] += P(a: 1)", "+= needs numbers, but ps[...] is a P"),
        ("ps[0].a = true", "ps[...].a needs a plain number, but this is yes or no"),
        ("n = ps[0]", "n needs a plain number, but this is a P"),
        ("ps[true].a = 1", "[ ] needs a plain number, but this is yes or no"),
        ("ps[1m].a = 1", "[ ] needs a plain number, but this is a distance"),
        ("ps = ps", "ps is a list. Go through it with for each, or use [ ], add(...), resize(...), clear() and count"),
        ("n[0] = 1", "only a list has items, but n is a plain number"),
        ("n = bs[0].hp", "bs loses whoever is gone, so nobody in it has a fixed place. Go through it with for each"),
        (
            "bs.resize(3)",
            "a list has no function called resize. Go through it with for each, or use add(...), remove(...), has(...), clear() and count",
        ),
        ("ns[0].x = 1", "a plain number has no x"),
        ("ps.resize(2m)", "resize needs a plain number, but this is a distance"),
        ("ps[0] == ps[1]", "this does nothing"),
        ("if ps[0] == ps[1] { }", "a part of a list cannot be compared as a whole. Compare the fields that count"),
        ("n = ps", "ps is a list. Go through it with for each, or use [ ], add(...), resize(...), clear() and count"),
        ("n = ps[0", "expected ], but found the end of the line"),
        ("for each p in ps { p.a = 1\n n += p.a\n if p.on { p.at.x += 1m } }", ""),
        ("for each p in ps { ps.add(p)\n ps[0] = p }", ""),
    ] {
        let got = message("", "", code, "wait 1s");
        assert_eq!(got, want, "{code}")
    }
    // what a list has lent is gone after a wait
    let lent = "a list has lent p, and time has passed. Look it up in the list again";
    for (task, want) in [
        ("let p = ps[0]\n p.a = 1\n wait 1s", ""),
        ("let p = ps[0]\n wait 1s\n p.a = 1", lent),
        ("let p = ps[0]\n if n == 1 { wait 1s }\n p.a = 1", lent),
        ("let p = ps[0]\n while true { p.a += 1\n wait 1s }", lent),
        ("let p = ps[0]\n for each i in 1 to 3 { p.a += 1\n wait 1s }", lent),
        ("while true { let p = ps[0]\n p.a += 1\n wait 1s }", ""),
    ] {
        assert_eq!(message("", "", "", task), want, "{task}")
    }
    for (part, want) in [
        ("tuning { x = 1 }", "P is kept in a list, so it cannot have tuning. Make x a field, or give it to the object"),
        ("task t() { wait 1s }", "P is kept in a list, so it cannot have tasks. Give t to the object"),
        ("on update { a = 1 }", "a part has no events of its own yet"),
        (
            "clock: Stopwatch",
            "P is kept in a list, so it can only hold numbers, places, yes or no, and links such as Bird?",
        ),
        (
            "more: list of number",
            "P is kept in a list, so it can only hold numbers, places, yes or no, and links such as Bird?",
        ),
        ("function f() { a = 1m }", "a needs a plain number, but this is a distance"),
        ("function f() { return self }", "P is kept in a list, so there can be no link to it"),
        ("function f() { return a }\n function g() { a = f() + self.f() }", ""),
    ] {
        assert_eq!(message(part, "", "", "wait 1s"), want, "{part}")
    }
    for (fields, want) in [
        ("p: P?", ""),
        (
            "function f() { return ps[0] }",
            "a part of a list stays there, so it cannot be given back. Give back what is needed of it",
        ),
        ("function f(p: P) { n = p.a }", "a P is only kept in lists, so there can be no link to one"),
    ] {
        assert_eq!(message("", fields, "", "wait 1s"), want, "{fields}")
    }
}

/// The compiler asks many things only once for a whole loop: where a list is, where a field is, which numbers are whole.
/// All of these loops change exactly that on their way.
#[test]
fn a_loop_can_change_what_it_works_with() {
    let src = "
part P { a = 1
 function twice() { return a * 2 }
 function pass(b: Boss) { b.ps.add(P(a: a + 1))
 return a } }
object Boss {
    is_first = false
    ns: list of number
    ps: list of P
    out = 0
    n = 0
    m = 0
    test = 0
    function change() { ns[1] = 10 }
    function pick(i: number, other: number) {
        if i == 1 { i = 2 }
        for each j in 0 to 0 { other = 1 }
        return ns[i] + ns[other]
    }
    function more() {
        make Boss
        m += 1
    }
    function gather() {
        ps.add(P(a: ps.count))
        return ps[ps.count - 1].twice()
    }
    on update {
        if not is_first { return }
        out = 0
        ns.clear()
        for each i in 1 to 3 { ns.add(i) }
        ps.clear()
        ps.add(P(a: 7))
        BODY
    }
}";
    for (at, (body, want)) in [
        // a loop over a list of numbers goes through what was in it when it began
        ("for each x in ns { ns[1] = 10\n out += x }", 6.0),
        ("for each x in ns { change()\n out += x }", 6.0),
        ("for each x in ns { ns.remove(x)\n out += x }", 6.0),
        ("for each x in ns { ns.add(x)\n ns.add(x)\n ns.add(x)\n out = out * 10 + x }", 123.0),
        ("for each x in ns { ns.clear()\n ns.resize(50)\n out += x }", 6.0),
        ("for each x in ns { for each b in all(Boss) { b.ns[2] = 0 }\n out += x }", 6.0),
        // and others see every change at once
        ("for each i in 0 to 2 { ns[2] = 5\n out = out * 10 + ns[i] }", 125.0),
        ("for each i in 0 to 60 { ps.add(P(a: i))\n out += ps[ps.count - 1].a }", 1830.0),
        ("for each i in 0 to 60 { out += gather() }", 3782.0),
        ("for each i in 0 to 3 { ps.resize(i + 1)\n ps[i].a = i\n out += ps[0].a + ps[i].twice() }", 12.0),
        ("for each p in ps { p.a = 3\n ps[0].a += 1\n out = p.a }", 4.0),
        (
            "for each i in 1 to 40 { for each p in ps { p.a += 1 }\n if i < 30 { ps.add(P(a: 0)) } }\n for each p in ps { out += p.a }",
            7.0 + 40.0 + 725.0,
        ),
        ("for each b in all(Boss) { out += b.ps[0].pass(self) }\n out += ps.count", 9.0),
        // objects that are made move the fields of all others in memory
        ("n = 0\n for each i in 1 to 100 { make Boss\n n += 1 }\n out = n", 100.0),
        ("m = 0\n for each i in 1 to 100 { more() }\n out = m", 100.0),
        (
            "n = 0\n while n < 100 { let b = make Boss(n: n)\n n += 1\n if b.n != n - 1 { out = -1000 } }\n out += n",
            100.0,
        ),
        // whole numbers, and some that only look like it
        ("for each i in 0 to 2 { if i == 1 { i = 2 }\n out = out * 10 + ns[i] }", 133.0),
        ("for each x in ns { if x == 1 { x = 2 }\n out = out * 10 + ns[x - 1] }", 223.0),
        ("for each i in 0 to 2 { out = out * 10 + pick(i, 2) }", 355.0),
        ("for each i in 0 to 2 { let g = 1\n if i == 2 { g = 0 }\n out = out * 10 + ns[g] }", 221.0),
        ("for each i in 0 to 2 { let g = i\n g += 1\n g -= 1\n out = out * 10 + ns[g] }", 123.0),
        ("for each i in 1 to 1 { out = ns[i * 4097 * 4097 - 8392704 - 8392704] }", 1.0),
        ("for each i in -2 to 0 { out = out * 10 + ns[i + 2] }", 123.0),
        ("for each i in 0.5 to 2 { out = out * 10 + ns[i + 0.5] }", 23.0),
        ("for each i in 0 to 2 { for each j in 0 to i { out += ns[i - j] * ns[j] } }", 1.0 + 4.0 + 10.0),
    ]
    .into_iter()
    .enumerate()
    {
        let speed = if at % 2 == 0 { Speed::Edit } else { Speed::Play };
        let mut w = World::new(&src.replace("BODY", body), Options { speed, ..Default::default() })
            .unwrap_or_else(|e| panic!("{body}: {}", e.message));
        let b = w.spawn("Boss", "b", 0).unwrap();
        assert!(w.set(b, "is_first", Value::Bool(true)));
        for tick in 0..2 {
            run(&mut w, 1);
            assert_eq!(said(&mut w), [""; 0], "{body}");
            if tick == 0 || !body.contains("all(Boss)") {
                assert_eq!(num(&w, b, "out"), want, "{body}")
            }
        }
    }
}

/// A part is owned by the list that it is in, and an object by nobody: every list of objects only leads to them.
#[test]
fn a_list_owns_its_parts_and_only_leads_to_objects() {
    let src = "
part Coin { worth = 1 }
object Dog { age = 1 }
object Home {
    step = 0
    mine: list of Coin
    yours: list of Coin
    dogs: list of Dog
    same_dogs: list of Dog
    other: Home?
    seen = 0
    on update {
        step += 1
        if step == 1 {
            mine.add(Coin(worth: 5))
            yours.add(mine[0])              // a second coin
            mine[0].worth = 9
            for each dog in all(Dog) {
                dogs.add(dog)
                same_dogs.add(dog)          // the same dog
            }
            for each dog in dogs { dog.age += 10 }
        }
        if step == 2 {
            for each dog in same_dogs { if dog.age > 20 { destroy dog } }
            mine.clear()
        }
        seen = 0
        for each dog in same_dogs { seen += dog.age }
    }
}";
    let mut w = world(src);
    let (home, dogs) = (w.spawn("Home", "h", 0).unwrap(), [1.0, 20.0].map(|_| w.spawn("Dog", "d", 0).unwrap()));
    set(&mut w, dogs[1], "age", 20.0);
    run(&mut w, 1);
    assert_eq!((nums(&w, home, "mine.worth"), nums(&w, home, "yours.worth")), (vec![9.0], vec![5.0]), "two coins");
    assert_eq!((num(&w, dogs[0], "age"), num(&w, dogs[1], "age")), (11.0, 30.0), "one dog, whoever asks");
    assert_eq!(num(&w, home, "seen"), 41.0);
    run(&mut w, 2);
    // whoever is destroyed is gone from every list, and a list that lets go of a part destroys only its own
    assert_eq!((w.list(home, "dogs").unwrap().len(), w.list(home, "same_dogs").unwrap().len()), (1, 1));
    assert_eq!((nums(&w, home, "mine.worth"), nums(&w, home, "yours.worth")), (vec![], vec![5.0]));
    assert!(!w.exists(dogs[1]) && num(&w, home, "seen") == 11.0);
    // when the owner goes, its parts go with it, and the dogs stay
    w.despawn(home);
    assert!(w.exists(dogs[0]) && w.numbers_in(home, "yours.worth").is_none())
}

/// `let coin = coins[1]` is a name for that place in the list. It follows the list to other memory, it never leads to
/// memory that is gone, and it never brings back what was there before.
#[test]
fn a_borrowed_part_is_a_place_in_its_list() {
    let src = "
part Coin { worth = 1
    function twice() { return worth * 2 }
    function empty(home: Home) { home.coins.clear()
        return worth }
    function grow(home: Home) { home.coins.resize(500)
        return worth }
}
object Home {
    coins: list of Coin
    out = 0
    function wipe() { coins.clear() }
    on update {
        coins.clear()
        for each i in 1 to 3 { coins.add(Coin(worth: i * 10)) }
        let coin = coins[1]
        CODE
    }
}";
    let gone = |has: &str| Err(format!("There is no item 1 in this list. {has}"));
    let (one, none) = ("It has 1, and the first one is 0", "It is empty");
    for (at, (code, want)) in [
        // longer: it is still there, although the list has got other memory
        ("coins.resize(500)\n out = coin.worth", Ok(20.0)),
        ("coins.resize(500)\n coin.worth = 7\n out = coins[1].worth", Ok(7.0)),
        ("for each i in 1 to 200 { coins.add(coin) }\n out = coin.worth + coins[202].worth", Ok(40.0)),
        ("out = coin.grow(self)", Ok(20.0)),
        // shorter: it stays as long as its place is in the list
        ("coins.resize(2)\n out = coin.worth", Ok(20.0)),
        ("coins.resize(1)\n out = coin.worth", gone(one)),
        ("coins.resize(1)\n coin.worth = 5", gone(one)),
        ("coins.resize(1)\n coin.worth += 5", gone(one)),
        ("coins.resize(1)\n out = coin.twice()", gone(one)),
        ("coins.resize(1)\n coins.add(coin)", gone(one)),
        // emptied, here, in a function and by the part itself
        ("coins.clear()\n out = coin.worth", gone(none)),
        ("wipe()\n out = coin.worth", gone(none)),
        ("out = coin.empty(self)", gone(none)),
        // a place that is filled again has what is in it now, and nothing of what was
        ("coins.resize(1)\n coins.resize(3)\n out = coin.worth", Ok(1.0)),
        ("coins.clear()\n coins.add(Coin())\n coins.add(Coin(worth: 99))\n out = coin.worth", Ok(99.0)),
        // replaced
        ("coins[1] = Coin(worth: 77)\n out = coin.worth", Ok(77.0)),
        ("coins[1] = coins[2]\n out = coin.worth\n coins[2].worth = 0", Ok(30.0)),
        ("coins[1] = coin\n out = coin.worth", Ok(20.0)),
        // two names for one place
        ("let same = coin\n same.worth = 3\n out = coin.worth", Ok(3.0)),
        // the same in loops
        ("out = 0\n for each c in coins { coins.resize(400)\n out += c.worth }", Ok(60.0)),
        ("out = 0\n for each c in coins { coins.resize(1)\n out += c.worth }", Ok(10.0)),
        ("out = 0\n for each c in coins { coins.clear()\n out += 1 }", Ok(1.0)),
        ("for each c in coins { coins.resize(1)\n coins.clear()\n coins.resize(1)\n out = c.worth }", Ok(1.0)),
        ("for each c in coins { if c.worth == 20 { coins.resize(1)\n out = c.worth } }", gone(one)),
    ]
    .into_iter()
    .enumerate()
    {
        let speed = if at % 2 == 0 { Speed::Edit } else { Speed::Play };
        let mut w = World::new(&src.replace("CODE", code), Options { speed, ..Default::default() })
            .unwrap_or_else(|e| panic!("{code}: {}", e.message));
        let h = w.spawn("Home", "h", 0).unwrap();
        assert!(w.set_numbers_in(h, "coins.worth", &[4.0, 5.0]));
        run(&mut w, 1);
        let said = said(&mut w);
        match want {
            Ok(v) => assert_eq!((num(&w, h, "out"), &said[..]), (v, &[][..]), "{code}"),
            Err(why) => {
                assert!(matches!(&said[..], [one] if one.ends_with(&why)), "{code}: {said:?}");
                assert_eq!((nums(&w, h, "coins.worth"), num(&w, h, "out")), (vec![4.0, 5.0], 0.0), "{code}: put back")
            }
        }
    }
    // a name for a place cannot be given another part. The place can
    let refused = check(&src.replace("CODE", "coin = Coin()")).expect_err("refused").message;
    assert_eq!(
        refused,
        "coin stands for something in a list. Change its fields, or write to its place, as in sprites[3] ="
    );
}

/// Code of a part in a list is told where in the list it is. Whoever it calls is told that only if it is in the list too.
#[test]
fn a_part_in_a_list_calls_a_part_of_somebody_else() {
    let src = "part Life {
    hp = 9
    hits = 0
    function hurt(by: number) { hp -= by }
    function count() { hits += 1 }
    function left(of: number) { return of * hp }
}
part Bite {
    deep = 1
    who: Sheep?
    function sting() {
        let sheep = who
        if sheep {
            sheep.life.hurt(deep)
            sheep.life.count()
            sheep.rest(1)
            deep = sheep.life.left(2)
            self.grow(100)
            grow(1000)
        }
    }
    function grow(by: number) { deep += by }
}
object Sheep {
    tired = 0
    life: Life
    function rest(by: number) { tired += by }
}
object Wolf {
    prey: Sheep?
    bites: list of Bite
    on update {
        if bites.count == 0 {
            bites.add(Bite(deep: 2))
            bites.add(Bite(deep: 3, who: prey))
        }
        for each b in bites { b.sting() }
        bites[0].sting()
    }
}";
    for speed in [Speed::Edit, Speed::Play] {
        let mut w =
            World::new(src, Options { speed, ..Default::default() }).unwrap_or_else(|e| panic!("{}", e.message));
        let (sheep, wolf) = (w.spawn("Sheep", "", 0).unwrap(), w.spawn("Wolf", "", 0).unwrap());
        assert!(w.set(wolf, "prey", Value::Link(sheep)));
        run(&mut w, 1);
        // only the second bite has somebody: 9 - 3 are left, and twice that, and 1100
        assert_eq!(["life.hp", "life.hits", "tired"].map(|f| num(&w, sheep, f)), [6.0, 1.0, 1.0], "{speed:?}");
        assert_eq!(w.numbers_in(wolf, "bites.deep").unwrap(), [2.0, 1112.0]);
        assert_eq!(said(&mut w), [""; 0])
    }
}
