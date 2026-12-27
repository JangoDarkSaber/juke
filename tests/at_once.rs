//! What the compiler says to a C compiler, and what has to be true for that: that everybody of a kind can have a turn at once
//! (compiler/shortcuts.md), and that something stays where it is in memory for as long as a loop runs (compiler/facts.md).
//! With `Speed::Check`, such turns go from the last object to the first, so whoever is wrong about them ends up elsewhere.
#[path = "model/mod.rs"]
#[allow(dead_code)]
mod model;
use InTurn::*;
use juke::ir::{Facts, Program, St, Stmt};
use juke::shortcuts::{self, InTurn};
use juke::{Options, Speed, Value, World, check::check, facts};
use model::pair::Pair;
use model::{Cell, Model};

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
        assert_eq!((updates.len(), &*updates[0].function, updates[0].line), (1, "Wolf.update", 13), "{code}");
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
    worst = 0
    on update {
        speed.y -= 9.8m/s / 1s * dt
        at += speed * dt
        if at.y < 0m { at.y = -at.y\nspeed.y = -speed.y * 0.5 }
        heat = max(heat - dt / 1s, 0)
        if heat > 0.5 { lit = true } else { if lit and at.y > 1m { heat += 1\nlit = false } }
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
        assert_eq!(why, "wrong facts: the loop in line 14 can make a new Sheep, and they do not say so", "{code}")
    }
    for code in ["for each i in 1 to 2 { xs.add(1) }", "while xs.count < 3 { grow() }"] {
        play(code, &nothing).unwrap();
        play(code, &makes_nobody).unwrap();
        let why = play(code, &lists_stay).unwrap_err();
        assert_eq!(
            why, "wrong facts: the loop in line 14 can make Wolf.xs longer or shorter, and they do not say so",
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
