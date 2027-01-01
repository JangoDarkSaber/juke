//! What is in the number of a program that uses libraries: everything in the game's own files, every object, and every part that one
//! of these names. Other parts of a library are checked, and nothing else in the game depends on them.
use juke::syntax::Error;
use juke::{Files, Value, World, check::check, ir};
use std::collections::{BTreeMap, BTreeSet};

mod divide;
mod rules;
mod shelf;
mod twins;
use divide::Rng;
use shelf::Shelf;
use twins::Both;

fn games(usual: u32) -> u32 {
    std::env::var("GAMES").map_or(usual, |n| n.parse().unwrap())
}
fn files(all: &[(&str, &str)]) -> Files {
    Files(all.iter().map(|(n, t)| (n.to_string(), t.to_string())).collect())
}
fn program(f: &Files) -> ir::Program {
    check(f).unwrap_or_else(|Error { file, at, message }| {
        let all: Vec<String> = f.0.iter().map(|(name, text)| format!("== {name}\n{text}")).collect();
        panic!("{file}:{}:{}: {message}\n{}", at.line, at.col, all.concat())
    })
}
/// The same files with something else in one of them.
fn with(f: &Files, file: &str, from: &str, to: &str) -> Files {
    let mut f = f.clone();
    let text = &mut f.0.iter_mut().find(|t| t.0 == file).unwrap_or_else(|| panic!("{file}")).1;
    assert!(text.contains(from), "{from} is not in {file}");
    *text = text.replacen(from, to, 1);
    f
}
/// Everything about a program that decides what becomes of it, without the lines that it comes from.
fn what_it_does(p: &ir::Program) -> String {
    let ir::Program { kinds, funs, texts, rows, vectors, names_parts, at_once, id, lines: _, names: _ } = p;
    let form = format!("{:?}", (kinds, funs, texts, rows, vectors, names_parts, at_once, id));
    let mut parts = form.split("line: ");
    let first = parts.next().unwrap().to_string();
    parts.fold(first, |out, p| out + "line" + p.trim_start_matches(|c: char| c.is_ascii_digit()))
}
const TOOLS: &str = "libraries/tools/main.jk";

/// Whoever somebody in the game names is in the game, and whoever they name, too. It does not matter where the name stands, or whether
/// that code is ever called.
#[test]
fn whoever_is_named_counts() {
    let game = |object: &str, part: &str, more: &str, tool: &str| {
        files(&[
            ("game.jk", "use library tools\nobject Game { box: Box }\n"),
            (
                TOOLS,
                &format!(
                    "object Smith {{\n    n = 0\n    body: Body(radius: 1m)\n{object}}}\npart Box {{\n    n = 0\n{part}}}\n{more}part Tool {{\n{tool}}}\npart Nail {{ n = 1 }}\n"
                ),
            ),
        ])
    };
    let id = |object: &str, part: &str, more: &str, tool: &str| program(&game(object, part, more, tool)).id;
    let plain = "    n = 1\n";
    let changes = [
        "    n = 2\n",
        "    n = 1\n    function f() { n += 1 }\n",
        "    tuning { m = 1 }\n    n = 1\n",
        "    n = 1\n    task t() { wait 1s }\n",
        "    n = 1\n    private m = 1\n",
    ];
    let nobody = id("", "", "", plain);
    let ways = [
        ("a part", "    f: Tool\n"),
        ("a part with tuning", "    f: Tool\n"),
        ("a link", "    f: Tool?\n"),
        ("a parameter", "    function f(x: Tool) { }\n"),
        ("the parameter of a task", "    task f(x: Tool) { wait 1s }\n"),
        ("all of them", "    function f() { n = all(Tool).count }\n"),
        ("a loop over all", "    function f() {\n        for each x in all(Tool) { x.n += 1 }\n    }\n"),
        (
            "what is given back",
            "    function f() {\n        for each x in all(Tool) { return x }\n        return none\n    }\n",
        ),
        (
            "deep in a task",
            "    task f() {\n        while n < 3 {\n            if n == 2 { n = all(Tool).count }\n            wait 1s\n        }\n    }\n",
        ),
        ("an event", "    on touch(x: Tool) { }\n"),
        ("a list", "    f: list of Tool\n"),
        ("a new one in a list", "    f: list of Tool\n    function g() { f.add(Tool(n: 2)) }\n"),
    ];
    for (what, way) in ways {
        // a part has no events. And a part in a list can only have numbers in it
        let sides = [(way, ""), ("", way)];
        for (object, part) in sides.into_iter().filter(|(_, part)| !part.contains("on touch")) {
            let named = id(object, part, "", plain);
            assert_ne!(named, nobody, "{what}");
            for tool in
                changes.iter().filter(|t| !way.contains("list of") || !t.contains("tuning") && !t.contains("task"))
            {
                assert_ne!(id(object, part, "", tool), named, "{what}: {tool}")
            }
            // and through somebody who is only named by somebody else
            let first = "part First {\n    a: Second?\n}\npart Second {\n    a: Third?\n}\npart Third {\n    n = 0\n    b: Tool?\n}\n";
            let (object, part) = (
                object.replace("Tool", "First").replace("(n: 2)", "()"),
                part.replace("Tool", "First").replace("(n: 2)", "()"),
            );
            let first = if way.contains(".n") || way.contains("x.n") {
                first.replace("part First {\n", "part First {\n    n = 0\n")
            } else {
                first.into()
            };
            let far = id(&object, &part, &first, plain);
            assert_ne!(far, id(&object, &part, &first, changes[0]), "{what}, far away")
        }
    }
    // without any of that, nothing about it counts: not what is in there, not whom it names, and not that it is there
    for tool in changes.iter().chain(&["    nail: Nail\n", "    smith: Smith?\n    all: list of Nail\n"]) {
        assert_eq!(id("", "", "", tool), nobody, "{tool}")
    }
    for more in [
        "part Tool2 { tool: Tool }\n",
        "part Tool2 {\n    tool: Tool\n    box: Box\n    function f() { make Smith }\n}\n",
    ] {
        assert_eq!(id("", "", more, plain), nobody)
    }
    // every object is in the game, because a host can make one, and so is whoever it names
    let hammer = id("", "", "object Hammer { n = 1 }\n", plain);
    assert_ne!(hammer, nobody);
    assert_ne!(
        id("", "", "private object Hammer { tool: Tool? }\n", plain),
        id("", "", "private object Hammer { tool: Tool? }\n", changes[0])
    );
    // in the game's own files, everything counts, as always
    let own = |more: &str| {
        program(&with(&game("", "", "", plain), "game.jk", "object Game", &format!("{more}object Game"))).id
    };
    assert_ne!(own("part Own { n = 1 }\n"), nobody);
    assert_ne!(own("part Own { n = 1 }\n"), own("part Own { n = 2 }\n"));
    assert_ne!(own("part Own { tool: Tool? }\n"), own("part Own { n = 1 }\n"));
    // and if a library is looked at by itself, these are its own files
    let alone = |tool: &str| {
        let mut f = game("", "", "", tool);
        f.0.remove(0);
        program(&f).id
    };
    assert_ne!(alone(plain), alone(changes[0]))
}

/// A name that two parts have gets a number for the number of the program, such as `Health 2`. It goes by those who count.
#[test]
fn nobody_else_takes_a_name_away() {
    let game = |uses: &str, more: &str| {
        files(&[
            ("game.jk", "use library tools\npart Health { n = 1 }\nobject Game {\n    a: Health\n    b: Box\n}\n"),
            (TOOLS, &format!("{uses}part Box {{ h: Health }}\n")),
            ("libraries/tools/health.jk", "part Health { n = 2 }\n"),
            ("libraries/tools/more.jk", &format!("part Lamp {{ n = 1 }}\n{more}")),
        ])
    };
    let plain = program(&game("use health\nuse more\n", ""));
    let called = |p: &ir::Program| p.names.all.iter().map(|n| n.called.0.to_string()).collect::<Vec<_>>();
    assert_eq!(called(&plain), ["Health", "Box", "Health 2", "Game", "Lamp"]);
    // the same name, and even the same in it, before the others and after them
    for more in ["private part Health { n = 2 }\n", "private part Health { n = 1 }\n"] {
        for uses in ["use health\nuse more\n", "use more\nuse health\n"] {
            let p = program(&game(uses, more));
            assert_eq!(called(&p), ["Health", "Box", "Health 2", "Game", "Lamp", "Health 3"], "{uses}");
            assert_eq!(what_it_does(&p), what_it_does(&plain))
        }
    }
}

/// Whoever counts does so as a whole. A function in there that nobody calls is a part of it, and a function of somebody who does not
/// count is not.
#[test]
fn somebody_counts_as_a_whole_or_not_at_all() {
    let f = files(&[
        ("game.jk", "use library tools\nobject Game { box: Box }\n"),
        (TOOLS, "part Box { n = 1 }\npart Lamp { n = 1 }\n"),
    ]);
    let function = " n = 1\n    function nobody_calls_this() { n += 1 }\n";
    let [box_, lamp] =
        ["Box", "Lamp"].map(|p| with(&f, TOOLS, &format!("part {p} {{ n = 1 }}"), &format!("part {p} {{{function}}}")));
    let ids = [&f, &box_, &lamp].map(|f| program(f).id);
    assert!(ids[0] != ids[1] && ids[0] == ids[2], "{ids:x?}");
    // and then something about that function
    let changed = |f: &Files| program(&with(f, TOOLS, "n += 1", "n += 2")).id;
    assert!(changed(&box_) != ids[1] && changed(&lamp) == ids[0]);

    // As a file of the game, all of it counts. So a file with parts that nobody names makes another program when it becomes a library,
    // and every other file does not
    for (text, same) in [("part Box { n = 1 }\n", true), ("part Box { n = 1 }\npart Lamp { n = 1 }\n", false)] {
        let as_file = files(&[("game.jk", "use tools\nobject Game { box: Box }\n"), ("tools.jk", text)]);
        let as_library = files(&[("game.jk", "use library tools\nobject Game { box: Box }\n"), (TOOLS, text)]);
        assert_eq!(program(&as_file).id == program(&as_library).id, same, "{text}")
    }
}

/// A line with `use` is no part. So it also counts in a file in which nobody else does: objects come into the game with it, and it can
/// change who acts first.
#[test]
fn a_line_with_use_counts_wherever_it_stands() {
    let game = |uses: &str| {
        files(&[
            ("game.jk", "use library tools\nuse library wood\nobject Game { box: Box }\n"),
            (TOOLS, "use lamps\npart Box { n = 1 }\n"),
            ("libraries/tools/lamps.jk", &format!("{uses}part Lamp {{ n = 1 }}\n")),
            ("libraries/wood/main.jk", "use library saws\npart Wood { n = 1 }\n"),
            ("libraries/saws/main.jk", "object Saw { n = 1 }\n"),
            ("libraries/iron/main.jk", "object Iron { n = 1 }\n"),
            ("libraries/chalk/main.jk", "part Chalk { n = 1 }\n"),
        ])
    };
    let kinds = |f: &Files| program(f).kinds.iter().map(|k| k.name.to_string()).collect::<Vec<_>>();
    let plain = game("");
    assert_eq!(kinds(&plain), ["Game", "Saw"]);
    for (uses, all) in [
        ("use library iron\n", &["Game", "Iron", "Saw"][..]),
        ("use library saws\nuse library iron\n", &["Game", "Saw", "Iron"]),
        ("use library iron\nuse library saws\n", &["Game", "Iron", "Saw"]),
    ] {
        assert_eq!(kinds(&game(uses)), all, "{uses}");
        assert_ne!(program(&game(uses)).id, program(&plain).id, "{uses}")
    }
    // and nobody notices it if only parts come in that nobody names, or somebody who is there already and stays in the same place
    for uses in ["use library chalk\n", "use library saws\n", "use library chalk\nuse library saws\n"] {
        assert_eq!(what_it_does(&program(&game(uses))), what_it_does(&program(&plain)), "{uses}")
    }
}

/// `Coin()` is a new part if a list keeps those, and otherwise the call of a function. For code that counts, only lists that count can
/// say so. Somebody else in the library cannot give it another meaning.
#[test]
fn a_call_stays_a_call() {
    let game = |more: &str| {
        files(&[
            ("game.jk", "use library tools\nobject Game {\n    purse: Purse\n    on update { purse.pay() }\n}\n"),
            (
                TOOLS,
                &format!(
                    "part Purse {{\n    n = 0\n    function Coin() {{ return 7 }}\n    function pay() {{ n = Coin() }}\n}}\n\
                     part Coin {{ worth = 5 }}\n{more}"
                ),
            ),
        ])
    };
    let bag = "part Bag {\n    coins: list of Coin\n    function fill() { coins.add(Coin()) }\n}\n";
    let [plain, more] = [game(""), game(bag)];
    assert_eq!(what_it_does(&program(&more)), what_it_does(&program(&plain)));
    let mut w = twins::world(&more);
    let it = w.spawn("Game", "", 0).unwrap();
    assert!(w.tick(&[]));
    assert_eq!(w.get(it, "purse.n"), Some(Value::Num(7.0)));
    // if somebody who counts keeps them, it is a new part there as well, and the message says so
    let both = with(&more, "game.jk", "    purse: Purse\n", "    purse: Purse\n    bag: Bag\n");
    let Err(e) = check(&both) else { panic!("a coin is no number") };
    assert_eq!((&*e.file, e.at.line), (TOOLS, 4), "{}", e.message)
}

/// A mistake is one wherever it stands, and the message is the same as for somebody whom the game reaches.
#[test]
fn what_nobody_reaches_is_checked_all_the_same() {
    let f = |tool: &str, box_: &str| {
        files(&[
            ("game.jk", "use library tools\nobject Game { box: Box }\n"),
            (TOOLS, &format!("use more\npart Box {{{box_}}}\n")),
            ("libraries/tools/more.jk", &format!("part Lamp {{ left = 1 }}\npart Tool {{\n    n = 1\n{tool}}}\n")),
        ])
    };
    for (code, why) in [
        ("    function f() { m = 1 }\n", "m is not defined"),
        ("    function f() { n = 1s }\n", "n needs a plain number, but this is a time"),
        ("    function f() { n += g() }\n", "there is no function called g"),
        ("    lamp: Lamb\n", "there is no type called Lamb"),
        ("    lamp: Lamp\n    function f() { lamp.right = 1 }\n", "a Lamp has no right"),
        (
            "    lamp: Lamp?\n    function f() { lamp.left = 1 }\n",
            "lamp may be missing. Check it first with \"if lamp\"",
        ),
        ("    tool: Tool\n", "Tool contains itself"),
        ("    n = 2\n", "n already means something in Tool"),
        ("    on update { }\n", "a part has no events of its own yet"),
        ("    function f() { n = }\n", "} does not belong here"),
        (
            "    box: Box\n",
            "Box is in libraries/tools/main.jk. Write \"use main\" at the top of this file to use it here",
        ),
    ] {
        let [alone, reached] = ["", " tool: Tool? "].map(|b| match check(&f(code, b)) {
            Err(e) => (e.file, e.at.line, e.message),
            Ok(_) => panic!("{code}"),
        });
        assert_eq!(alone, reached, "{code}");
        assert_eq!((&*alone.0, &*alone.2), ("libraries/tools/more.jk", why), "{code}")
    }
}

/// Parts that the game does not reach come and go, get other names, other contents and other places, in random games. Some of them have
/// the name of somebody who counts, and the same in them. Nothing of that is in the program: not in its number, and nowhere else.
#[test]
fn nobody_notices_who_is_not_reached() {
    let mut rng = Rng(0x6a09_e667_f3bc_c909);
    let (mut count, games): (BTreeMap<&str, u32>, _) = (BTreeMap::new(), games(150));
    let mut look_alike = 0;
    for _ in 0..games {
        let mut s = Shelf::new(&mut rng);
        let who = |s: &Shelf| -> BTreeSet<usize> {
            rules::reached(&s.files()).iter().map(|(file, name)| s.who(file, name)).collect()
        };
        let (first, reached) = (program(&s.files()), who(&s));
        for _ in 0..6 {
            let before = s.clone();
            let Some(what) = s.change_others(&reached, &mut rng) else {
                s = before;
                continue;
            };
            let f = s.files();
            let p = program(&f);
            assert_eq!(who(&s), reached, "{what}: {f:?}");
            assert_eq!(what_it_does(&p), what_it_does(&first), "{what}: {:?}\n{f:?}", before.files());
            *count.entry(what).or_default() += 1;
            let same = |i: usize, k: usize| (&s.all[i].name, s.all[i].n) == (&s.all[k].name, s.all[k].n);
            let others = (0..s.all.len()).filter(|i| s.is_there(*i) && !reached.contains(i));
            look_alike +=
                u32::from(others.into_iter().any(|i| reached.iter().any(|k| !s.all[*k].is_object && same(i, *k))))
        }
    }
    println!("{count:?}, {look_alike} with one that looks the same");
    assert!(
        count.len() == 5 && count.values().all(|n| *n > games / 20) && look_alike > games / 20,
        "{count:?} {look_alike}"
    )
}

/// Somebody in the game names a part, and then nobody does any more. So it counts, and then it does not.
#[test]
fn a_part_comes_into_the_game_and_goes_again() {
    let mut rng = Rng(0xbb67_ae85_84ca_a73b);
    let (mut count, games) = (0, games(300));
    for _ in 0..games {
        let s = Shelf::new(&mut rng);
        let who = |s: &Shelf| -> BTreeSet<usize> {
            rules::reached(&s.files()).iter().map(|(file, name)| s.who(file, name)).collect()
        };
        let (first, reached) = (program(&s.files()), who(&s));
        // whoever counts could name one of the others in a file that is used there already
        let others = (0..s.all.len()).filter(|i| s.is_there(*i) && !reached.contains(i));
        let knows =
            |f: usize, to: usize| s.can_see(f, to) && (s.all[to].file == f || s.uses(f).contains(&s.door(f, to)));
        let pairs =
            others.flat_map(|to| reached.iter().map(move |i| (*i, to))).filter(|(i, to)| knows(s.all[*i].file, *to));
        let all: Vec<_> = pairs.flat_map(|(i, to)| s.ways(i, to).into_iter().map(move |way| (i, way, to))).collect();
        if all.is_empty() {
            continue;
        }
        let (i, way, to) = all[rng.below(all.len())];
        let mut named = s.clone();
        named.all[i].names.push((way, to));
        if named.needs_another_name() {
            continue;
        }
        let (more, all) = (program(&named.files()), who(&named));
        assert!(all.is_superset(&reached) && all.contains(&to) && more.names.reached == all.len());
        assert_ne!(more.id, first.id);
        // it counts now with everything in there, and before it did not
        let [mut a, mut b] = [s.clone(), named.clone()];
        [&mut a, &mut b].into_iter().for_each(|s| s.all[to].n += 1);
        assert_eq!(program(&a.files()).id, first.id);
        assert_ne!(program(&b.files()).id, more.id);
        count += 1
    }
    assert!(count > games / 5, "{count}")
}

/// A game with tasks that wait, in its own file and in a library, which has one more part that nobody in the game names.
fn mill() -> Files {
    files(&[
        (
            "mill.jk",
            "use library wheels
object Mill {
    wheel: Wheel
    flour = 0
    on update {
        if flour == 0 {
            flour = 1
            start grind()
        }
    }
    task grind() {
        while true {
            wait 0.05s
            flour += wheel.turned
        }
    }
}
",
        ),
        (
            "libraries/wheels/main.jk",
            "use cogs
part Wheel {
    turned = 0
    cog: Cog
    task turn() {
        while true {
            wait 0.03s
            turned += cog.teeth
        }
    }
}
part Lamp {
    tuning { bright = 2 }
    left = 1
    function burn() { left -= 0.1 }
}
",
        ),
        (
            "libraries/wheels/cogs.jk",
            "use main
use bolts
part Cog { teeth = 3 }
object Wind {
    on update {
        for each wheel in all(Wheel) {
            if wheel.turned == 0 {
                wheel.turned = 1
                start wheel.turn()
            }
        }
    }
}
",
        ),
        ("libraries/wheels/bolts.jk", "part Bolt { n = 1 }\n"),
    ])
}
/// Something happens to parts that nobody in the game names while tasks wait, in the library and in the game. All of them go on, in
/// the new code, and nobody can tell the game from one that nobody has edited.
#[test]
fn what_runs_goes_on_if_something_else_changes() {
    let f = mill();
    let main = "libraries/wheels/main.jk";
    let lamp = "part Lamp {\n    tuning { bright = 2 }\n    left = 1\n    function burn() { left -= 0.1 }\n}\n";
    let cogs = |more: &str| with(&f, "libraries/wheels/cogs.jk", "part Cog", &format!("{more}part Cog"));
    let without = with(&f, main, lamp, "");
    let first = with(&without, main, "part Wheel", &format!("{lamp}part Wheel"));
    let there = |lamp: &str| with(&without, "libraries/wheels/cogs.jk", "part Cog", &format!("{lamp}part Cog"));
    for kinds in [&["Mill", "Wind"][..], &[]] {
        let mut both = Both::new(&f, kinds);
        assert_eq!(both.w.live_tasks(), if kinds.is_empty() { 0 } else { 2 });
        for (what, new) in [
            ("one more in front", with(&f, main, "part Wheel", "part Rope { n = 1 }\npart Wheel")),
            ("one more inside", cogs("part Rope { n = 1 }\n")),
            // the same name as somebody who counts, and the same in it
            (
                "two that look the same",
                with(
                    &f,
                    "libraries/wheels/bolts.jk",
                    "part Bolt",
                    "use cogs\nprivate part Cog { teeth = 3 }\nprivate part Wheel {\n    turned = 0\n    cog: Cog\n}\npart Bolt",
                ),
            ),
            ("other code", with(&f, main, "left -= 0.1", "left -= 0.2")),
            ("another tuning value", with(&f, main, "bright = 2", "bright = 3")),
            ("another name", with(&f, main, "part Lamp", "part Light")),
            (
                "a field that is somebody else",
                with(&f, main, "    left = 1\n", "    left = 1\n    wind: Wind?\n    wheel: Wheel\n"),
            ),
            ("first of all", first.clone()),
            ("in another file", there(lamp)),
            // nothing in the world was ever in there, so nobody has to know whether that is still the same one
            ("back in this file, and changed", with(&first, main, "left = 1", "left = 2")),
            ("in another file, and changed", there(&lamp.replace("left = 1", "left = 3"))),
            ("gone", without.clone()),
            ("back again", f.clone()),
            ("back again, and changed", with(&f, main, "left = 1", "left = 5")),
        ] {
            both.goes_on_in(&new);
            assert_eq!(program(&new).id, program(&f).id, "{what}")
        }
        both.goes_on_in(&f);
        // The same with somebody who counts is another program. What ran comes to its end in the old code
        let other = with(&f, "libraries/wheels/cogs.jk", "teeth = 3", "teeth = 4");
        both.both_take(&other);
        assert_ne!(program(&other).id, program(&f).id);
        assert_eq!(both.w.kept().versions, if kinds.is_empty() { 1 } else { 2 })
    }
}

/// A part comes into the game while it runs, and goes again. Everybody else keeps what they have, and the part begins anew each time.
#[test]
fn a_running_game_can_begin_to_use_a_part() {
    let f = mill();
    let lit = with(
        &with(&f, "mill.jk", "    flour = 0\n", "    flour = 0\n    lamp: Lamp\n"),
        "mill.jk",
        "            flour += wheel.turned\n",
        "            flour += wheel.turned\n            lamp.burn()\n",
    );
    let mut w = twins::world(&f);
    let (mill, _) = (w.spawn("Mill", "", 0).unwrap(), w.spawn("Wind", "", 0).unwrap());
    let run = |w: &mut World| (0..30).for_each(|_| assert!(w.tick(&[])));
    let num = |w: &World, field: &str| match w.get(mill, field) {
        Some(Value::Num(n)) => Some(n),
        _ => None,
    };
    run(&mut w);
    let (flour, turned) = (num(&w, "flour"), num(&w, "wheel.turned"));
    assert!(flour > Some(1.0) && turned > Some(1.0) && num(&w, "lamp.left").is_none());
    assert_ne!(program(&lit).id, program(&f).id);
    w.reload(&lit).unwrap();
    assert_eq!((num(&w, "flour"), num(&w, "wheel.turned"), num(&w, "lamp.left")), (flour, turned, Some(1.0)));
    assert!(w.set(mill, "lamp.left", Value::Num(7.0)));
    // whatever it is called now, it counts, so an edit that changes it is another program
    run(&mut w);
    assert_ne!(program(&with(&lit, "libraries/wheels/main.jk", "left -= 0.1", "left -= 0.2")).id, program(&lit).id);
    w.reload(&f).unwrap();
    assert!(num(&w, "lamp.left").is_none() && num(&w, "flour") > flour);
    run(&mut w);
    w.reload(&lit).unwrap();
    assert_eq!(num(&w, "lamp.left"), Some(1.0))
}

/// Whether a recording fits and who is who are two questions. A part that the game does not reach is not in the number, because it
/// does nothing. But somebody can be mixed up with it. So if somebody who counts moves, and there is a part of that name which does
/// not count, it is not certain who that is. This is meant to be so, and it is the same rule as without libraries.
#[test]
fn a_name_has_to_be_there_once_to_move() {
    let f = mill();
    let lamps = |more: &str| {
        let mut f = f.clone();
        f.0[0].1.insert_str(0, "use library lamps\n");
        f.0.push(("libraries/lamps/main.jk".into(), format!("part Oil {{ n = 1 }}\n{more}")));
        f
    };
    let moved = |f: &Files| {
        let text = |t: &String| t.replace("use library wheels", "use library gears");
        Files(f.0.iter().map(|(n, t)| (n.replace("/wheels/", "/gears/"), text(t))).collect())
    };
    for (more, is_certain) in
        [("", true), ("private part Cog { teeth = 9 }\n", false), ("private part Cog { teeth = 3 }\n", false)]
    {
        let f = lamps(more);
        assert_eq!(program(&f).id, program(&lamps("")).id);
        let mut both = Both::new(&f, &["Mill", "Wind"]);
        if is_certain {
            both.goes_on_in(&moved(&f));
            continue;
        }
        let why = both.w.reload(&moved(&f)).unwrap_err();
        let several = "names Cog. Several have had that name, so it is not certain that this is still the same one";
        assert!(!why.code && why.field == "Wheel" && why.message.ends_with(several), "{why:?}");
        both.go_on(12);
        // without the other one it is certain
        both.goes_on_in(&lamps(""));
        both.goes_on_in(&moved(&lamps("")))
    }
}

/// The same in random games. Each has one of everybody in it, and everybody has a task that waits.
#[test]
fn random_games_go_on_as_well() {
    let mut rng = Rng(0x3c6e_f372_fe94_f82b);
    let (mut count, games) = (0, games(8));
    for _ in 0..games {
        let mut s = Shelf::new(&mut rng);
        let f = s.files();
        let kinds: Vec<String> = program(&f).kinds.iter().map(|k| k.name.to_string()).collect();
        let reached = rules::reached(&f).iter().map(|(file, name)| s.who(file, name)).collect();
        let mut both = Both::new(&f, &kinds.iter().map(|k| &**k).collect::<Vec<_>>());
        for _ in 0..3 {
            let before = s.clone();
            if s.change_others(&reached, &mut rng).is_none() {
                s = before;
                continue;
            }
            both.goes_on_in(&s.files());
            count += 1
        }
    }
    assert!(count > games, "{count}")
}
