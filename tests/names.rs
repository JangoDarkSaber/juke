//! Whom a name means in a game with several files: two of the same name, other names for them, and what the host calls an object.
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
            "main.jk:4:5: Health is in combat.jk and in more/crops.jk. Give one of them another name, as in \"use more/crops with Health as CropsHealth\"",
        ),
        (
            "use combat\nuse more/crops with Seed as Corn\nobject Game {\n on update { for each h in all(Health) { } }\n}",
            "main.jk:4:32: Health is in combat.jk and in more/crops.jk. Give one of them another name, as in \"use more/crops with Seed as Corn, Health as CropsHealth\"",
        ),
        // the same name for two
        (
            "use combat with Health as Life\nuse more/crops with Health as Life\nobject Game { h: Life }",
            "main.jk:2:31: Life is Health in combat.jk in this file, so Health in more/crops.jk needs another name here, such as CropsHealth",
        ),
        (
            "use more/crops with Health as Life, Seed as Life\nobject Game { h: Life }",
            "main.jk:1:45: Life is Health in more/crops.jk in this file, so Seed in more/crops.jk needs another name here, such as CropsSeed",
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
            "main.jk:1:1: for the host, Door in combat.jk and Seed in more/crops.jk would both be called Seed. Give one of them another name in this file, as in \"use combat with Door as CombatDoor\"",
        ),
        // a file that is not the main file has a name for one of them, and that does not help the host
        (
            &format!("{game}\nuse house"),
            "main.jk:1:1: for the host, Door in town.jk and Door in combat.jk would both be called Door. Give one of them another name in this file, as in \"use combat with Door as CombatDoor\"",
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
