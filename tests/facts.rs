//! What the compiler is certain about, as compiler/facts.rs finds it.
//!
//! The first half says what the facts of small programs have to be, worked out by hand. The second half plays: the simple
//! model holds everything that it does against the facts, and compiled code goes the same way with facts and without.
#[path = "model/mod.rs"]
#[allow(dead_code)]
mod model;
use juke::ir::{ANY, Columns, Facts, Program};
use juke::{Options, Speed, Value, World, check::check, facts, shortcuts};
use model::pair::Pair;
use model::{Cell, Model};
use std::collections::BTreeSet;

fn program(src: &str) -> Program {
    check(src).unwrap_or_else(|e| {
        let line = src.lines().nth(e.at.line as usize - 1).unwrap_or_default();
        panic!("line {}: {}\n{line}", e.at.line, e.message)
    })
}
fn fun(p: &Program, name: &str) -> usize {
    p.funs.iter().position(|f| f.name == name).unwrap_or_else(|| panic!("there is no {name}"))
}
/// Fields by name, without the kind if it is this one. All three numbers of a place are one word, as in `at.xyz`.
fn names(p: &Program, kind: usize, all: &Columns) -> String {
    let one = |(k, c): &(usize, usize)| {
        let of = if *k == kind { String::new() } else { format!("{}.", p.kinds[*k].name) };
        if *c == ANY { format!("every {}", p.kinds[*k].name) } else { of + &p.kinds[*k].columns[*c].name }
    };
    let all: Vec<String> = all.iter().map(one).collect();
    all.join(" ").replace(".x ", ".x ").to_string()
}
/// The facts of a function in one line. What it reads is only what it does not change as well.
fn said(p: &Program, name: &str) -> String {
    let (i, f) = (fun(p, name), &p.funs[fun(p, name)]);
    let kind = f.kind.unwrap();
    let Facts { uses, changes, reaches, can_fail, undo, calls_itself, ends, alone, makes, reshapes, reads } = &f.facts;
    assert!(changes.is_subset(uses) && uses.is_subset(reaches) && reshapes.is_subset(changes), "{name}");
    // one number of a place is only this one, and a Body is only what is asked of it
    assert!(changes.is_subset(reads) && reads.is_subset(uses), "{name}");
    let mut out = vec![];
    let mut part = |what: &str, all: &Columns| {
        if !all.is_empty() {
            out.push(format!("{what} {}", names(p, kind, all)))
        }
    };
    part("reads", &uses.difference(changes).copied().collect());
    part("changes", changes);
    part("reshapes", reshapes);
    part("later", &reaches.difference(uses).copied().collect());
    if !makes.is_empty() {
        out.push(format!("makes {}", makes.iter().map(|k| &*p.kinds[*k].name).collect::<Vec<_>>().join(" ")))
    }
    for (is, what) in
        [(can_fail, "can fail"), (ends, "ends tasks"), (&!alone, "others"), (calls_itself, "calls itself")]
    {
        if *is {
            out.push(what.into())
        }
    }
    // a step that can fail puts back what it changes. What only other functions call says so by itself
    let is_step = p
        .kinds
        .iter()
        .any(|k| k.update == Some(i) || k.tasks.iter().any(|t| t.fun == i) || k.touches.iter().any(|t| t.1 == i));
    if *undo != (is_step && *can_fail) {
        out.push("put back".into())
    }
    out.join(", ")
}
const FIELD: &str = "
part Life { hp = 3
    function hurt() { hp -= 1 }
    function name() { return 7 }
    function drain() { hp -= 1\nreturn hp }
}
part Bite { deep = 1
    way: Direction
    function grow() { deep += 1 }
    function name() { return 7 }
}
object Sheep { wool = 3
    body: Body
    life: Life
    xs: list of number
}
object Wolf {
    tuning { speed = 2 }
    n = 0
    at: Place
    on = false
    prey: Sheep?
    mate: Wolf?
    goal: Life?
    clock: Stopwatch
    pause: Countdown
    pace: Boost
    glow: Flag
    xs: list of number
    spots: list of Place
    herd: list of Sheep
    bites: list of Bite
    life: Life
    body: Body
    input: Input
    on update { UPDATE }
    task work() { TASK }
}
object Boss { wolf: Wolf?
    task begin() { wait 0.05s\nif wolf { start wolf.work() } }
}
";
/// Plays this for a few ticks. There is somebody in every link and something in every list, so whatever the wolf does, it
/// really does, and the model holds it against the facts.
fn play_alone(p: Program, names: &mut BTreeSet<String>) {
    let mut m = Model::new(p, 60);
    let [wolf, mate] = ["wolf", "mate"].map(|n| m.spawn("Wolf", n));
    let [sheep, boss] = [("Sheep", "sheep"), ("Boss", "boss")].map(|(k, n)| m.spawn(k, n));
    let (kind, there) = (m.kind("Wolf"), [m.column(m.kind("Wolf"), "xs"), m.column(m.kind("Boss"), "wolf")]);
    let c = |m: &Model, name: &str| m.column(kind, name);
    let bite = vec![Cell::Num(1.0), Cell::Num(0.0), Cell::Num(0.0), Cell::Num(0.0)];
    let fields = [
        ("prey", Cell::Link(sheep)),
        ("mate", Cell::Link(mate)),
        ("goal", Cell::Link(sheep)),
        ("spots", Cell::Vecs(vec![[1.0; 3], [2.0; 3]])),
        ("herd", Cell::Links(vec![sheep])),
        ("bites", Cell::Parts(vec![bite.clone(), bite])),
    ];
    for (name, cell) in fields {
        let c = c(&m, name);
        m.obj_mut(wolf).cells[c] = cell
    }
    m.obj_mut(wolf).cells[there[0]] = Cell::Nums(vec![1.0, 2.0]);
    m.obj_mut(boss).cells[there[1]] = Cell::Link(wolf);
    m.begin_task(boss, "begin");
    for _ in 0..12 {
        m.tick()
    }
    names.append(&mut m.played.take().names)
}

/// Every statement and every question that the language has, one at a time: what its facts have to be, worked out by hand, and
/// whether they are true when it is played.
#[test]
fn what_each_statement_does() {
    let mut played = BTreeSet::new();
    let place = "body.place.x body.place.y body.place.z";
    let velocity = "body.velocity.x body.velocity.y body.velocity.z";
    let push = "body.push.x body.push.y body.push.z";
    let updates = [
        // fields
        ("n = 1", "changes n"),
        ("n = speed", "reads speed, changes n"),
        ("let x = n", "reads n"),
        ("on = not on", "changes on"),
        ("at = vec(1m, 0m, n * 1m)", "reads n, changes at.x at.y at.z"),
        ("let x = at.y", "reads at.x at.y at.z"),
        ("at.y = 2m", "reads at.x at.z, changes at.y"),
        ("at = lerp(at, -at * 2, 0.5) + vec(0m, 0m, 0m)", "changes at.x at.y at.z"),
        ("n = min(n, 1) - max(n, lerp(1, 2, 0.5)) / dt * 1s", "changes n"),
        ("let x = at\nn = -x.y / 1m", "reads at.x at.y at.z, changes n"),
        ("n = at.length() / 1m + at.normalized().x", "reads at.x at.y at.z, changes n"),
        ("on = n < 5 and not on or at.is_zero()", "reads n at.x at.y at.z, changes on"),
        ("life.hp = n", "reads n, changes life.hp"),
        // a body. Whoever asks for something in it uses the body, and that goes by its first column
        ("let x = body.radius", "reads body.velocity.x body.radius"),
        ("let x = body.place", &format!("reads body.velocity.x {place}")),
        ("body.gravity = 3m/s^2", "reads body.velocity.x, changes body.gravity body.moves"),
        ("body.velocity.y = 1m/s", "reads body.velocity.x body.velocity.z, changes body.velocity.y body.moves"),
        ("body.run(vec(1m/s, 0m/s, 0m/s))", &format!("changes {velocity} body.moves")),
        ("if input.jump.pressed { n = 1 }", "reads input.direction.x input.jump, changes n"),
        // clocks. A time that is written down cannot be too long
        ("clock.restart()", "changes clock"),
        ("clock.clear()", "changes clock"),
        ("if clock.within(1s) { n = 1 }", "reads clock, changes n"),
        ("pause.start(1s)", "changes pause"),
        ("pause.start(n * 1s)", "reads n, changes pause, can fail"),
        ("pause.start(1000000s)", "changes pause, can fail"),
        ("if pause.finished() { n = 1 }", "reads pause, changes n"),
        // effects belong to the runtime
        ("pace.add(\"a\", n, 1s)", "reads n, changes pace, others"),
        ("pace.add(\"a\", 1, n * 1s)", "reads n, changes pace, can fail, others"),
        ("n = pace.amount()", "reads pace, changes n, others"),
        ("if glow.is_on() { n = 1 }", "reads glow, changes n, others"),
        // the world outside sees in which order these come
        ("say(\"a\")", "others"),
        ("cue(\"a\")", "others"),
        // somebody else
        ("if prey { n = 1 }", "reads prey, changes n, others"),
        ("if prey == none { n = 1 }", "reads prey, changes n"),
        ("prey = none", "changes prey"),
        ("if mate { if mate == self { n = 1 } }", "reads mate, changes n, others"),
        ("if prey { n = prey.wool }", "reads Sheep.wool prey, changes n, can fail, others"),
        ("if prey { prey.wool = 1 }", "reads prey, changes Sheep.wool, can fail, others"),
        ("if prey { prey.life.hp = 1 }", "reads prey, changes Sheep.life.hp, can fail, others"),
        ("if mate { mate.n = n }", "reads mate, changes n, can fail, others"),
        // only the link to the sheep is left of this. It has always counted as something that can fail
        ("if prey { goal = prey.life }", "reads prey, changes goal, can fail, others"),
        ("goal = life", "changes goal"),
        ("if goal { goal.hurt() }", "reads goal, changes Sheep.life.hp life.hp, can fail, others"),
        // everyone
        ("n = all(Sheep).count", "reads every Sheep, changes n, others"),
        ("n = all(Life).count", "reads every Sheep every Wolf, changes n, others"),
        ("for each s in all(Sheep) { s.wool = 0 }", "reads every Sheep, changes Sheep.wool, can fail, others"),
        (
            "for each l in all(Life) { l.hp = 0 }",
            "reads every Sheep every Wolf, changes Sheep.life.hp life.hp, can fail, others",
        ),
        (
            "for each s in all(Sheep) { if s.wool > n { s.wool = 0 } }",
            "reads every Sheep n, changes Sheep.wool, can fail, others",
        ),
        // with a distance, the shortcuts ask something first that needs no root
        (
            "for each s in all(Sheep) { if (at - vec(s.wool, 0, 0) * 1m).length() < 1m { n = 1 } }",
            "reads Sheep.wool every Sheep at.x at.y at.z, changes n, can fail, others",
        ),
        ("destroy self", "can fail, others"),
        ("make Sheep", "reads every Sheep, makes Sheep, can fail, others"),
        (
            "make Sheep(wool: n) at at",
            "reads Sheep.wool Sheep.body.place.x Sheep.body.place.y Sheep.body.place.z every Sheep n at.x at.y at.z, makes Sheep, can fail, others",
        ),
        // loops can run too long
        ("for each i in 1 to 3 { n += i }", "changes n, can fail"),
        ("while n < 3 { n += 1 }", "changes n, can fail"),
        ("while life.drain() > 0 { n += 1 }", "changes n life.hp, can fail"),
        ("if on { n = 1 } else { at.y = 1m }", "reads at.x at.z on, changes n at.y"),
        (
            "while true { if n > 3 { break }\nn += 1\nif n > 2 { continue }\nat.x = 1m }",
            "reads at.y at.z, changes n at.x, can fail",
        ),
        // lists
        ("n = xs.count", "reads xs, changes n, others"),
        ("if xs.has(1) { n = 1 }", "reads xs, changes n, others"),
        ("xs.add(n)", "reads n, changes xs, reshapes xs, can fail, others"),
        ("xs.remove(n)", "reads n, changes xs, reshapes xs, others"),
        ("xs.clear()", "changes xs, reshapes xs, others"),
        ("xs.resize(3)", "changes xs, reshapes xs, can fail, others"),
        ("n = xs[0]", "reads xs, changes n, can fail, others"),
        ("xs[0] = n", "reads n, changes xs, can fail, others"),
        ("xs[0] += 1", "changes xs, can fail, others"),
        ("for each x in xs { n += x }", "reads xs, changes n, can fail, others"),
        ("spots[0].y = 1m", "changes spots, can fail, others"),
        ("spots[0] = at", "reads at.x at.y at.z, changes spots, can fail, others"),
        ("for each s in herd { s.wool = 0 }", "reads every Sheep herd, changes Sheep.wool, can fail, others"),
        ("if prey { prey.xs.clear() }", "reads prey, changes Sheep.xs, reshapes Sheep.xs, can fail, others"),
        // parts in lists
        ("bites.add(Bite(deep: n))", "reads n, changes bites, reshapes bites, can fail, others"),
        ("bites[0] = Bite()", "changes bites, can fail, others"),
        ("bites[0].deep = n", "reads n, changes bites, can fail, others"),
        ("n = bites[0].way.x", "reads bites, changes n, can fail, others"),
        ("bites[0].grow()", "changes bites, can fail, others"),
        ("n = bites[0].name()", "reads bites, changes n, can fail, others"),
        ("for each b in bites { b.deep = 0 }", "changes bites, can fail, others"),
        ("bites.resize(2)", "changes bites, reshapes bites, can fail, others"),
        // calls
        ("life.hurt()", "changes life.hp"),
        ("n = life.name()", "changes n"),
        ("if prey { prey.life.hurt() }", "reads prey, changes Sheep.life.hp, can fail, others"),
        // tasks
        ("start work()", "later xs, can fail, ends tasks, others"),
        ("stop work", "can fail, ends tasks, others"),
        ("if mate { start mate.work() }", "reads mate, later xs, can fail, ends tasks, others"),
    ];
    for (code, want) in updates {
        // for whoever starts it, the task looks at one more field
        let p = program(&FIELD.replace("UPDATE", code).replace("TASK", "wait 1s\nif xs.has(1) { stop work }"));
        assert_eq!(said(&p, "Wolf.update"), want, "{code}");
        play_alone(p, &mut played);
        // the shortcuts write statements of their own
        let mut short = program(&FIELD.replace("UPDATE", code).replace("TASK", "wait 1s"));
        shortcuts::take(&mut short, 2);
        play_alone(short, &mut played)
    }
    let tasks = [
        ("wait 1s", ""),
        ("wait n * 1s", "reads n, can fail"),
        (
            "wait body.slide(at - at, 1s)",
            &format!("reads at.x at.y at.z body.velocity.x, changes {push} body.moves, can fail"),
        ),
        ("let sheep = prey\nneeds sheep\nwait 1s\nsheep.wool = 1", "reads prey, changes Sheep.wool, can fail, others"),
        ("glow.hold()\nwait 1s", "changes glow, others"),
        ("pace.hold(\"a\", n)\nwait 1s", "reads n, changes pace, others"),
    ];
    for (code, want) in tasks {
        let p = program(&FIELD.replace("UPDATE", "n = 1").replace("TASK", code));
        assert_eq!(said(&p, "Wolf.work"), want, "{code}");
        play_alone(p, &mut played)
    }
    // a function that does nothing at all, of a part and of a part in a list. The second one is told where it is
    let p = program(&FIELD.replace("UPDATE", "n = life.name() + bites[0].name()").replace("TASK", "wait 1s"));
    assert_eq!(["Wolf.life.name", "Wolf.bites[].name"].map(|f| said(&p, f)), ["put back", "others, put back"]);
    // whatever is new in the form belongs into one of the two lists, all by itself, so that a wrong answer cannot hide
    // behind something else that says the same
    let all = all_there_is();
    assert!(all.len() > 70, "{all:?}");
    let missing: Vec<_> = all.difference(&played).cloned().collect();
    assert!(missing.is_empty(), "nobody has played {missing:?} here, so nobody knows whether its facts are true")
}

#[test]
fn whoever_calls_somebody_does_what_that_one_does() {
    let src = |last: &str| {
        format!(
            "object Wolf {{ a = 0\nb = 0\nc = 0\nxs: list of number
    on update {{ first() }}
    function first() {{ second()\na = 1 }}
    function second() {{ b = third() }}
    function third() {{ {last}\nreturn a }}
    function nobody_calls_it() {{ c = 1 }}
    function looks_only() {{ return b }}
}}"
        )
    };
    let p = program(&src("c = 2"));
    for f in ["update", "first"] {
        assert_eq!(said(&p, &format!("Wolf.{f}")), "changes a b c")
    }
    assert_eq!(said(&p, "Wolf.second"), "reads a, changes b c");
    assert_eq!(said(&p, "Wolf.third"), "reads a, changes c");
    // one line far down, and everybody above can fail. What they change is put back, and only there
    let p = program(&src("c = xs[0]"));
    assert_eq!(said(&p, "Wolf.update"), "reads xs, changes a b c, can fail, others");
    assert_eq!(said(&p, "Wolf.first"), "reads xs, changes a b c, can fail, others, put back");
    assert_eq!(said(&p, "Wolf.second"), "reads a xs, changes b c, can fail, others, put back");
    assert_eq!(said(&p, "Wolf.third"), "reads a xs, changes c, can fail, others, put back");
    assert_eq!(said(&p, "Wolf.nobody_calls_it"), "changes c");
    assert_eq!(said(&p, "Wolf.looks_only"), "reads b");
    // and what a list goes through
    let p = program(&src("xs.add(1)"));
    assert_eq!(said(&p, "Wolf.first"), "changes a b xs, reshapes xs, can fail, others, put back");
}

#[test]
fn functions_that_call_themselves() {
    let p = program(
        "object Wolf { n = 0\nm = 0\nk = 0
    on update { alone(3)\neven(4) }
    function alone(x: number) { n += 1\nif x > 0 { alone(x - 1) } }
    function even(x: number) { m = 1\nif x > 0 { odd(x - 1) } }
    function odd(x: number) { k = 1\nif x > 0 { even(x - 1) } }
    function outside() { even(1) }
}",
    );
    assert_eq!(said(&p, "Wolf.alone"), "changes n, can fail, calls itself, put back");
    // each of them does what the other one does
    assert_eq!(said(&p, "Wolf.even"), "changes m k, can fail, calls itself, put back");
    assert_eq!(said(&p, "Wolf.odd"), "changes m k, can fail, calls itself, put back");
    assert_eq!(said(&p, "Wolf.outside"), "changes m k, can fail");
    assert_eq!(said(&p, "Wolf.update"), "changes n m k, can fail");
    // `third` calls itself as well, over the other two. The checker is done with `second` when it comes to that
    let p = program(
        "object Wolf { n = 0
    on update { first(3) }
    function first(x: number) { if x > 0 { second(x - 1)\nthird(x - 1) } }
    function second(x: number) { if x > 0 { first(x - 1) } }
    function third(x: number) { n = 1\nif x > 0 { second(x - 1) } }
}",
    );
    for name in ["first", "second", "third"] {
        assert_eq!(said(&p, &format!("Wolf.{name}")), "changes n, can fail, calls itself, put back")
    }
}

/// Every call of a function that calls itself is a turn, and only 64 of them can be inside of each other. So a step stops at
/// the same call in the model and compiled, whatever is known about the functions.
#[test]
fn such_calls_are_counted() {
    let src = "object Ant { spend = 0\nn = 0\ndeep = 0
    on update { for each turn in 1 to spend { }\nn = 0.5\neven(deep) }
    function even(k: number) { n += 1\nif k > 0 { odd(k - 1) } }
    function odd(k: number) { n += 1\nif k > 0 { even(k - 1) } }
}";
    for (facts, shortcuts, speed) in ways() {
        let mut g = Pair { model: Model::new(program(src), 60), world: world(src, facts, shortcuts, speed) };
        let (a, b) = (g.model.spawn("Ant", "a"), g.world.spawn("Ant", "a", 0).unwrap());
        let mut fine = vec![];
        for (spend, deep) in [(0, 63), (0, 64), (0, 70), (999_980, 19), (999_980, 20), (999_999, 0), (1_000_000, 0)] {
            for (field, v) in [("spend", spend as f32), ("deep", deep as f32)] {
                let c = g.model.column(0, field);
                g.model.obj_mut(a).cells[c] = Cell::Num(v);
                assert!(g.world.set(b, field, Value::Num(v)))
            }
            // longer than a second, so that the same error is told again
            for _ in 0..2 {
                g.model.tick();
                g.world.tick(&[]);
                let said = g.model.messages.first().cloned();
                g.compare().unwrap_or_else(|e| panic!("{spend} {deep}: {e}"));
                fine.push(said)
            }
        }
        let nested = |line| Some(format!("Ant.update stopped at line {line}: Too many nested calls"));
        let long = |line| Some(format!("Ant.update stopped at line {line}: This ran too long and was stopped"));
        let want = [None, nested(7), nested(7), None, long(7), None, long(7)];
        assert_eq!(fine, want.iter().flat_map(|w| [w.clone(), w.clone()]).collect::<Vec<_>>())
    }
}

/// A loop over a list makes a copy of it if its code could change that list, and the copy counts, one turn for every eight
/// items. Here a function could, and never does. So a compiler that has forgotten about it would let a step go on that has
/// to stop, and nobody would see it in the list.
#[test]
fn what_could_be_done_counts_even_if_it_never_is() {
    let src = |turns: u32| {
        format!(
            "object Ant {{ done = 0\nxs: list of number
    on update {{ done = 1\nfor each i in 1 to {turns} {{ }}\nfor each x in xs {{ change(x) }} }}
    function change(x: number) {{ if x < 0 {{ xs[7] = 42 }} }}
}}"
        )
    };
    // 999,991 turns, one for the copy, and eight for the items are exactly as many as there may be
    for (turns, done) in [(999_991, 1.0), (999_992, 0.0)] {
        for (facts, shortcuts, speed) in ways() {
            let model = Model::new(program(&src(turns)), 60);
            let mut g = Pair { model, world: world(&src(turns), facts, shortcuts, speed) };
            g.model.careful = !facts;
            let (a, b) = (g.model.spawn("Ant", "a"), g.world.spawn("Ant", "a", 0).unwrap());
            let xs = g.model.column(0, "xs");
            g.model.obj_mut(a).cells[xs] = Cell::Nums(vec![0.0; 8]);
            assert!(g.world.set_numbers_in(b, "xs", &[0.0; 8]));
            g.model.tick();
            g.world.tick(&[]);
            assert_eq!(g.world.get(b, "done"), Some(Value::Num(done)), "{turns} {facts} {speed:?}");
            g.compare().unwrap()
        }
    }
    // without that one fact, the C code makes no copy. The model notices before anybody has a turn
    let mut p = program(&src(1));
    let (change, xs) = (fun(&p, "Ant.change"), (0, 1));
    assert!(juke::c::write(&p, "").contains("w->rt->copy(w"));
    assert!(p.funs[change].facts.changes.remove(&xs));
    assert!(!juke::c::write(&p, "").contains("w->rt->copy(w"));
    let why = std::panic::catch_unwind(|| Model::new(p, 60)).err().expect("a wrong fact");
    let why = why.downcast_ref::<String>().unwrap();
    assert!(why.contains("wrong facts") && why.contains("Ant.update"), "{why}")
}

/// Two names can stand for the same object. So facts are about a field of a kind, whoever has it.
#[test]
fn two_names_for_the_same_object() {
    let src = "object Ant { n = 1\nseen = 0\nother: Ant?\nxs: list of number
    on update {
        if other {
            other.n += 1
            seen = n
        }
        for each x in xs {
            grow(other)
            seen += x
        }
    }
    function grow(who: Ant?) { if who { who.xs.add(10) } }
}";
    let p = program(src);
    assert_eq!(said(&p, "Ant.grow"), "changes xs, reshapes xs, can fail, others, put back");
    assert_eq!(said(&p, "Ant.update"), "reads other, changes n seen xs, reshapes xs, can fail, others");
    // `other` is the ant itself. The loop goes through its list as it was at the beginning, although it gets longer
    for (facts, shortcuts, speed) in ways() {
        let mut w = world(src, facts, shortcuts, speed);
        let ant = w.spawn("Ant", "a", 0).unwrap();
        w.set(ant, "other", Value::Link(ant));
        assert!(w.set_numbers_in(ant, "xs", &[1.0, 2.0, 3.0]));
        w.tick(&[]);
        assert_eq!(w.get(ant, "n"), Some(Value::Num(2.0)));
        assert_eq!(w.get(ant, "seen"), Some(Value::Num(2.0 + 6.0)));
        assert_eq!(w.numbers_in(ant, "xs").unwrap(), [1.0, 2.0, 3.0, 10.0, 10.0, 10.0])
    }
    // the same if an item is written over, in a list that has got its memory in this very step
    let src = "object Ant { seen = 0\nother: Ant?\nxs: list of number
    on update {
        xs.clear()\nxs.add(1)\nxs.add(2)\nxs.add(3)
        for each x in xs { change(other)\nseen += x }
    }
    function change(who: Ant?) { if who { who.xs[2] = 100 } }
}";
    for (facts, shortcuts, speed) in ways() {
        let mut w = world(src, facts, shortcuts, speed);
        let ant = w.spawn("Ant", "a", 0).unwrap();
        w.set(ant, "other", Value::Link(ant));
        w.tick(&[]);
        assert_eq!(w.get(ant, "seen"), Some(Value::Num(6.0)));
        assert_eq!(w.numbers_in(ant, "xs").unwrap(), [1.0, 2.0, 100.0])
    }
    // and if it is so many items that the list has to move: where it was at the beginning says nothing any more
    let src = "object Ant { seen = 0\nother: Ant?\nxs: list of number
    on update {
        xs.clear()\nfor each i in 1 to 4 { xs.add(1) }
        for each i in 0 to 3 { seen += xs[i]\ngrow(other) }
    }
    function grow(who: Ant?) { if who { for each i in 1 to 1000 { who.xs.add(0) }
        for each i in 0 to 3 { who.xs[i] = 7 } } }
}";
    for (facts, shortcuts, speed) in ways() {
        let mut w = world(src, facts, shortcuts, speed);
        let ant = w.spawn("Ant", "a", 0).unwrap();
        w.set(ant, "other", Value::Link(ant));
        w.tick(&[]);
        assert_eq!(w.get(ant, "seen"), Some(Value::Num(1.0 + 7.0 * 3.0)));
        assert_eq!(w.numbers_in(ant, "xs").unwrap().len(), 4004)
    }
}

/// A task that is running can start others, and an edit must not take away what those will need.
#[test]
fn what_a_task_will_need_later() {
    let src = "part Nest { eggs = 0\nold = 0
    task hatch() { wait 0.1s\neggs += 1 }
}
object Hen { a = 0\nb = 0\nc = 0\nnest: Nest\nchick: Chick?
    task first() { wait 0.1s\na = 1\nbegin() }
    function begin() { start second() }
    task second() { wait 0.1s\nb = 1\nstart nest.hatch()\nif chick { start chick.peep() } }
    task round() { wait 0.1s\nstart round() }
}
object Chick { voice = 0\nquiet = 0
    task peep() { voice = 1 }
}";
    let p = program(src);
    assert_eq!(said(&p, "Hen.nest.hatch"), "changes nest.eggs");
    assert_eq!(
        said(&p, "Hen.second"),
        "reads chick, changes b, later nest.eggs Chick.voice, can fail, ends tasks, others"
    );
    let begin = "later b nest.eggs chick Chick.voice, can fail, ends tasks, others, put back";
    assert_eq!(said(&p, "Hen.begin"), begin);
    let first = "changes a, later b nest.eggs chick Chick.voice, can fail, ends tasks, others";
    assert_eq!(said(&p, "Hen.first"), first);
    assert_eq!(said(&p, "Hen.round"), "can fail, ends tasks, others");
    // while the first one runs, only what none of them needs may go
    for (facts, shortcuts, speed) in ways() {
        let mut w = world(&src.replace("on update", ""), facts, shortcuts, speed);
        let starter = src.replace("object Hen {", "object Hen { on update { if a == 0 { a = 0.5\nstart first() } }\n");
        w.reload(&starter).unwrap();
        w.spawn("Hen", "h", 0).unwrap();
        w.spawn("Chick", "c", 0).unwrap();
        // somebody new starts nothing before the next tick, and a task that is started waits for one more
        (0..2).for_each(|_| assert!(w.tick(&[])));
        assert_eq!(w.live_tasks(), 1);
        for (field, code) in [("b = 0\n", "b = 1\n"), ("eggs = 0\n", "eggs += 1"), ("voice = 0\n", "voice = 1")] {
            let why = w.reload(&starter.replacen(field, "", 1).replace(code, "")).unwrap_err();
            let name = field.split(' ').next().unwrap();
            let owner = if name == "eggs" {
                "Hen.nest."
            } else if name == "b" {
                "Hen."
            } else {
                "Chick."
            };
            assert!(!why.code, "{}", why.message);
            assert_eq!(why.field, format!("{owner}{name}"));
            assert_eq!(why.task, "first");
            assert_eq!(why.owner, "h")
        }
        // without facts, everything counts as needed
        let less = starter.replacen("quiet = 0", "", 1).replacen("old = 0", "", 1);
        assert_eq!(w.reload(&less).is_ok(), facts, "{speed:?}");
        for _ in 0..60 {
            w.tick(&[]);
        }
        assert_eq!(w.live_tasks(), 0);
        w.reload(&starter.replacen("b = 0\n", "", 1).replace("b = 1\n", "")).unwrap()
    }
}

/// Somebody new can need more room, and then the fields of everyone of that kind move in memory. So a loop that makes
/// somebody of its own kind, itself or in a function, must not remember where a field was.
#[test]
fn whoever_is_made_can_move_everybody_else() {
    let src = "object Ant { n = 0\ndone = false
    on update {
        if all(Ant).count < 100 {
            for each i in 1 to 100 { more(i)\nn += 1 }
            for each i in 1 to 100 { let one = make Ant(done: true)\nn += one.n + 1 }
        }
    }
    function more(k: number) { if k > 0 { make Ant(n: k, done: true) } }
}";
    let p = program(src);
    assert_eq!(p.funs[fun(&p, "Ant.more")].facts.makes, BTreeSet::from([0]));
    for (facts, shortcuts, speed) in ways() {
        let mut w = world(src, facts, shortcuts, speed);
        w.spawn("Ant", "a", 0).unwrap();
        w.tick(&[]);
        let n: Vec<f32> = [200.0].into_iter().chain((1..=100).map(|i| i as f32)).chain([0.0; 100]).collect();
        assert_eq!(w.numbers("Ant", "n").unwrap(), n)
    }
}

/// Whoever is destroyed leaves when the step is over. So an update that destroys somebody needs a step for every object.
#[test]
fn whoever_is_destroyed_has_no_more_turns() {
    let src = "object Ant { turns = 0\nnext: Ant?
    on update {
        turns += 1
        if next { end(next) }
    }
    function end(who: Ant) { destroy who }
}";
    let p = program(src);
    assert_eq!(said(&p, "Ant.end"), "can fail, others, put back");
    assert_eq!(said(&p, "Ant.update"), "reads next, changes turns, can fail, others");
    for (facts, shortcuts, speed) in ways() {
        let mut w = world(src, facts, shortcuts, speed);
        let all: Vec<_> = ["a", "b", "c"].map(|n| w.spawn("Ant", n, 0).unwrap()).to_vec();
        w.set(all[0], "next", Value::Link(all[1]));
        w.set(all[1], "next", Value::Link(all[2]));
        w.tick(&[]);
        // the first destroys the second, which then has no turn, so the third stays
        assert_eq!([0, 1, 2].map(|i| w.exists(all[i])), [true, false, true]);
        assert_eq!(w.numbers("Ant", "turns").unwrap(), [1.0, 1.0])
    }
}

/// An error in the last line, and nothing has happened: not here, not three functions further down, and not in somebody
/// else's fields under any name.
#[test]
fn a_step_that_fails_has_changed_nothing() {
    let src = "part Life { hp = 5
    function hurt(by: number) { hp -= by }
}
object Ant { n = 1\nat: Place\nother: Ant?\nlife: Life\nxs: list of number\nclock: Stopwatch\npause: Countdown\npace: Boost
    on update {
        deep(3)
        if other { other.n += 100\nother.life.hurt(3)\nother.xs.add(1) }
        for each a in all(Ant) { a.at.y += 1m }
        n = xs[7]
    }
    function deep(k: number) {
        n += 1
        clock.restart()
        pause.start(9s)
        pace.add(\"p\", 3, 9s)
        life.hurt(1)
        xs.add(n)
        xs[0] = 50
        if k > 0 { deep(k - 1) }
    }
    function not_from_there() { n = 5 }
}";
    let p = program(src);
    let all = "changes n life.hp xs clock pause pace, reshapes xs, can fail, others, calls itself, put back";
    assert_eq!(said(&p, "Ant.deep"), all);
    assert_eq!(said(&p, "Ant.life.hurt"), "changes life.hp, put back");
    assert_eq!(said(&p, "Ant.not_from_there"), "changes n");
    for (facts, shortcuts, speed) in ways() {
        let mut w = world(src, facts, shortcuts, speed);
        let (a, b) = (w.spawn("Ant", "a", 0).unwrap(), w.spawn("Ant", "b", 0).unwrap());
        // one ant looks at the other, and the other one at itself
        w.set(a, "other", Value::Link(b));
        w.set(b, "other", Value::Link(b));
        assert!(w.set_numbers_in(b, "xs", &[1.0, 2.0]));
        // the tick counts as well, so this is held against a world in which nobody does anything
        let quiet = src.replace("n = xs[7]", "").replace("deep(3)", "").replace("a.at.y += 1m", "");
        let quiet = quiet.replace("other.n += 100\nother.life.hurt(3)\nother.xs.add(1)", "");
        let mut still = world(&quiet, facts, shortcuts, speed);
        let (c, d) = (still.spawn("Ant", "a", 0).unwrap(), still.spawn("Ant", "b", 0).unwrap());
        still.set(c, "other", Value::Link(d));
        still.set(d, "other", Value::Link(d));
        assert!(still.set_numbers_in(d, "xs", &[1.0, 2.0]));
        for _ in 0..3 {
            w.tick(&[]);
            still.tick(&[]);
            assert!(w.next_message().is_none_or(|m| m.text.contains("There is no item 7")));
            for (x, y) in [(a, c), (b, d)] {
                for f in ["n", "life.hp", "at.y", "pace", "clock"] {
                    assert_eq!(w.get(x, f), still.get(y, f), "{f}")
                }
                assert_eq!(w.numbers_in(x, "xs"), still.numbers_in(y, "xs"))
            }
        }
    }
}

/// The same for a touch, and for what only a touch calls.
#[test]
fn a_touch_that_fails_has_changed_nothing() {
    let src = "object Ant { body: Body(radius: 1m)\nn = 1\nxs: list of number
    on touch(who: Bee) { change(who)\nn = xs[7] }
    function change(who: Bee) { n = 5\nwho.life.hurt() }
}
object Bee { body: Body(radius: 1m)\nlife: Life }
part Life { hp = 3
    function hurt() { hp = 0 }
}";
    let p = program(src);
    assert_eq!(said(&p, "Ant.change"), "changes n Bee.life.hp, can fail, others, put back");
    assert_eq!(said(&p, "Bee.life.hurt"), "changes life.hp, put back");
    for (facts, shortcuts, speed) in ways() {
        let mut w = world(src, facts, shortcuts, speed);
        let (ant, bee) = (w.spawn("Ant", "a", 0).unwrap(), w.spawn("Bee", "b", 0).unwrap());
        (0..2).for_each(|_| assert!(w.tick(&[])));
        let why = w.next_message().unwrap().text;
        assert!(why.starts_with("Ant.touch stopped") && why.contains("There is no item 7"), "{why}");
        assert_eq!([w.get(ant, "n"), w.get(bee, "life.hp")], [Some(Value::Num(1.0)), Some(Value::Num(3.0))])
    }
}

/// Everything that decides how compiled code looks: with facts and without, with shortcuts and without, and both speeds.
fn ways() -> Vec<(bool, bool, Speed)> {
    let two = [true, false];
    let all = two.iter().flat_map(|f| two.iter().map(|s| (*f, *s)));
    all.flat_map(|(f, s)| [Speed::Edit, Speed::Play].map(|speed| (f, s, speed))).collect()
}
fn world(src: &str, facts: bool, shortcuts: bool, speed: Speed) -> World {
    let how = Options { facts, shortcuts, speed, ..Default::default() };
    World::new(src, how).unwrap_or_else(|e| panic!("line {}: {}", e.line, e.message))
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
/// A game of many small functions that call each other every which way: over objects, over parts, over parts in lists, in
/// circles, and over tasks that start tasks. Each of them does one or two things. `k` goes down with every call, so it ends.
fn write_calls(r: &mut Rng) -> String {
    /// One line that does something, for a function of this thing.
    fn does(r: &mut Rng, thing: &str) -> String {
        let all: &[&str] = match thing {
            "Life" => &[
                "hp -= 1",
                "mark = hp",
                "if goal { goal.hp += 1 }",
                "if who { who.a += hp }",
                "mark = k",
                "say(\"g\")",
            ],
            "Cell" => &[
                "size += 1",
                "size = k",
                "way.y = size",
                "let W = who\nif W { W.b += size }",
                "let W = who\nif W { W.life.hp = 2 }",
            ],
            _ => &[
                "a += 1",
                "b = a",
                "a = k",
                "way.x += 1",
                "way = vec(a, b, 0)",
                "c = life.hp",
                "life.hp = b",
                "flag = not flag",
                "if xs.count < 5 { xs.add(k) }",
                "if xs.count > 3 { xs.clear() }",
                "xs.remove(k)",
                "xs[0] = k",
                "c = xs[0]",
                "xs.resize(2)",
                "if other { other.a += 1 }",
                "if other { c = other.life.hp }",
                "if near { near.b = a }",
                "if near { life.goal = near.life }",
                "if near { if near.xs.count < 5 { near.xs.add(1) } }",
                "if other { if friends.count < 5 { friends.add(other) } }",
                "friends.clear()",
                "c = friends.count",
                "say(\"f\")",
                "cue(\"f\")",
                "pause.start(1s)",
                "pause.start(k * 1000000s)",
                "clock.restart()",
                "clock.clear()",
                "if clock.within(1s) { a = 0 }",
                "if pause.finished() { b = 0 }",
                "pace.add(\"p\", 2, 0.1s)",
                "c = pace.amount()",
                "body.velocity.x = k * 1m/s",
                "body.gravity = 1m/s^2",
                "body.run(vec(1m/s, 0m/s, 0m/s))",
                "way = body.place / 1m",
                "if all(KIND).count < 6 { let m = make KIND(a: k) at body.place\nm.b = 1 }",
                "if all(OTHER).count < 6 { make OTHER(flag: true) }",
                "if all(OTHER).count > 4 { destroy self }",
                "if near { if all(KIND).count > 4 { destroy near } }",
                "for each e in all(OTHER) { e.b += 1 }",
                "for each l in all(Life) { l.mark = 1 }",
                "for each f in friends { f.a += 1 }",
                "for each x in xs { c += x }",
                "while c < 3 { c += 1 }",
                "for each i in 1 to 3 { c += i }",
                "if cells.count < 5 { cells.add(Cell(size: k)) }",
                "if cells.count < 5 { cells.add(Cell(who: ANT)) }",
                "if cells.count > 3 { cells.resize(1) }",
                "cells[0].size = k",
                "cells[0] = Cell(size: 3)",
                "for each q in cells { q.size += 1 }",
                "c = cells[0].way.y",
                "if other { life.who = ANT }",
                "stop t0",
                "stop life.s0",
                "if near { stop near.t1 }",
            ],
        };
        let other = if thing == "Ant" { "Bee" } else { "Ant" };
        // an Ant, whoever writes this
        let ant = if thing == "Ant" { "self" } else { "other" };
        let name = format!("w{}", r.0 % 10_000);
        r.pick(all).replace("KIND", thing).replace("OTHER", other).replace("ANT", ant).replace('W', &name)
    }
    /// One line that calls somebody or starts a task.
    fn calls(r: &mut Rng, thing: &str) -> String {
        let n = r.below(4);
        let all: &[&str] = match thing {
            "Life" => &[
                "gN(k - 1)",
                "gN(k - 1)",
                "if goal { goal.gN(k - 1) }",
                "if who { who.fN(k - 1) }",
                "start s0(k - 1)",
                "mark = v0(k - 1)",
            ],
            "Cell" => &["hN(k - 1)", "let W = who\nif W { W.fN(k - 1) }"],
            _ => &[
                "fN(k - 1)",
                "fN(k - 1)",
                "fN(k - 1)",
                "life.gN(k - 1)",
                "if other { other.fN(k - 1) }",
                "if near { near.life.gN(k - 1) }",
                "if near { near.fN(k - 1) }",
                "cells[0].hN(k - 1)",
                "for each q in cells { q.hN(k - 1) }",
                "for each x in xs { fN(k - 1) }",
                "for each e in all(OTHER) { e.fN(k - 1) }",
                "for each f in friends { f.life.gN(k - 1) }",
                "c = u0(k - 1) + life.v0(k - 1)",
                "start t0(k - 1)",
                "start t1(k - 1)",
                "if other { start other.t1(k - 1) }",
                "start life.s0(k - 1)",
            ],
        };
        let other = if thing == "Ant" { "Bee" } else { "Ant" };
        let name = format!("w{}", r.0 % 10_000);
        let line = r.pick(all).replace("OTHER", other).replace('N', &format!("{n}")).replace('W', &name);
        format!("if k > 0 {{ {line} }}")
    }
    fn body(r: &mut Rng, thing: &str) -> String {
        let mut out = vec![];
        for _ in 0..1 + r.below(2) {
            out.push(does(r, thing))
        }
        for _ in 0..r.below(3) {
            out.push(calls(r, thing))
        }
        if r.one_in(2) {
            out.reverse()
        }
        out.join("\n")
    }
    let mut out = "part Life { hp = 5\nmark = 0\ngoal: Life?\nwho: Ant?\n".to_string();
    for n in 0..4 {
        out += &format!("function g{n}(k: number) {{\n{}\n}}\n", body(r, "Life"))
    }
    out += &format!("function v0(k: number) {{\nif k <= 0 {{ return hp }}\n{}\nreturn mark\n}}\n", body(r, "Life"));
    out += &format!("task s0(k: number) {{\n{}\nwait 0.03s\n{}\n}}\n}}\n", body(r, "Life"), body(r, "Life"));
    out += "part Cell { size = 1\nway: Direction\nwho: Ant?\n";
    for n in 0..4 {
        out += &format!("function h{n}(k: number) {{\n{}\n}}\n", body(r, "Cell"))
    }
    out += "}\n";
    for (kind, other) in [("Ant", "Bee"), ("Bee", "Ant")] {
        out += &format!(
            "object {kind} {{\nbody: Body\nlife: Life\na = 1\nb = 2\nc = 0\nway: Direction\nflag = false\nother: {other}?\nnear: {kind}?\nxs: list of number\nfriends: list of {other}\ncells: list of Cell\nclock: Stopwatch\npause: Countdown\npace: Boost\nglow: Flag\n"
        );
        for n in 0..4 {
            out += &format!("function f{n}(k: number) {{\n{}\n}}\n", body(r, kind))
        }
        out += &format!("function u0(k: number) {{\nif k <= 0 {{ return a }}\n{}\nreturn b\n}}\n", body(r, kind));
        for n in 0..2 {
            let how = r.pick(&[
                "glow.hold()",
                "needs other",
                "a += 1",
                "pace.hold(\"h\", 2)",
                "wait body.slide(way * 0.1m, 0.04s)",
            ]);
            out += &format!("task t{n}(k: number) {{\n{how}\n{}\nwait 0.03s\n{}\n}}\n", body(r, kind), body(r, kind))
        }
        out += &format!("on touch(who: {other}) {{\nlet k = 2\nwho.a += 1\n{}\n}}\n", body(r, kind));
        out += &format!(
            "on update {{\nlet k = 3\nif not other {{ for each e in all({other}) {{ other = e }} }}\nif not near {{ for each e in all({kind}) {{ if e != self {{ near = e }} }} }}\nif xs.count < 1 {{ xs.add(1) }}\nif cells.count < 1 {{ cells.add(Cell()) }}\n{}\n{}\n}}\n}}\n",
            body(r, kind),
            calls(r, kind)
        )
    }
    out
}

/// Random calls, and in every tick the model holds all that it does against the facts, for the function itself and for
/// everybody who led to it. Compiled code goes the same way, with facts and without.
#[test]
fn what_really_happens_is_what_the_facts_say() {
    let number = |name: &str, usual: u64| std::env::var(name).ok().and_then(|n| n.parse().ok()).unwrap_or(usual);
    let (from, games) = (number("FROM", 0), number("GAMES", 40));
    let (mut held, mut circles, mut errors, mut ticks) = (0, 0, 0, 0);
    let mut names = BTreeSet::new();
    // the compiled runtime stays for as long as there is a world, so with this one it is only compiled once
    let _keep = world("object Nobody { n = 0 }", true, true, Speed::Edit);
    for seed in from..from + games {
        let mut r = Rng((seed + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let src = write_calls(&mut r);
        let mut p = program(&src);
        circles += p.funs.iter().filter(|f| f.facts.calls_itself).count();
        let speed = [Speed::Edit, Speed::Play, Speed::Check][seed as usize % 3];
        let (with_facts, with_shortcuts) = (seed % 4 != 1, seed % 5 != 2);
        if seed % 2 == 0 {
            shortcuts::take(&mut p, 4);
        }
        let mut g = Pair { model: Model::new(p, 60), world: world(&src, with_facts, with_shortcuts, speed) };
        g.model.careful = !with_facts;
        for i in 0..6 {
            let kind = ["Ant", "Bee"][i % 2];
            let (a, b) = (g.model.spawn(kind, "S"), g.world.spawn(kind, "S", 0).unwrap());
            // some touch each other from the beginning
            let c = g.model.column(g.model.kind(kind), "body.place.x");
            g.model.obj_mut(a).cells[c] = Cell::Num((i / 2) as f32 * 0.8);
            assert!(g.world.set(b, "body.place.x", Value::Num((i / 2) as f32 * 0.8)))
        }
        for t in 0..20 {
            g.model.tick();
            assert!(g.world.tick(&[]));
            ticks += 1;
            errors += g.model.messages.iter().filter(|m| m.contains(" stopped at line ")).count();
            if let Err(e) = g.compare() {
                let file = std::env::temp_dir().join("juke-facts.jk");
                let _ = std::fs::write(&file, &src);
                panic!("game {seed}, tick {t}, written to {}: {e}", file.display())
            }
        }
        held += g.model.claims.get();
        names.extend(g.model.played.take().names)
    }
    println!(
        "{ticks} ticks, {held} times something was held against the facts, {circles} functions in circles, {errors} errors"
    );
    assert!(games < 40 || held > 100_000 && circles > 100 && errors > 100, "{held} {circles} {errors}");
}

/// The same program, with the functions, tasks and events of every object and part in another order.
fn in_another_order(src: &str, r: &mut Rng) -> String {
    let (mut out, mut blocks, mut depth) = (String::new(), vec![], 0);
    for line in src.lines() {
        let before = depth;
        depth = depth + line.matches('{').count() - line.matches('}').count();
        let begins = before == 1 && ["function ", "task ", "on "].iter().any(|w| line.starts_with(w));
        if begins {
            blocks.push(String::new())
        }
        while depth == 0 && !blocks.is_empty() {
            let i = r.below(blocks.len());
            out += &blocks.swap_remove(i)
        }
        let to = if begins || before > 1 { blocks.last_mut().expect("a function") } else { &mut out };
        *to += &format!("{line}\n")
    }
    out
}
/// In which order the functions are written down makes no difference: the same is certain about each of them, and the game
/// goes the same way. Only the lines in messages differ.
#[test]
fn the_order_of_the_functions_decides_nothing() {
    let (mut moved, mut errors) = (0, 0);
    for seed in 0..60u64 {
        let mut r = Rng((seed + 1).wrapping_mul(0xa076_1d64_78bd_642f));
        let src = write_calls(&mut r);
        let other = in_another_order(&src, &mut r);
        let mut both = [src, other].map(|src| program(&src));
        let facts = |p: &Program| p.funs.iter().map(|f| (f.name.clone(), f.facts.clone())).collect::<Vec<_>>();
        let [a, b] = both.each_ref().map(facts);
        moved += (a.iter().map(|f| &f.0).ne(b.iter().map(|f| &f.0))) as u32;
        assert_eq!(a.len(), b.len());
        for (name, facts) in &a {
            let there = b.iter().find(|f| f.0 == *name).expect(name);
            assert!(*facts == there.1, "game {seed}, {name}: {facts:?} {:?}", there.1)
        }
        both.iter_mut().for_each(|p| _ = shortcuts::take(p, 4));
        let mut both = both.map(|p| Model::new(p, 60));
        for m in &mut both {
            for i in 0..6 {
                let id = m.spawn(["Ant", "Bee"][i % 2], "S");
                let c = m.column(m.kind(["Ant", "Bee"][i % 2]), "body.place.x");
                m.obj_mut(id).cells[c] = Cell::Num((i / 2) as f32 * 0.8)
            }
        }
        for t in 0..20 {
            let [a, b] = both.each_mut().map(|m| {
                m.tick();
                // a text is known by its number, and that depends on who says it first
                let cells = |o: &model::Obj| {
                    let cells = o.cells.iter().filter(|c| !matches!(c, Cell::Effects(_)));
                    format!("{} {} {cells:?}", o.id, o.kind, cells = cells.collect::<Vec<_>>())
                };
                let said = |m: &String| {
                    let (who, why) = m.split_once(" stopped at line ").unwrap_or((m, ""));
                    format!("{who} {}", why.trim_start_matches(|c: char| c.is_ascii_digit()))
                };
                errors += m.messages.len();
                (m.objects().iter().map(cells).collect::<Vec<_>>(), m.messages.iter().map(said).collect::<Vec<_>>())
            });
            assert_eq!(a, b, "game {seed}, tick {t}")
        }
    }
    assert!(moved > 50 && errors > 200, "{moved} {errors}")
}

/// Everything that the intermediate form has, by name, as it is written in ir.rs. So whatever is added there is in here too.
fn all_there_is() -> BTreeSet<String> {
    let form = include_str!("../compiler/ir.rs");
    let mut out = BTreeSet::new();
    for of in ["St", "Act", "Expr"] {
        let start = form.find(&format!("pub enum {of} {{\n")).expect("the enum");
        let body = &form[start..start + form[start..].find("\n}").expect("its end")];
        for line in body.lines().skip(1) {
            let name = line.strip_prefix("    ").filter(|l| l.starts_with(|c: char| c.is_ascii_uppercase()));
            let end = |n: &str| n.find(|c: char| !c.is_alphanumeric()).unwrap_or(n.len());
            out.extend(name.map(|n| format!("{of}::{}", &n[..end(n)])))
        }
    }
    out
}
/// A wrong fact is one that says too little. Every single one that is planted here is noticed.
#[test]
fn the_model_notices_wrong_facts() {
    let src = "part Life { hp = 5
    function hurt() { hp -= 1 }
}
object Ant { a = 0\nb = 0\nlate = 0\nxs: list of number\nother: Bee?\nlife: Life
    on update { let c = all(Bee).count\nif c > 0 { change()\nstart work() } }
    function change() { a = b\nlife.hurt()\nxs.add(1)\nif xs.count > 2 { xs[9] = 1 }\nfor each e in all(Bee) { e.life.hurt() }\nmake Bee\nround(1) }
    function round(k: number) { if k > 0 { round(k - 1) } }
    task work() { b += 1\nlate = b\nfor each e in all(Bee) { destroy e\nbreak } }
}
object Bee { life: Life }";
    let play = |plant: &dyn Fn(&mut Program)| -> Result<(), String> {
        let mut p = program(src);
        plant(&mut p);
        let quiet = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut m = Model::new(p, 60);
            m.spawn("Ant", "a");
            m.spawn("Bee", "b");
            (0..6).for_each(|_| m.tick())
        }));
        std::panic::set_hook(quiet);
        done.map_err(|e| e.downcast_ref::<String>().cloned().unwrap_or_default())
    };
    play(&|_| {}).unwrap();
    let mut planted = 0;
    let mut notice = |what: String, plant: &dyn Fn(&mut Program)| {
        let why = play(plant).expect_err(&what);
        assert!(why.contains("wrong facts"), "{what}: {why}");
        planted += 1
    };
    let p = program(src);
    for (i, f) in p.funs.iter().enumerate() {
        let Facts { uses, changes, reaches, can_fail, undo, calls_itself, ends, alone, makes, reshapes, reads } =
            &f.facts;
        for (k, c) in uses {
            // `xs.count` for one is read by whoever changes it
            notice(format!("{} does not use {k} {c}", f.name), &|p| _ = p.funs[i].facts.uses.remove(&(*k, *c)))
        }
        for (k, c) in reads.difference(changes) {
            notice(format!("{} does not read {k} {c}", f.name), &|p| _ = p.funs[i].facts.reads.remove(&(*k, *c)))
        }
        for (k, c) in changes {
            notice(format!("{} does not change {k} {c}", f.name), &|p| _ = p.funs[i].facts.changes.remove(&(*k, *c)))
        }
        for (k, c) in reaches {
            notice(format!("{} does not reach {k} {c}", f.name), &|p| _ = p.funs[i].facts.reaches.remove(&(*k, *c)))
        }
        for (k, c) in reshapes {
            notice(format!("{} does not reshape {k} {c}", f.name), &|p| _ = p.funs[i].facts.reshapes.remove(&(*k, *c)))
        }
        for k in makes {
            notice(format!("{} does not make {k}", f.name), &|p| _ = p.funs[i].facts.makes.remove(k))
        }
        if *can_fail && f.name != "Ant.round" {
            notice(format!("{} cannot fail", f.name), &|p| p.funs[i].facts.can_fail = false)
        }
        if *undo {
            notice(format!("{} is not put back", f.name), &|p| p.funs[i].facts.undo = false)
        }
        if *calls_itself {
            notice(format!("{} does not call itself", f.name), &|p| p.funs[i].facts.calls_itself = false)
        }
        if *ends {
            notice(format!("{} ends no task", f.name), &|p| p.funs[i].facts.ends = false)
        }
        if !alone {
            notice(format!("{} has nothing to do with others", f.name), &|p| p.funs[i].facts.alone = true)
        }
    }
    println!("{planted} wrong facts planted, and all of them noticed");
    assert!(planted > 40, "{planted}")
}

/// Somebody who knows nothing about a function takes it for one that does everything. No fact may ever say more than that.
#[test]
fn knowing_nothing_covers_everything() {
    for seed in 0..20u64 {
        let src = write_calls(&mut Rng((seed + 1).wrapping_mul(0xd1b5_4a32_d192_ed03)));
        let p = program(&src);
        let all = facts::anything(&p);
        for f in &p.funs {
            let one = &f.facts;
            for (a, b) in [
                (&one.uses, &all.uses),
                (&one.changes, &all.changes),
                (&one.reaches, &all.reaches),
                (&one.reshapes, &all.reshapes),
                (&one.reads, &all.reads),
            ] {
                assert!(a.is_subset(b), "{}", f.name)
            }
            assert!(one.makes.is_subset(&all.makes));
        }
        assert!(all.can_fail && all.undo && all.ends && !all.alone);
        let mut q = program(&src);
        facts::forget(&mut q);
        assert_eq!(q.id(), p.id(), "it still is the same program");
        for (f, g) in p.funs.iter().zip(&q.funs) {
            assert_eq!(g.facts, Facts { calls_itself: f.facts.calls_itself, ..all.clone() })
        }
    }
}
