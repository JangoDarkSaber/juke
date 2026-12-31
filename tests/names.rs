//! Whom a name means in a game with several files: two of the same name, other names for them, what the host calls an object,
//! and what a running game does if any of that is edited.
use juke::syntax::Error;
use juke::{Files, Link, Options, Value, World, c, check::check, files::together, files::uses, identity, ir};
use std::collections::BTreeMap;

fn files(all: &[(&str, &str)]) -> Files {
    Files(all.iter().map(|(n, t)| (n.to_string(), t.to_string())).collect())
}
fn program(f: &Files) -> ir::Program {
    check(f).unwrap_or_else(|e| panic!("{e:?}\n{f:?}"))
}
fn wrong(f: &Files) -> String {
    let Error { file, at, message } = check(f).expect_err("this should not compile");
    format!("{file}:{}:{}: {message}", at.line, at.col)
}
/// The same files with something else in one of them.
fn with(f: &Files, file: &str, from: &str, to: &str) -> Files {
    let mut f = f.clone();
    let text = &mut f.0.iter_mut().find(|t| t.0 == file).unwrap_or_else(|| panic!("{file}")).1;
    assert!(text.contains(from), "{from} is not in {file}");
    *text = text.replace(from, to);
    f
}
/// The same files, and one has another name. Whoever uses it knows.
fn moved(f: &Files, from: &str, to: &str) -> Files {
    let mut f = f.clone();
    f.0.iter_mut().filter(|t| t.0 == from).for_each(|t| t.0 = to.into());
    let [from, to] = [from, to].map(|n| format!("use {}", n.strip_suffix(".jk").unwrap()));
    f.0.iter_mut().for_each(|t| t.1 = t.1.replace(&from, &to));
    f
}
fn world(f: &Files) -> World {
    World::new(f, Options::default()).unwrap_or_else(|e| panic!("{e:?}\n{f:?}"))
}
fn num(w: &World, who: Link, field: &str) -> f32 {
    let Some(Value::Num(v)) = w.get(who, field) else { panic!("{field}") };
    v
}

/// Two parts called Health and two objects called Door, and everybody who can name them does.
const MAIN: &str = "use combat
use crops with Health as PlantHealth
use town
use dungeon with Door as DungeonDoor

object Knight {
    health: Health
    way: Door?
    ways: list of Door
    steps = 0
    on update {
        if steps == 0 {
            steps = 1
            start walk()
        }
    }
    task walk() {
        while true {
            wait 0.05s
            steps += 1
            health.hurt(1)
        }
    }
}
object Pumpkin {
    health: PlantHealth
    friend: Health?
    spare: PlantHealth?
}
";
const COMBAT: &str = "part Health {
    left = 100
    function hurt(by: number) { left -= by }
}
";
const CROPS: &str = "part Health {
    left = 5
    wet = 0
}
";
const TOWN: &str = "object Door {
    opened = 0
    on update { opened += 1 }
}
";
const DUNGEON: &str = "use combat with Health as Strength
object Door {
    opened = 0
    locks: Strength
    on update { locks.hurt(2) }
}
";
fn farm() -> Files {
    files(&[("main.jk", MAIN), ("combat.jk", COMBAT), ("crops.jk", CROPS), ("town.jk", TOWN), ("dungeon.jk", DUNGEON)])
}
const KINDS: [&str; 4] = ["Knight", "Pumpkin", "Door", "DungeonDoor"];

/// Each file means its own, or the one that it has given a name. The host knows both doors, each by its own name.
#[test]
fn two_files_can_have_the_same_name_for_something() {
    let main = MAIN.replace(
        "    friend: Health?\n    spare: PlantHealth?\n",
        "    friend: Health?
    spare: PlantHealth?
    seen = 0
    on update {
        for each p in all(PlantHealth) { p.wet += 1 }
        for each h in all(Health) { h.hurt(10) }
        seen = all(Door).count * 10 + all(DungeonDoor).count
        if seen < 21 { make Door }
        if all(DungeonDoor).count < 1 { make DungeonDoor }
    }
",
    );
    let f = files(&[
        ("main.jk", &main),
        ("combat.jk", COMBAT),
        ("crops.jk", CROPS),
        ("town.jk", TOWN),
        ("dungeon.jk", DUNGEON),
    ]);
    let p = program(&f);
    assert_eq!(p.kinds.iter().map(|k| &*k.name).collect::<Vec<_>>(), ["Door", "DungeonDoor", "Knight", "Pumpkin"]);
    let mut w = world(&f);
    let [knight, pumpkin] = ["Knight", "Pumpkin"].map(|k| w.spawn(k, k, 0).unwrap());
    assert!(w.spawn("PlantHealth", "", 0).is_none() && w.spawn("TownDoor", "", 0).is_none());
    // the pumpkin makes a door of each kind first
    assert!(w.tick(&[]) && w.tick(&[]));
    let doors = ["Door", "DungeonDoor"].map(|k| w.all(k));
    assert_eq!(doors.each_ref().map(Vec::len), [2, 1]);
    // what the knight has can be hurt, and so can the dungeon's door. What the pumpkin has gets wet
    assert_eq!((num(&w, knight, "health.left"), num(&w, doors[1][0], "locks.left")), (80.0, 88.0));
    assert_eq!((num(&w, pumpkin, "health.wet"), num(&w, pumpkin, "health.left")), (2.0, 5.0));
    assert_eq!(num(&w, pumpkin, "seen"), 11.0);
    // a link to a town's door does not lead to one in the dungeon
    assert!(w.set(knight, "way", Value::Link(doors[0][0])));

    // the same game in one file, where everybody needs another name, gives the same C
    let own =
        |text: &str| text.lines().filter(|l| !l.starts_with("use ")).map(|l| format!("{l}\n")).collect::<String>();
    let crops = CROPS.replace("Health", "PlantHealth");
    let dungeon = own(DUNGEON).replace("Door", "DungeonDoor").replace("Strength", "Health");
    let one = COMBAT.to_string() + &crops + TOWN + &dungeon + &own(&main);
    let c = |f: &Files| {
        let p = program(f);
        let text = c::write(&p, "").replace(&format!("{:#x}", p.id), "its number");
        let is_place = |l: &str| l.starts_with("#line") || l.starts_with("static const VFile files[]");
        text.lines().filter(|l| !is_place(l)).map(|l| format!("{l}\n")).collect::<String>()
    };
    // `Health#3` is only for the compiler, and in C, a `#` would be written like this
    assert!(!c(&f).contains("\\043"));
    // but for the lines, and for what the runtime calls a type
    let lines = |c: String| c.replace("a PlantHealth", "a Health").replace("a DungeonDoor", "a Door");
    let (one, several) = (lines(c(&Files::from(&one))), c(&f));
    for (a, b) in one.lines().zip(several.lines()) {
        let numbers = |l: &str| l.chars().filter(|c| !c.is_ascii_digit()).collect::<String>();
        assert_eq!(numbers(a), numbers(b))
    }
    assert_eq!(one.lines().count(), several.lines().count())
}

/// What is in a file and the names that it gives come first. Then comes what is in the files that it uses. It does not matter
/// what others call somebody.
#[test]
fn every_file_has_its_own_names() {
    let left = |main: &str, more: &[(&str, &str)]| {
        let all =
            [&[("main.jk", main)], more, &[("a.jk", "part Health { left = 1 }"), ("b.jk", "part Health { left = 2 }")]];
        let mut w = world(&files(&all.concat()));
        let it = w.spawn("It", "It", 0).unwrap();
        assert!(w.tick(&[]));
        num(&w, it, "health.left")
    };
    let it = "object It { health: Health }";
    for (main, want) in [
        ("use a\nobject It { health: Health }", 1.0),
        ("use b\nuse a with Health as Other\nobject It { health: Health }", 2.0),
        ("use b\nuse a with Health as Other\nobject It { health: Other }", 1.0),
        // a name that this file gives comes before those from other files, and the same name is one as well
        ("use a with Health as Health\nuse b\nobject It { health: Health }", 1.0),
        ("use a\nuse b with Health as Health\nobject It { health: Health }", 2.0),
        // nobody has to say which one is meant if nobody means one of them
        ("use a\nuse b\npart Health { left = 3 }\nobject It { health: Health }", 3.0),
        ("use a with Health as Health2\nuse b with Health as Health3\nobject It { health: Health3 }", 2.0),
    ] {
        assert_eq!(left(main, &[]), want, "{main}")
    }
    // three files have three names for the same part, and hand it over to each other
    let hero = "use a with Health as Life\nuse helper\nobject Helped { }\npart Hero {\n own: Life\n function help(who: Life?) { if who { who.left += 10 } }\n}";
    let helper =
        "use a with Health as Vigor\npart Helper {\n function help(who: Vigor?) { if who { who.left += 100 } }\n}";
    let main = "use a\nuse hero\nuse helper\nobject It {\n health: Health\n other: Helper\n on update { other.help(health) }\n}";
    assert_eq!(left(main, &[("hero.jk", hero), ("helper.jk", helper)]), 101.0);
    // only the main file has names for the host
    let main = format!("use c\n{it}\nuse a");
    let c = "use d with Door as Gate\nobject C { gate: Gate? }";
    let f =
        files(&[("main.jk", &main), ("a.jk", "part Health { left = 1 }"), ("c.jk", c), ("d.jk", "object Door { }")]);
    assert_eq!(program(&f).kinds.iter().map(|k| &*k.name).collect::<String>(), "CItDoor");
}

/// `with` and `as` only mean something behind `use`, as little as `use` itself does anywhere else.
#[test]
fn with_and_as_stay_names() {
    let with = "part with { as = 3 }\npart as { with = 4 }\nobject use { }";
    let main = "use with with as as with, with as as, use as list
object Door {
    with: with
    as: as
    use: list?
    on update {
        with.with += as.as
    }
}
object Gate {
    n = 0
    on update {
        let use = 3
        with()
        as(use)
    }
    function with() { n += 1 }
    function as(use: number) { n += use }
}";
    let f = files(&[("main.jk", main), ("with.jk", with)]);
    let mut w = world(&f);
    let [door, gate] = ["Door", "Gate"].map(|k| w.spawn(k, k, 0).unwrap());
    assert!(w.tick(&[]) && w.next_message().is_none());
    assert_eq!((num(&w, door, "with.with"), num(&w, door, "as.as"), num(&w, gate, "n")), (7.0, 3.0, 4.0));
    assert_eq!(program(&f).kinds.iter().map(|k| &*k.name).collect::<Vec<_>>(), ["list", "Door", "Gate"]);
    // whoever has to find the files reads the same
    assert_eq!(uses(main), ["with.jk"]);
    for (line, want) in [
        ("use crops with Health as PlantHealth", "crops.jk"),
        ("  use more / crops with A as B, C as D // both", "more/crops.jk"),
        ("use crops with", "crops.jk"),
        ("use crops with Health as", "crops.jk"),
        ("use crops as Health", ""),
        ("use crops, wolf", ""),
        ("use.crops", ""),
        ("user crops", ""),
    ] {
        assert_eq!(uses(line).concat(), want, "{line}")
    }
}

/// Whoever reads the message knows who has the name, and what to write instead.
#[test]
fn every_collision_says_who_it_is_and_what_to_write() {
    let combat = "part Health { left = 100 }\nobject Door { }\n";
    let all = |main: &str| {
        files(&[
            ("main.jk", main),
            ("combat.jk", combat),
            ("more/crops.jk", "part Health { wet = 1 }\nobject Seed { }\n"),
            ("town.jk", "object Door { n = 0 }\n"),
            ("house.jk", "use town\nuse combat with Door as Gate\nobject House { gate: Gate?\n door: Door? }\n"),
        ])
    };
    let game = "object Game { on update { } }";
    for (main, message) in [
        // two files have it, and it is not clear which one is meant
        (
            "use combat\nuse more/crops\nobject Game {\n h: Health\n}",
            "main.jk:4:5: Health is in combat.jk and in more/crops.jk. Give one of them another name, as in \"use more/crops with Health as CropsHealth\". Then Health in this file means the one in combat.jk",
        ),
        (
            "use combat\nuse more/crops with Seed as Corn\nobject Game {\n on update { for each h in all(Health) { } }\n}",
            "main.jk:4:32: Health is in combat.jk and in more/crops.jk. Give one of them another name, as in \"use more/crops with Seed as Corn, Health as CropsHealth\". Then Health in this file means the one in combat.jk",
        ),
        // the same name for two
        (
            "use combat with Health as Life\nuse more/crops with Health as Life\nobject Game { h: Life }",
            "main.jk:2:31: Life is Health in combat.jk in this file, so Health in more/crops.jk needs another name here, such as CropsHealth. Then Life in this file means Health in combat.jk",
        ),
        (
            "use more/crops with Health as Life, Seed as Life\nobject Game { h: Life }",
            "main.jk:1:45: Life is Health in more/crops.jk in this file, so Seed in more/crops.jk needs another name here, such as CropsSeed. Then Life in this file means Health in more/crops.jk",
        ),
        // the name of somebody in this file
        (
            &format!("use combat with Health as Game\n{game}"),
            "main.jk:1:27: there is an object Game in this file, so Health in combat.jk needs another name here, such as CombatHealth",
        ),
        (
            &format!("use combat with Health as Bar\n{game}\npart Bar {{ }}"),
            "main.jk:1:27: there is a part Bar in this file, so Health in combat.jk needs another name here, such as CombatHealth",
        ),
        // names that Juke has already
        (
            &format!("use combat with Health as Body\n{game}"),
            "main.jk:1:27: Body is something that Juke brings with it, so Health in combat.jk needs another name here, such as CombatHealth",
        ),
        (
            &format!("use combat with Health as number\n{game}"),
            "main.jk:1:27: number is something that Juke brings with it, so Health in combat.jk needs another name here, such as CombatHealth",
        ),
        (&format!("use combat with Health as object\n{game}"), "main.jk:1:27: expected a name, but found object"),
        // the host would know two by the same name
        (
            &format!("use combat\n{game}\nuse town"),
            "main.jk:3:1: for the host, Door in combat.jk and Door in town.jk would both be called Door. Give one of them another name in this file, as in \"use town with Door as TownDoor\"",
        ),
        (
            &format!("use town\nobject Door {{ }}\n{game}"),
            "main.jk:1:1: for the host, Door in town.jk and Door in main.jk would both be called Door. Give one of them another name in this file, as in \"use town with Door as TownDoor\"",
        ),
        (
            &format!("use combat with Door as Seed\nuse more/crops\n{game}"),
            "main.jk:2:1: for the host, Door in combat.jk and Seed in more/crops.jk would both be called Seed. Give one of them another name in this file, as in \"use more/crops with Seed as CropsSeed\"",
        ),
        // a file that is not the main file has a name for one of them, and that does not help the host
        (
            &format!("{game}\nuse house"),
            "main.jk:1:1: for the host, Door in town.jk and Door in combat.jk would both be called Door. Give one of them another name in this file, as in \"use town with Door as TownDoor\" at the end, so that the order stays as it is",
        ),
        // whoever is named has to be there, and has one name in a file
        (&format!("use combat with Helth as Life\n{game}"), "main.jk:1:17: there is no Helth in combat.jk"),
        (
            &format!("use combat with Health as Life, Health as Vigor\n{game}"),
            "main.jk:1:43: Health in combat.jk already has another name in this file: Life",
        ),
        (
            "use combat with Health as Life\nobject Game { h: Health }",
            "main.jk:2:18: Health in combat.jk is called Life in this file",
        ),
        (&format!("use combat with Health\n{game}"), "main.jk:1:23: expected as, but found the end of the line"),
        (&format!("use combat with\n{game}"), "main.jk:1:16: expected a name, but found the end of the line"),
        (
            &format!("use combat with Health as Life,\n{game}"),
            "main.jk:1:32: expected a name, but found the end of the line",
        ),
        (
            &format!("use combat with Health as Life Door as Gate\n{game}"),
            "main.jk:1:32: this line should end here, but there is more: Door",
        ),
        // all other messages say it in the words of the file that they are about
        (
            "use combat with Health as Energy\nobject Game {\n h: Energy?\n on update { h = 3 }\n}",
            "main.jk:4:18: h needs an Energy that may be missing, but this is a plain number",
        ),
        (
            "use combat\nuse more/crops with Health as Life\nobject Game {\n h: Health\n l: Life?\n on update { l = h }\n}",
            "main.jk:6:18: l needs a Life that may be missing, but this is a Health",
        ),
        // this file has no name of its own for the one in the house's friend
        (
            "use combat\nuse friend\nobject Game {\n h: Health?\n on update { for each f in all(Friend) { h = f.wet } }\n}",
            "main.jk:5:47: h needs a Health that may be missing, but this is a Health in more/crops.jk",
        ),
    ] {
        let mut f = all(main);
        f.0.push(("friend.jk".into(), "use more/crops\nobject Friend { wet: Health }".into()));
        assert_eq!(wrong(&f), message, "{main}")
    }
    // this is the one in the specification
    let f = with(&farm(), "main.jk", "use crops with Health as PlantHealth", "use crops");
    let message = check(&f).unwrap_err().message;
    assert!(include_str!("../docs/specification.md").contains(&format!("`{message}`")), "{message}");
    // two in one file are the same as before
    let twice = "object Game { }\npart Game { }";
    assert_eq!(wrong(&twice.into()), ":2:1: there is already something called Game");
    let f = files(&[("main.jk", "use a\nobject Main { }"), ("a.jk", twice)]);
    assert_eq!(wrong(&f), "a.jk:2:1: there is already something called Game");
}

/// `Coin()` is a new part if this file knows one that a list keeps, and a call of a function if not. What there is in other
/// files makes no difference. A field can be called like a part as well, and stays a field.
#[test]
fn a_function_is_not_taken_for_a_part_and_a_field_is_not_either() {
    let coins = "part Coin { worth = 5 }\nobject Purse {\n coins: list of Coin\n}";
    let own = "object Hero {\n n = 0\n on update { n = Coin() }\n function Coin() { return 3 }\n}";
    let mut w = world(&files(&[("main.jk", "use hero\nuse coins"), ("hero.jk", own), ("coins.jk", coins)]));
    let hero = w.spawn("Hero", "Hero", 0).unwrap();
    assert!(w.tick(&[]));
    assert_eq!(num(&w, hero, "n"), 3.0);
    // a call by itself, one behind `start`, and one of a part that no list keeps
    let calls = "part Rest { n = 1 }
object Hero {
    purse: Purse?
    n = 0
    Rest: Rest
    on update {
        Coin()
        start Coin2()
        n += Rest2()
        Rest.n += 1
    }
    function Coin() { n += 10 }
    task Coin2() { wait 1s }
    function Rest2() { return Rest.n }
}
part Rest2 { n = 1 }
part Coin2 { n = 1 }
object Bank {
    all: list of Coin2
}
";
    let calls = format!("{calls}{coins}");
    let moved = files(&[("main.jk", "use game"), ("game.jk", &calls)]);
    for f in [Files::from(&calls), moved.clone()] {
        let mut w = world(&f);
        let hero = w.spawn("Hero", "Hero", 0).unwrap();
        assert!(w.tick(&[]) && w.tick(&[]));
        assert_eq!((num(&w, hero, "n"), num(&w, hero, "Rest.n"), w.live_tasks()), (23.0, 3.0, 1));
        // that it is in another file makes no other game of it, and it is certain that nothing else is in there
        w.reload(&moved).unwrap();
        assert_eq!(w.kept().versions, 1)
    }
    // with another name, it is as good as with its own
    let own = "use coins with Coin as Cent\nobject Hero {\n on update { for each p in all(Purse) { p.coins.add(Cent()) } }\n}";
    let mut w = world(&files(&[("main.jk", "use hero\nuse coins"), ("hero.jk", own), ("coins.jk", coins)]));
    let [_, purse] = ["Hero", "Purse"].map(|k| w.spawn(k, k, 0).unwrap());
    assert!(w.tick(&[]) && w.tick(&[]));
    assert_eq!(w.numbers_in(purse, "coins.worth"), Some(&[5.0, 5.0][..]));
}

/// Other names for somebody come behind a `use` that is there anyway, so they never change who has a turn when. A file that only
/// others name stays where it was as well.
#[test]
fn another_name_changes_no_order() {
    let object = |n: &str| format!("object {n} {{ on update {{ }} }}\n");
    let main = object("M") + "use b\n" + &object("N") + "use a\n";
    let [a, b, c, d] = [
        "use d\nuse c\n".to_string() + &object("A"),
        "use c\n".to_string() + &object("B"),
        object("C"),
        "use b\n".to_string() + &object("D"),
    ];
    let f = files(&[("main.jk", &main), ("a.jk", &a), ("b.jk", &b), ("c.jk", &c), ("d.jk", &d)]);
    let order = |f: &Files| program(f).kinds.iter().map(|k| &*k.name).collect::<String>();
    assert_eq!(order(&f), "MBNACD");
    for (file, from, to, want) in [
        ("main.jk", "use b", "use b with B as X", "MXNACD"),
        ("main.jk", "use a", "use a with A as X", "MBNXCD"),
        ("a.jk", "use d", "use d with D as X", "MBNACD"),
        ("a.jk", "use c", "use c with C as X", "MBNACD"),
        ("b.jk", "use c", "use c with C as B2", "MBNACD"),
        ("d.jk", "use b", "use b with B as X", "MBNACD"),
    ] {
        let new = with(&f, file, from, to);
        assert_eq!(order(&new), want, "{file}: {to}");
        assert_eq!(program(&new).id == program(&f).id, file != "main.jk", "{file}: {to}")
    }
}

/// compiler/identity.md: a game is written down as if it were in one file, with the names that the host has for its objects. A
/// part whose name is taken has a number behind it. No file and no other name is in there.
#[test]
fn two_of_a_name_make_another_number_and_other_names_do_not() {
    let f = farm();
    let bytes = |f: &Files| identity::bytes(&together(f).unwrap().0);
    let own =
        |text: &str| text.lines().filter(|l| !l.starts_with("use ")).map(|l| format!("{l}\n")).collect::<String>();
    let one = COMBAT.to_string()
        + &CROPS.replace("Health", "Health_2")
        + TOWN
        + &own(DUNGEON).replace("Door", "DungeonDoor").replace("Strength", "Health")
        + &own(MAIN).replace("PlantHealth", "Health_2");
    // nobody can write a space into a name
    let letters = |bytes: Vec<u8>| bytes.into_iter().map(char::from).collect::<String>();
    assert_eq!(letters(bytes(&f)), letters(bytes(&Files::from(&one))).replace("Health_2", "Health 2"));
    // worked out by a program that only knows compiler/identity.md. This never changes
    assert_eq!(format!("{:016x}", program(&f).id), "f8e90e5e598e2e92");

    // a third part, and one with the name of an object. The town's door is an object, so the part comes after that
    let mut more = with(&f, "main.jk", "use town\n", "use town\nuse more with Health as Third, Door as Panel\n");
    more.0.push(("more.jk".into(), format!("{COMBAT}part Door {{ left = 100 }}\n")));
    let letters = letters(bytes(&more));
    assert!(letters.contains("Health 3") && letters.contains("Door 2") && !letters.contains("Third"));
    let mut seen = BTreeMap::from([(program(&f).id, "nothing changed"), (program(&more).id, "two more parts")]);
    for (f, from, to, what) in [
        (&f, "friend: Health?", "friend: PlantHealth?", "a link to the other one"),
        (&f, "spare: PlantHealth?", "spare: Health?", "another link to the other one"),
        (&f, "DungeonDoor", "CellarDoor", "another name for the host"),
        (&f, "way: Door?", "way: DungeonDoor?", "the other door"),
        (&more, "friend: Health?", "friend: Third?", "a link to the third one"),
        (&more, "friend: Health?", "friend: PlantHealth?", "a link to the second of three"),
        (&more, "friend: Health?", "friend: Door?", "a link to the object"),
        (&more, "friend: Health?", "friend: Panel?", "a link to the part of the same name"),
    ] {
        let other = seen.insert(program(&with(f, "main.jk", from, to)).id, what);
        assert_eq!(other, None, "{what}")
    }
    let main = |from: &str, to: &str| with(&f, "main.jk", from, to);
    for new in [
        main("PlantHealth", "Leaf"),
        with(&f, "dungeon.jk", "Strength", "Power"),
        moved(&moved(&f, "combat.jk", "more/war.jk"), "crops.jk", "combat.jk"),
    ] {
        assert_eq!(program(&new).id, program(&f).id)
    }
}

fn told(w: &mut World) -> Vec<String> {
    std::iter::from_fn(|| w.next_message()).map(|m| m.text).collect()
}
/// A game that runs, and the same once more, which nobody edits.
struct Both {
    w: World,
    twin: World,
}
impl Both {
    /// With one of each kind, all of them busy already.
    fn new(f: &Files, kinds: &[&str]) -> Both {
        let [w, twin] = [(); 2].map(|_| {
            let mut w = world(f);
            kinds.iter().for_each(|k| _ = w.spawn(k, k, 0).unwrap());
            w
        });
        let mut both = Both { w, twin };
        both.go_on(5);
        both
    }
    /// Nobody can tell which of the two has been edited.
    fn go_on(&mut self, ticks: u32) {
        for _ in 0..ticks {
            let [a, b] = [&mut self.w, &mut self.twin].map(|w| {
                assert!(w.tick(&[]));
                (w.hash(), w.events(), told(w))
            });
            assert_eq!(a, b)
        }
    }
    /// This edit is turned down, and the game goes on as if there had been none.
    fn refuses(&mut self, f: &Files, field: &str, message: &str) {
        let kept = |w: &World| (w.kept().versions, w.kept().kinds, w.kept().texts);
        let before = kept(&self.w);
        // the second time, it does not have to be compiled any more
        for _ in 0..2 {
            let why = self.w.reload(f).expect_err(message);
            assert!(!why.code, "{why:?}");
            assert_eq!((&format!("{}:{}: {}", why.file, why.line, why.message)[..], &why.field[..]), (message, field));
            assert_eq!(kept(&self.w), before, "{message}")
        }
        self.go_on(12)
    }
    /// Both get this edit, so there is still nothing to tell them apart.
    fn both_take(&mut self, f: &Files) {
        for w in [&mut self.w, &mut self.twin] {
            w.reload(f).unwrap_or_else(|e| panic!("{e:?}\n{f:?}"))
        }
        self.go_on(5)
    }
    /// This is the same program, so what runs goes on in the new code.
    fn goes_on_in(&mut self, f: &Files) {
        self.w.reload(f).unwrap_or_else(|e| panic!("{e:?}\n{f:?}"));
        assert_eq!(self.w.kept().versions, 1, "something still runs in the old code: {f:?}");
        self.go_on(12)
    }
    /// This is another program. Everybody keeps what they have, and what runs comes to its end in the old code.
    fn takes(&mut self, f: &Files) {
        self.w.reload(f).unwrap_or_else(|e| panic!("{e:?}\n{f:?}"));
        for _ in 0..12 {
            assert!(self.w.tick(&[]) && self.twin.tick(&[]));
            for (kind, field) in [
                ("Knight", "steps"),
                ("Knight", "health.left"),
                ("Pumpkin", "health.left"),
                ("Door", "opened"),
                ("DungeonDoor", "locks.left"),
            ] {
                if let Some(is) = self.w.numbers(kind, field) {
                    assert_eq!(Some(is), self.twin.numbers(kind, field), "{kind}.{field}")
                }
            }
        }
    }
}

enum Edit<'a> {
    /// The same program, with other names for the same.
    Same,
    /// Another program, and it is certain who everybody is.
    Fits,
    /// Which field or kind it is about, and why.
    Refused(&'a str, &'a str),
    /// Only as long as somebody of this kind is there.
    RefusedInLevel(&'a str, &'a str),
}
/// Every edit once in a game with one of each kind and a running task, and once in a game with nobody. What a name means for the
/// host is the same question in both, because the host can keep a name and look for it later.
#[test]
fn a_running_game_never_takes_one_for_the_other() {
    use Edit::*;
    let f = farm();
    let host =
        "A name cannot come to mean another object while the game runs. Use another one, or start the game again";
    let main = |from: &str, to: &str| with(&f, "main.jk", from, to);
    let doors = "use town\nuse dungeon with Door as DungeonDoor\n";
    let in_dungeon = with(&f, "dungeon.jk", "    on update { locks.hurt(2) }\n", "");
    let without = |file: &str, f: Files| Files(f.0.into_iter().filter(|t| t.0 != file).collect());
    let all = [
        // the two names for the host are swapped
        (
            main(doors, "use town with Door as DungeonDoor\nuse dungeon\n"),
            Refused(
                "DungeonDoor",
                &format!(
                    "main.jk:3: for the host, DungeonDoor is Door in dungeon.jk, and it would be Door in town.jk now. {host}"
                ),
            ),
        ),
        // one of them gets the name of the other one, which has a new one
        (
            main(doors, "use town with Door as TownDoor\nuse dungeon\n"),
            Refused(
                "Door",
                &format!(
                    "dungeon.jk:2: for the host, Door is Door in town.jk, and it would be Door in dungeon.jk now. {host}"
                ),
            ),
        ),
        // or the other one is not there any more
        (
            without("town.jk", main(doors, "use dungeon\n")),
            Refused(
                "Door",
                &format!(
                    "dungeon.jk:2: for the host, Door is Door in town.jk, and it would be Door in dungeon.jk now. {host}"
                ),
            ),
        ),
        // only one of the two is left, and its file has another name. It could be either of them
        (
            without(
                "crops.jk",
                moved(
                    &with(&main("PlantHealth", "Health"), "main.jk", "use crops with Health as Health\n", ""),
                    "combat.jk",
                    "war.jk",
                ),
            ),
            Refused(
                "DungeonDoor.locks",
                "dungeon.jk:4: DungeonDoor.locks changed from Health in combat.jk to Health in war.jk, which needs a migration. Several have had this name, so it is not certain that this is still the same one",
            ),
        ),
        // a file has another name, and somebody in it does not have a name alone
        (
            moved(&f, "town.jk", "city.jk"),
            Refused(
                "Door",
                &format!(
                    "city.jk:1: for the host, Door is Door in town.jk, and it would be Door in city.jk now. {host}"
                ),
            ),
        ),
        (
            moved(&f, "combat.jk", "war.jk"),
            Refused(
                "DungeonDoor.locks",
                "dungeon.jk:4: DungeonDoor.locks changed from Health in combat.jk to Health in war.jk, which needs a migration. Several have had this name, so it is not certain that this is still the same one",
            ),
        ),
        // a field goes from one to the other: a link, a part, a list, and all of it in another file
        (
            main("friend: Health?", "friend: PlantHealth?"),
            Refused(
                "Pumpkin.friend",
                "main.jk:27: Pumpkin.friend changed from Health in combat.jk to Health in crops.jk, which needs a migration",
            ),
        ),
        (
            main("    health: PlantHealth\n", "    health: Health\n"),
            Refused(
                "Pumpkin.health",
                "main.jk:26: Pumpkin.health changed from Health in crops.jk to Health in combat.jk, which needs a migration",
            ),
        ),
        (
            main("list of Door", "list of DungeonDoor"),
            Refused(
                "Knight.ways",
                "main.jk:9: Knight.ways changed from Door in town.jk to Door in dungeon.jk, which needs a migration",
            ),
        ),
        (
            with(&in_dungeon, "dungeon.jk", "use combat", "use crops"),
            Refused(
                "DungeonDoor.locks",
                "dungeon.jk:4: DungeonDoor.locks changed from Health in combat.jk to Health in crops.jk, which needs a migration",
            ),
        ),
        // what a file says itself comes first. So all fields in there would have this new one
        (
            main("object Knight", &format!("{COMBAT}object Knight")),
            Refused(
                "Knight.health",
                "main.jk:11: Knight.health changed from Health in combat.jk to Health in main.jk, which needs a migration",
            ),
        ),
        // the host gets another name for somebody
        (
            main("DungeonDoor", "CellarDoor"),
            RefusedInLevel(
                "DungeonDoor",
                "main.jk:4: for the host, Door in dungeon.jk is DungeonDoor, and some of them are in the level. It can only be called CellarDoor when they are gone",
            ),
        ),
        (
            without("dungeon.jk", main("use dungeon with Door as DungeonDoor\n", "")),
            RefusedInLevel("DungeonDoor", ":0: DungeonDoor is still used by objects in the level"),
        ),
        // the same name in the same file, but it is a part now
        (
            with(&in_dungeon, "dungeon.jk", "object Door", "part Door"),
            RefusedInLevel("DungeonDoor", ":0: DungeonDoor is still used by objects in the level"),
        ),
        // only for this file, or only for the other one
        (main("PlantHealth", "Wetness"), Same),
        (with(&f, "dungeon.jk", "Strength", "Power"), Same),
        // nobody else is called Knight or Pumpkin, so the file that they are in can have any name
        (moved(&f, "main.jk", "game.jk"), Same),
        // something else is written, and everybody is who they were
        (main("    friend: Health?\n", "    friend: Health?\n    size = 3\n"), Fits),
    ];
    for (new, want) in &all {
        let (mut busy, mut empty) = (Both::new(&f, &KINDS), Both::new(&f, &[]));
        match want {
            Same => {
                busy.goes_on_in(new);
                empty.goes_on_in(new)
            }
            Fits => {
                busy.takes(new);
                empty.takes(new)
            }
            Refused(field, message) => {
                busy.refuses(new, field, message);
                empty.refuses(new, field, message);
                // nothing is in the way of the next edit
                busy.goes_on_in(&with(&f, "main.jk", "object Knight", "// a knight\nobject Knight"))
            }
            RefusedInLevel(field, message) => {
                busy.refuses(new, field, message);
                empty.takes(new)
            }
        }
    }
}

/// The host can keep a name for as long as it likes. So one that it had once stays with whom it belonged to, also if nobody of
/// that kind is there, and also if it takes several edits.
#[test]
fn a_name_that_the_host_had_once_never_means_somebody_else() {
    let f = farm();
    let dungeon = "use dungeon with Door as DungeonDoor\n";
    let mut both = Both::new(&f, &["Knight", "Pumpkin", "Door"]);
    both.takes(&with(&f, "main.jk", dungeon, ""));
    assert!(both.w.spawn("DungeonDoor", "", 0).is_none());
    // not even one that looks the same gets it
    let host =
        "A name cannot come to mean another object while the game runs. Use another one, or start the game again";
    let town = with(&with(&f, "main.jk", dungeon, ""), "main.jk", "use town", "use town with Door as DungeonDoor");
    let town = with(&with(&town, "main.jk", "way: Door", "way: DungeonDoor"), "main.jk", "of Door", "of DungeonDoor");
    let refused = |w: &mut World, f: &Files| w.reload(f).expect_err("it is somebody else").message;
    let door = both.w.all("Door")[0];
    both.w.despawn(door);
    for (edit, file) in [(&town, "town.jk"), (&moved(&f, "dungeon.jk", "cellar.jk"), "cellar.jk")] {
        let why =
            format!("for the host, DungeonDoor is Door in dungeon.jk, and it would be Door in {file} now. {host}");
        assert_eq!(refused(&mut both.w, edit), why)
    }
    // under a new name it can come in, and the old name still means nobody
    let cellar = with(&moved(&f, "dungeon.jk", "cellar.jk"), "main.jk", "DungeonDoor", "CellarDoor");
    both.w.reload(&cellar).unwrap();
    assert!(both.w.spawn("DungeonDoor", "", 0).is_none() && both.w.spawn("CellarDoor", "", 0).is_some());
    // and whom it belongs to can have it back
    let mut both = Both::new(&f, &["Knight"]);
    both.takes(&with(&f, "main.jk", dungeon, ""));
    both.takes(&f);
    assert!(both.w.spawn("DungeonDoor", "", 0).is_some())
}

const KEEPER: &str = "object Keeper {
    rounds = 0
    on update { if rounds == 0 { start walk() } }
    task walk() {
        while true {
            rounds += 1
            wait 0.05s
        }
    }
}
";
/// A door, and which one it is.
fn door(is: u32) -> String {
    format!("object Door {{\n    is = {is}\n    opened = 0\n    on update {{ opened += 1 }}\n}}\n")
}
/// A game in several files: which of them have a door, what the host calls it, and which one it is.
fn doors(all: &[(&str, &str, u32)]) -> Files {
    let uses = all.iter().map(|(file, called, _)| match *called {
        "Door" => format!("use {file}\n"),
        _ => format!("use {file} with Door as {called}\n"),
    });
    let mut f = files(&[("main.jk", &(uses.collect::<String>() + KEEPER))]);
    f.0.extend(all.iter().map(|(file, _, is)| (format!("{file}.jk"), door(*is))));
    f
}
/// The same game as one text without a name.
fn text(all: &[u32]) -> Files {
    Files::from(&(all.iter().map(|is| door(*is)).collect::<String>() + KEEPER))
}
/// Whoever had a name for the host first keeps it, whatever becomes of them: another name, another file, or none at all. So nobody
/// else can get it by way of several edits, of which every one is fine. This holds with nobody there, and with everybody in the
/// level, who go on as if the last edit had never been.
#[test]
fn a_name_of_the_host_stays_with_whoever_had_it_first() {
    let other =
        "A name cannot come to mean another object while the game runs. Use another one, or start the game again";
    let is_now = |called: &str, was: &str, is: &str| {
        format!("for the host, {called} is Door in {was}, and it would be Door in {is} now. {other}")
    };
    let changed = |called: &str, file: &str| {
        format!(
            "for the host, {called} is Door in {file}, which was taken out, and it is not certain that this is the same one. Bring it back as it was first, and save the change after that. If this is another one, it needs another name"
        )
    };
    let no_name = "a file without a name";
    let [town, none] = [doors(&[("town", "Door", 1)]), doors(&[])];
    // from here on, nobody has a door, and the first one was in a text without a name when it was taken out
    let taken_out = |more: &[Files]| [&[town.clone(), text(&[1]), text(&[])], more].concat();
    // the worlds with somebody in them take the most time, so not everything is tried there as well
    for (in_level, what, edits, last, called, message) in [
        (
            true,
            "it gets another name and moves to the castle, and then the town gets a new one",
            vec![doors(&[("town", "Door", 1)]), doors(&[("town", "Gate", 1)]), doors(&[("castle", "Gate", 1)])],
            doors(&[("castle", "Gate", 1), ("town", "Door", 2)]),
            "Door",
            is_now("Door", "castle.jk", "town.jk"),
        ),
        (
            false,
            "it gets the other name while it moves",
            vec![doors(&[("town", "Door", 1)]), doors(&[("castle", "Gate", 1)])],
            doors(&[("castle", "Gate", 1), ("town", "Door", 2)]),
            "Door",
            is_now("Door", "castle.jk", "town.jk"),
        ),
        (
            true,
            "it moves, and the town gets a new one at the same time",
            vec![doors(&[("town", "Door", 1)]), doors(&[("town", "Gate", 1)])],
            doors(&[("castle", "Gate", 1), ("town", "Door", 2)]),
            "Gate",
            is_now("Gate", "town.jk", "castle.jk"),
        ),
        (
            false,
            "it is taken out in the castle before the town gets a new one",
            vec![doors(&[("town", "Door", 1)]), doors(&[("castle", "Gate", 1)]), doors(&[])],
            doors(&[("town", "Door", 2)]),
            "Door",
            is_now("Door", "castle.jk", "town.jk"),
        ),
        (
            false,
            "it moves twice, and changes where it is",
            vec![
                doors(&[("town", "Gate", 1)]),
                doors(&[("castle", "Gate", 1)]),
                doors(&[("castle", "Gate", 3)]),
                doors(&[("fort", "Bridge", 3)]),
            ],
            doors(&[("fort", "Bridge", 3), ("castle", "Gate", 1)]),
            "Gate",
            is_now("Gate", "fort.jk", "castle.jk"),
        ),
        (
            true,
            "the town's file is saved without it, and the castle's file with it after that",
            vec![doors(&[("town", "Door", 1)]), doors(&[]), doors(&[("castle", "Gate", 1)])],
            doors(&[("castle", "Gate", 1), ("town", "Door", 2)]),
            "Door",
            changed("Door", "town.jk"),
        ),
        (
            false,
            "there is another one all the time, so nobody can say whether it has moved",
            vec![
                doors(&[("town", "Door", 1), ("cellar", "Hatch", 7)]),
                doors(&[("castle", "Gate", 1), ("cellar", "Hatch", 7)]),
            ],
            doors(&[("castle", "Gate", 1), ("cellar", "Hatch", 7), ("town", "Door", 2)]),
            "Door",
            changed("Door", "town.jk"),
        ),
        (
            true,
            "it was in a text without a name, and is gone. Now there are two, and it could be either of them",
            vec![text(&[1]), text(&[])],
            doors(&[("town", "Door", 1), ("castle", "CastleDoor", 2)]),
            "Door",
            is_now("Door", no_name, "town.jk"),
        ),
        (
            false,
            "the same without an edit in between",
            vec![text(&[1])],
            doors(&[("town", "Door", 1), ("castle", "CastleDoor", 2)]),
            "Door",
            is_now("Door", no_name, "town.jk"),
        ),
        (
            true,
            "they come one after the other. The first one was alone, so it is that one",
            vec![text(&[1]), text(&[]), doors(&[("castle", "CastleDoor", 2)])],
            doors(&[("castle", "CastleDoor", 2), ("town", "Door", 1)]),
            "Door",
            is_now("Door", "castle.jk", "town.jk"),
        ),
        (
            false,
            "both come under new names, and then one of them goes",
            vec![text(&[1]), doors(&[]), doors(&[("town", "TownDoor", 1), ("castle", "CastleDoor", 2)])],
            doors(&[("town", "Door", 1)]),
            "Door",
            is_now("Door", no_name, "town.jk"),
        ),
        (
            true,
            "back to a text without a name, and the one that is left was never called Door",
            vec![doors(&[("town", "Door", 1), ("castle", "CastleDoor", 2)]), doors(&[("castle", "CastleDoor", 2)])],
            text(&[2]),
            "Door",
            is_now("Door", "town.jk", no_name),
        ),
        (
            false,
            "back to a text without a name after both are gone",
            vec![doors(&[("castle", "CastleDoor", 2), ("town", "Door", 1)]), doors(&[])],
            text(&[2]),
            "Door",
            is_now("Door", "town.jk", no_name),
        ),
        (
            false,
            "back to a text without a name while both are there",
            vec![doors(&[("town", "Door", 1), ("castle", "CastleDoor", 2)])],
            text(&[1]),
            "Door",
            is_now("Door", "town.jk", no_name),
        ),
        (
            false,
            "the one that was taken out in the town is back, but the one in the castle looks the same and could have moved there",
            vec![doors(&[("town", "Door", 1), ("castle", "Gate", 1)]), doors(&[("castle", "Gate", 1)])],
            town.clone(),
            "Door",
            changed("Door", "town.jk"),
        ),
        (
            true,
            "the castle has one that is written in the same way, and the text could mean either of them",
            taken_out(&[doors(&[("castle", "Gate", 1)])]),
            text(&[1]),
            "Door",
            is_now("Door", "town.jk", no_name),
        ),
        (
            false,
            "the one in the castle is only written in the same way since the last save",
            taken_out(&[doors(&[("castle", "Gate", 2)]), doors(&[("castle", "Gate", 1)])]),
            text(&[1]),
            "Door",
            is_now("Door", "town.jk", no_name),
        ),
        (
            false,
            "the one in the castle is written in another way, but it has the name as well",
            taken_out(&[doors(&[("castle", "Gate", 2)])]),
            text(&[1]),
            "Door",
            is_now("Door", "town.jk", no_name),
        ),
        (
            false,
            "the one in the castle is gone again",
            taken_out(&[doors(&[("castle", "Gate", 1)]), none.clone()]),
            text(&[1]),
            "Door",
            is_now("Door", "town.jk", no_name),
        ),
        (
            false,
            "it has only been in a text without a name, and two others that are written in the same way have come and gone",
            vec![text(&[1]), text(&[]), doors(&[("town", "TownDoor", 1), ("castle", "Gate", 1)]), none],
            text(&[1]),
            "Door",
            format!("for the host, Door is Door in {no_name}, and this could be another one now. {other}"),
        ),
        (
            false,
            "it was in the town before it was in a text without a name, and there it is again",
            vec![doors(&[("town", "Door", 1)]), text(&[1])],
            doors(&[("castle", "Door", 1), ("town", "TownDoor", 1)]),
            "Door",
            is_now("Door", "town.jk", "castle.jk"),
        ),
    ] {
        let mut w = world(&edits[0]);
        for f in &edits[1..] {
            w.reload(f).unwrap_or_else(|e| panic!("{what}: {e:?}"))
        }
        let why = w.reload(&last).expect_err(what);
        assert_eq!((&why.message, &why.field[..]), (&message, called), "{what}");
        let at = format!("{}:{}: {message}", why.file, why.line);
        // nothing of it is left, so the last edit that was taken can be taken back
        if let [.., before, _] = &edits[..] {
            w.reload(before).unwrap_or_else(|e| panic!("{what}: {e:?}"))
        }
        if in_level {
            let mut both = Both::new(&edits[0], &["Keeper"]);
            edits[1..].iter().for_each(|f| both.both_take(f));
            for k in program(edits.last().unwrap()).kinds.iter().filter(|k| &*k.name != "Keeper") {
                [&mut both.w, &mut both.twin].into_iter().for_each(|w| _ = w.spawn(&k.name, "", 0).unwrap())
            }
            both.go_on(3);
            both.refuses(&last, called, &at)
        }
    }
}
/// The other side of the same: as long as it is certain who somebody is, they keep their name, and can have it back.
#[test]
fn whoever_is_certain_keeps_their_name() {
    let [town, castle] = ["town", "castle"].map(|file| doors(&[(file, "Door", 1)]));
    for (what, edits) in [
        ("it moves away and back", vec![town.clone(), doors(&[("castle", "Gate", 1)]), town.clone()]),
        (
            "the castle gets a copy, and the one in the town changes in the same save. The file comes first",
            vec![town.clone(), doors(&[("castle", "Gate", 1), ("town", "Door", 2)])],
        ),
        (
            "the town gets a new one under a new name, and the old one is called as before",
            vec![town.clone(), castle.clone(), doors(&[("castle", "Door", 1), ("town", "TownDoor", 2)])],
        ),
        (
            "it was taken out, and is another one now. Nobody else has ever had this name",
            vec![town.clone(), doors(&[]), doors(&[("town", "Door", 2)])],
        ),
        (
            "others have had it, so it has to come back as it was, and can change after that",
            vec![
                doors(&[("town", "Door", 1), ("castle", "Gate", 2)]),
                doors(&[("castle", "Gate", 2)]),
                doors(&[("town", "Door", 1), ("castle", "Gate", 2)]),
                doors(&[("town", "Door", 3), ("castle", "Gate", 2)]),
            ],
        ),
        (
            "something else has changed before it comes back",
            vec![
                doors(&[("town", "Door", 1), ("castle", "Gate", 2)]),
                doors(&[("castle", "Gate", 2)]),
                doors(&[("castle", "Gate", 4)]),
                doors(&[("town", "Door", 1), ("castle", "Gate", 4)]),
            ],
        ),
        (
            "the one in the castle moves to the town, where one was taken out that had been written in the same way",
            vec![
                doors(&[("town", "Door", 1), ("castle", "Gate", 1)]),
                doors(&[("castle", "Gate", 1)]),
                doors(&[("town", "Gate", 1)]),
            ],
        ),
        (
            "the same, but the one that was taken out comes back, and then the other one goes",
            vec![
                doors(&[("town", "Door", 1), ("castle", "Gate", 1)]),
                doors(&[("castle", "Gate", 1)]),
                doors(&[("town", "Door", 1), ("castle", "Gate", 1)]),
                town.clone(),
            ],
        ),
        (
            "the castle has one that is written in the same way. The file says which one comes back",
            vec![
                town.clone(),
                text(&[1]),
                text(&[]),
                doors(&[("castle", "Gate", 1)]),
                doors(&[("castle", "Gate", 1), ("town", "Door", 1)]),
                doors(&[("castle", "Gate", 1), ("town", "Door", 2)]),
            ],
        ),
        ("one text without a name after the other", vec![text(&[1]), text(&[2]), text(&[]), text(&[3])]),
        (
            "one comes back while the other one goes",
            vec![
                doors(&[("town", "Door", 1), ("castle", "Gate", 2)]),
                doors(&[("castle", "Gate", 2)]),
                town.clone(),
                doors(&[("castle", "Gate", 2)]),
            ],
        ),
        (
            "a text without a name comes from a file, and a file from it",
            vec![text(&[1]), town.clone(), text(&[3]), town.clone()],
        ),
        (
            "once it has been in a file, it is known by that, also in a text without a name",
            vec![text(&[1]), town.clone(), text(&[1]), doors(&[("castle", "CastleDoor", 1), ("town", "Door", 2)])],
        ),
        (
            "it is taken out of a text without a name, and is in a file later",
            vec![text(&[1]), text(&[]), doors(&[]), castle],
        ),
    ] {
        let mut w = world(&edits[0]);
        w.spawn("Keeper", "", 0).unwrap();
        for f in &edits[1..] {
            assert!(w.tick(&[]));
            w.reload(f).unwrap_or_else(|e| panic!("{what}: {e:?}\n{f:?}"))
        }
    }
    // with everybody in the level, whoever is the same goes on as they are
    let mut both = Both::new(&text(&[1]), &["Keeper", "Door"]);
    both.goes_on_in(&files(&[("main.jk", &text(&[1]).0[0].1)]));
    both.goes_on_in(&text(&[1]));
    both.takes(&town);
    both.takes(&text(&[2]));
    let mut both = Both::new(&doors(&[("town", "Door", 1), ("castle", "Gate", 1)]), &["Gate"]);
    both.both_take(&doors(&[("castle", "Gate", 1)]));
    both.goes_on_in(&doors(&[("town", "Gate", 1)]))
}
/// If others have had the name, everything has to be as it was. That includes whom somebody names, and whom those name in turn. It
/// does not matter if one of them has moved in the meantime.
#[test]
fn whoever_comes_back_names_the_same_ones() {
    let three = "object Door {\n    key: Key?\n}\npart Key {\n    lock: Lock?\n}\npart Lock {\n    n = 1\n}\n";
    let main = "use town\nuse cellar with Door as Hatch\nobject Keeper { }\n";
    let f = files(&[("main.jk", main), ("town.jk", three), ("cellar.jk", three)]);
    let mut w = world(&f);
    w.reload(with(&f, "main.jk", "use town\n", "")).unwrap();
    let not_the_same = [
        // the door and the key are written as before, but the key is for another lock
        with(&f, "town.jk", "n = 1", "n = 2"),
        // the door is for the key in the cellar
        with(&with(&f, "town.jk", "key: Key?", "key: Its?"), "town.jk", "object", "use cellar with Key as Its\nobject"),
    ];
    for f in &not_the_same {
        let why = w.reload(f).expect_err("this is another door").message;
        let want = "for the host, Door is Door in town.jk, which was taken out, and it is not certain that this is the same one";
        assert!(why.starts_with(want), "{why}")
    }
    w.reload(&f).unwrap();

    let town = "use keys\nobject Door {\n    key: Key?\n}\n";
    let main = "use town\nuse cellar with Door as Hatch\nuse keys\nobject Keeper {\n    key: Key?\n}\n";
    let [cellar, first] = [("cellar.jk", "object Door { }\n"), ("first.jk", "object First { }\n")];
    let f = files(&[("main.jk", main), ("town.jk", town), cellar, ("keys.jk", "part Key {\n    n = 1\n}\n"), first]);
    let mut w = world(&f);
    // somebody new comes in front, so everybody has another place than before
    let f = with(&f, "main.jk", "use town\n", "use first\nuse town\n");
    let later = moved(&f, "keys.jk", "chest.jk");
    let gone = |f: &Files| with(f, "main.jk", "use town\n", "");
    for f in [f.clone(), gone(&f), gone(&later), later] {
        w.reload(&f).unwrap_or_else(|e| panic!("{e:?}\n{f:?}"))
    }
}

/// One Health and one Door, and a part that speaks of somebody else.
fn village() -> Files {
    let knight = MAIN.split_once("object Pumpkin").unwrap().0.split_once("object").unwrap().1;
    let combat = COMBAT.to_string() + "part Armor {\n    life: Health?\n    size = 1\n}\n";
    files(&[
        ("main.jk", &format!("use combat\nuse town\n\nobject{}", knight.replace("way:", "armor: Armor\n    way:"))),
        ("combat.jk", &combat),
        ("town.jk", TOWN),
    ])
}
/// If nobody else has their name, somebody can go to another file while the game runs, and files can have other names. Nothing
/// may be written in there at the same time, or it would not be certain that it is the same one.
#[test]
fn whoever_has_a_name_alone_can_move() {
    let f = village();
    let new = || Both::new(&f, &["Knight", "Door"]);
    let armor = "part Armor {\n    life: Health?\n    size = 1\n}\n";
    let gone = with(&f, "combat.jk", armor, "");
    // the armor is in another file, where Health has another name, and stays between the same two in the order of the game
    let there =
        "use combat with Health as Life\n// from combat.jk\npart Armor {\n    life: Life?\n\n    size = 1.0 }\n";
    let new_home = with(&gone, "town.jk", "object Door", &format!("{there}object Door"));
    let new_home = with(&new_home, "main.jk", "use town\n", "use town // and its armor\n");
    let (uses, knight) = f.0[0].1.split_once("\n\n").unwrap();
    let every_file = moved(&moved(&moved(&f, "combat.jk", "a/b/war.jk"), "town.jk", "a/city.jk"), "main.jk", "game.jk");
    let mut with_a_file = f.clone();
    with_a_file.0[0].1 = format!("{uses}\nuse people/knight\n");
    with_a_file.0.push(("people/knight.jk".into(), format!("use combat\nuse town\n{knight}")));
    let one = Files::from(&(f.0[1].1.clone() + &f.0[2].1 + knight));
    let same = [
        moved(&f, "combat.jk", "war.jk"),
        moved(&f, "combat.jk", "town/more/war.jk"),
        moved(&f, "main.jk", "game.jk"),
        every_file,
        new_home.clone(),
        with_a_file,
        one,
    ];
    for new_files in &same {
        let mut both = new();
        both.goes_on_in(new_files);
        // and from there to somewhere else, and back
        both.goes_on_in(&new_home);
        both.goes_on_in(&f)
    }
    let mut both = new();
    let why = |file: &str, line: u32| {
        format!(
            "{file}:{line}: Armor in combat.jk has become Armor in {file}, and is not the same any more. Save the move by itself first, and the change after that"
        )
    };
    // moved, and something else is written in there. One after the other is fine
    let changed = with(&new_home, "town.jk", "size = 1.0", "size = 2");
    both.refuses(&changed, "Armor", &why("town.jk", 3));
    both.goes_on_in(&new_home);
    both.takes(&changed);
    // the same letters, and they mean somebody else there
    let mut both = new();
    let crops = "part Health {\n    left = 100\n}\n".to_string() + armor;
    let mut elsewhere = with(&gone, "main.jk", "use combat\n", "use combat\nuse crops with Health as Leaf\n");
    elsewhere.0.push(("crops.jk".into(), crops));
    both.refuses(&elsewhere, "Armor", &why("crops.jk", 4));
    // whoever stays where they are can be another one at the same time
    both.takes(&with(
        &with(&new_home, "combat.jk", "left -= by", "left -= by * 1"),
        "main.jk",
        "steps += 1",
        "steps += 2 - 1",
    ));
    // another order of the game is another program, and nobody loses anything
    new().takes(&with(&f, "main.jk", "use combat\nuse town\n", "use town\nuse combat\n"))
}

/// A host can open a game from a text that it has with it, and get the files later. Such a text does not say which file it is.
/// So nobody can have moved, and the own name is enough, if nobody else has ever had it.
#[test]
fn a_text_without_a_name_can_be_any_file() {
    let f = village();
    let text = Files::from(&(f.0[1].1.clone() + &f.0[2].1 + f.0[0].1.split_once("\n\n").unwrap().1));
    let changed = with(&with(&f, "combat.jk", "size = 1", "size = 2"), "town.jk", "opened += 1", "opened += 2 - 1");
    let mut both = Both::new(&text, &["Knight", "Door"]);
    both.takes(&changed);
    both.takes(&text);
    both.takes(&f);
    // from here on, everybody has a file, and can keep it
    both.refuses(&moved(&changed, "combat.jk", "war.jk"), "Armor", "war.jk:5: Armor in combat.jk has become Armor in war.jk, and is not the same any more. Save the move by itself first, and the change after that");
    // two of a name are two, wherever they come from
    let mut two = with(&f, "main.jk", "use town\n", "use town with Door as TownDoor\nuse dungeon\n");
    two.0.push(("dungeon.jk".into(), TOWN.into()));
    two = with(&with(&two, "main.jk", "way: Door", "way: TownDoor"), "main.jk", "of Door", "of TownDoor");
    let mut both = Both::new(&text, &["Knight", "Door"]);
    both.refuses(&two, "Door", "dungeon.jk:1: for the host, Door is Door in a file without a name, and it would be Door in dungeon.jk now. A name cannot come to mean another object while the game runs. Use another one, or start the game again");
    // The host never hears of parts, but what is in a field stays that one. This text is older, and only has the other one in it
    let main = "use crops\nuse combat with Health as Armor\nobject Pumpkin {\n    health: Health\n}\n";
    let two = files(&[("main.jk", main), ("crops.jk", CROPS), ("combat.jk", COMBAT)]);
    let one = with(&two, "main.jk", "use combat with Health as Armor\n", "");
    let text = Files::from(&(COMBAT.to_string() + main.split_once("Armor\n").unwrap().1));
    let mut both = Both::new(&two, &["Pumpkin"]);
    both.both_take(&one);
    both.refuses(&text, "Pumpkin.health", ":6: Pumpkin.health changed from Health in crops.jk to Health in a file without a name, which needs a migration. Several have had this name, so it is not certain that this is still the same one")
}

/// A second one can come in while the game runs, and everybody keeps the one that they have. But whoever moves at the same time
/// does not have the name alone any more.
#[test]
fn a_second_one_of_the_same_name_can_come_in() {
    let f = village();
    let crops = with(&f, "main.jk", "use town\n", "use town\nuse crops with Health as PlantHealth\n");
    let mut second = with(&crops, "main.jk", "    steps = 0\n", "    steps = 0\n    food: PlantHealth\n");
    second.0.push(("crops.jk".into(), CROPS.into()));
    let mut both = Both::new(&f, &["Knight", "Door"]);
    both.takes(&second);
    assert_eq!(both.w.kept().versions, 2, "the task goes on in the code that it began in");
    let knight = both.w.all("Knight")[0];
    assert_eq!((num(&both.w, knight, "food.left"), num(&both.w, knight, "food.wet")), (5.0, 0.0));
    // if it goes again, so does everything that it had
    both.takes(&f);

    let mut both = Both::new(&f, &["Knight", "Door"]);
    let armor = "war.jk:5: Armor in combat.jk has become Armor in war.jk, and is not the same any more. Save the move by itself first, and the change after that";
    both.refuses(&moved(&second, "combat.jk", "war.jk"), "Armor", armor);
    // the same with two doors, and nobody in the level
    let mut both = Both::new(&f, &[]);
    let mut second = with(&f, "main.jk", "use town\n", "use city\nuse cellar with Door as CellarDoor\n");
    second.0.extend([("city.jk".into(), TOWN.into()), ("cellar.jk".into(), TOWN.into())]);
    let host = "for the host, Door is Door in town.jk, and it would be Door in city.jk now. A name cannot come to mean another object while the game runs. Use another one, or start the game again";
    both.refuses(&second, "Door", &format!("city.jk:1: {host}"));
}

/// Links in a part of a part and in the parts of a list are fields of the object as well.
#[test]
fn a_field_far_inside_never_changes_whom_it_leads_to() {
    let main = "use bag
use key
use town
use dungeon with Door as DungeonDoor
object Knight {
    bag: Bag
    on update { if bag.keys.count == 0 { bag.keys.add(Key()) } }
}
";
    let bag = "use town
use key
part Bag {
    keys: list of Key
    pocket: Pocket
}
part Pocket { home: Door? }
";
    let key = "use town
part Key {
    n = 0
    fits: Door?
}
";
    let f = files(&[("main.jk", main), ("bag.jk", bag), ("key.jk", key), ("town.jk", TOWN), ("dungeon.jk", TOWN)]);
    assert!(!c::write(&program(&f), "").contains("\\043"), "`Door#3` is only for the compiler");
    for kinds in [&["Knight", "Door", "DungeonDoor"][..], &[]] {
        let mut both = Both::new(&f, kinds);
        let why = |place: &str, field: &str| {
            format!(
                "{place}: Knight.{field} changed from Door in town.jk to Door in dungeon.jk, which needs a migration"
            )
        };
        both.refuses(
            &with(&f, "bag.jk", "use town", "use dungeon"),
            "Knight.bag.pocket.home",
            &why("bag.jk:7", "bag.pocket.home"),
        );
        both.refuses(
            &with(&f, "key.jk", "use town", "use dungeon"),
            "Knight.bag.keys.fits",
            &why("key.jk:4", "bag.keys.fits"),
        );
        // for this file, both doors have other names, and the fields still lead to the one in the town
        both.goes_on_in(&with(
            &with(&f, "key.jk", "use town", "use town with Door as House"),
            "key.jk",
            "fits: Door?",
            "fits: House?",
        ));
    }
}

/// Names of 40 letters, which is as long as a name can be, and paths that are the same for hundreds of letters. The runtime only
/// keeps 63 letters of a type. Nobody is taken for somebody else because of that.
#[test]
fn long_names_and_paths_are_never_mixed_up() {
    let forty = |c: &str| c.repeat(40);
    let (part, object, other, another) = (forty("P"), forty("A"), forty("Q"), forty("E"));
    let folder = vec![forty("f"); 12].join("/");
    let [a, b, c] = ["a", "b", "c"].map(|last| format!("{folder}/{}{last}", "p".repeat(39)));
    // the same is written in both files
    let text = format!("part {part} {{ left = 1 }}\nobject {object} {{\n    has: {part}\n}}\n");
    let main = format!(
        "use {a}
use {b} with {part} as {other}, {object} as {another}
object It {{
    one: {part}
    two: {other}
    to: {object}?
    all: list of {another}
}}
"
    );
    let f = files(&[("main.jk", &main), (&format!("{a}.jk"), &text), (&format!("{b}.jk"), &text)]);
    assert_eq!(uses(&main), [format!("{a}.jk"), format!("{b}.jk")]);
    let mut both = Both::new(&f, &["It", &object, &another]);
    let it = both.w.all("It")[0];
    for w in [&mut both.w, &mut both.twin] {
        assert!(w.set(it, "two.left", Value::Num(7.0)))
    }
    assert_eq!((num(&both.w, it, "one.left"), num(&both.w, it, "two.left")), (1.0, 7.0));
    let changed = |field: &str, from: &str, to: &str| {
        format!("It.{field} changed from {from}.jk to {to}.jk, which needs a migration")
    };
    let part_in = |path: &str| format!("{part} in {path}");
    let object_in = |path: &str| format!("{object} in {path}");
    for (from, to, field, line, was, is) in [
        (format!("one: {part}"), format!("one: {other}"), "one", 4, part_in(&a), part_in(&b)),
        (format!("two: {other}"), format!("two: {part}"), "two", 5, part_in(&b), part_in(&a)),
        (format!("to: {object}?"), format!("to: {another}?"), "to", 6, object_in(&a), object_in(&b)),
        (format!("all: list of {another}"), format!("all: list of {object}"), "all", 7, object_in(&b), object_in(&a)),
    ] {
        let why = format!("main.jk:{line}: {}", changed(field, &was, &is));
        both.refuses(&with(&f, "main.jk", &from, &to), &format!("It.{field}"), &why)
    }
    // the last letter of a path of more than 500 is another one
    let host =
        "A name cannot come to mean another object while the game runs. Use another one, or start the game again";
    let why = format!(
        "main.jk:2: for the host, {another} is {object} in {b}.jk, and it would be {object} in {c}.jk now. {host}"
    );
    both.refuses(&moved(&f, &format!("{b}.jk"), &format!("{c}.jk")), &another, &why);
    // that is fine if everybody in there has a name alone
    let alone = with(&f, &format!("{b}.jk"), &part, &forty("R"));
    let alone = with(
        &with(&alone, &format!("{b}.jk"), &object, &forty("S")),
        "main.jk",
        &format!("{part} as"),
        &format!("{} as", forty("R")),
    );
    let alone = with(&alone, "main.jk", &format!("{object} as"), &format!("{} as", forty("S")));
    let mut both = Both::new(&alone, &["It", &object, &another]);
    both.goes_on_in(&moved(&alone, &format!("{b}.jk"), &format!("{c}.jk")));
    // one letter more is too much, for an alias as for any other name
    let long = with(&f, "main.jk", &format!("as {other}"), &format!("as {other}Q"));
    assert!(wrong(&long).ends_with("a name can have 40 letters at most"))
}

/// Tasks only go on in new code if it is the same program and everybody in it is who they were. Here, two files with the same
/// text have changed places, so both games have the same number.
#[test]
fn a_task_never_goes_over_to_somebody_else() {
    let main = "use a
use b with Health as Other
object Walker {
    seen = 0
    on update { if seen == 0 { start look() } }
    task look() {
        while true {
            for each h in all(Health) { h.left += 1 }
            seen += 1
            wait 1s
        }
    }
}
";
    let f = files(&[("main.jk", main), ("a.jk", COMBAT), ("b.jk", COMBAT)]);
    let swapped = with(&f, "main.jk", "use a\nuse b with Health as Other\n", "use b\nuse a with Health as Other\n");
    assert_eq!(program(&f).id, program(&swapped).id);
    for (new, versions) in [(&swapped, 2), (&with(&f, "main.jk", "Other", "Another"), 1)] {
        let mut w = world(&f);
        w.spawn("Walker", "", 0).unwrap();
        assert!(w.tick(&[]));
        w.reload(new).unwrap();
        assert_eq!(w.kept().versions, versions)
    }
}

/// An older version that something still runs in is asked the same questions as a new one.
#[test]
fn going_back_is_an_edit_like_any_other() {
    let f = farm();
    let friend = "    friend: Health?\n";
    let without = with(&f, "main.jk", friend, "");
    let other = with(&f, "main.jk", friend, "    friend: PlantHealth?\n");
    let mut both = Both::new(&f, &KINDS);
    both.takes(&without);
    both.takes(&other);
    assert!(both.w.kept().versions > 1, "the knight still walks in the oldest code");
    let why = both.w.reload(&f).expect_err("the friend was a plant").message;
    assert_eq!(why, "Pumpkin.friend changed from Health in crops.jk to Health in combat.jk, which needs a migration");
    both.takes(&without);
    both.takes(&f)
}
