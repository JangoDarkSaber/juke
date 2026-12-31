//! What a message proposes if a name is in the way. Whoever does what it says should have changed nothing else: every name means
//! who it did, and everybody acts in the same order. If the compiler cannot know that, the message has to say what changes. Most
//! objects here look the same, so the wrong one would do as well, and only the message can tell.
use juke::syntax::Error;
use juke::{Event, Files, Options, Value, World, check::check, ir};
use std::collections::BTreeMap;

mod divide;
mod follow;
use divide::Rng;
use follow::do_what_it_says;

fn files(all: &[(&str, &str)]) -> Files {
    Files(all.iter().map(|(n, t)| (n.to_string(), t.to_string())).collect())
}
fn program(f: &Files) -> ir::Program {
    check(f).unwrap_or_else(|e| panic!("{e:?}\n{f:?}"))
}
fn wrong(f: &Files) -> String {
    let Err(Error { file, at, message }) = check(f) else { panic!("this should not compile: {f:?}") };
    format!("{file}:{}:{}: {message}", at.line, at.col)
}
/// An object with a turn that one can hear.
fn turn(name: &str) -> String {
    format!("object {name} {{\n    on update {{ cue(\"{}\") }}\n}}\n", name.to_lowercase())
}
/// Who has a turn after whom, if one of each is there.
fn turns(f: &Files) -> String {
    let mut w = World::new(f, Options::default()).unwrap_or_else(|e| panic!("{e:?}\n{f:?}"));
    // whoever is older has the first turn only among its own kind
    let kinds: Vec<String> = program(f).kinds.iter().map(|k| k.name.to_string()).collect();
    kinds.iter().rev().for_each(|k| _ = w.spawn(k, "", 0).unwrap());
    assert!(w.tick(&[]));
    let heard = w.events().into_iter().filter_map(|e| if let Event::Cue { name, .. } = e { Some(name) } else { None });
    heard.collect::<Vec<_>>().join(" ")
}

/// The main file says `Spark` in every way that there is, and has things of its own around that.
const CODE: &str = "object Main {
    mine: Spark?
    others: list of Spark
    left = 0
    on update {
        cue(\"main\")
        if not mine { mine = make Spark }
        if mine { left = mine.left + all(Spark).count * 10 }
    }
    on touch(who: Spark) { warm(who) }
    function warm(it: Spark) { it.left += 1 }
    task watch(it: Spark) {
        needs it
        wait 1s
    }
    body: Body(radius: 1m)
}
";
/// Everybody in these games looks like this. Only the first value can be another one, so that one can see who it was.
fn looks_the_same(name: &str, left: u32) -> String {
    format!("object {name} {{\n    left = {left}\n    body: Body(radius: 1m)\n    on update {{ }}\n}}\n")
}
/// What the object that the main file makes with this name has at first.
fn made(f: &Files) -> f32 {
    let mut w = World::new(f, Options::default()).unwrap_or_else(|e| panic!("{e:?}\n{f:?}"));
    let main = w.spawn("Main", "", 0).unwrap();
    assert!(w.tick(&[]));
    match w.get(main, "left") {
        Some(Value::Num(n)) => n - 10.0,
        v => panic!("{v:?}"),
    }
}

/// Two objects that everybody can use would have the same name for the host. Then the one keeps it that this name means in the main
/// file. The other one could be made and used in the same way, so if it got the name, the code would mean that one from then on, and
/// nothing would say so.
#[test]
fn whoever_a_name_means_keeps_it() {
    let means = "In this file, Spark means Flame in fire.jk, so give the other one another name here, as in";
    let at_the_end = "\"use open with Spark as OpenSpark\" at the end, so that the order stays as it is";
    for (uses, how) in [
        (["use fire with Flame as Spark", "use open"], format!("{means} \"use open with Spark as OpenSpark\"")),
        // something else in there has another name already
        (
            ["use fire with Flame as Spark", "use open with Lamp as Light"],
            format!("{means} \"use open with Lamp as Light, Spark as OpenSpark\""),
        ),
        // only another file uses that one
        (["use fire with Flame as Spark", "use hats"], format!("{means} {at_the_end}")),
        (["use sparks", "use hats"], format!("{means} {at_the_end}").replace("Flame in fire", "the one in sparks")),
    ] {
        // whichever file comes first, and also if there is no difference at all between the two
        for (uses, left) in [(uses, [1, 2]), ([uses[1], uses[0]], [1, 2]), (uses, [1, 1])] {
            let game = |uses: [&str; 2], second: &str, code: &str| {
                files(&[
                    ("main.jk", &format!("{}\n{code}", uses.join("\n"))),
                    ("fire.jk", &looks_the_same("Flame", left[0])),
                    ("sparks.jk", &looks_the_same("Spark", left[0])),
                    ("open.jk", &(looks_the_same(second, left[1]) + "object Lamp { }\n")),
                    ("hats.jk", "use open\nobject Hat { }\n"),
                ])
            };
            let clash = game(uses, "Spark", CODE);
            let why = wrong(&clash);
            assert!(why.ends_with(&how), "{uses:?}: {why}");
            let fixed = do_what_it_says(&clash, false);
            // the same game, if the other one had been called like that from the beginning
            let calm = program(&game(uses, "OpenSpark", CODE)).id;
            assert_eq!((program(&fixed).id, made(&fixed)), (calm, 1.0), "{fixed:?}");

            // the same while the game runs. Whoever is there keeps the name, and the code finds nobody else
            let mut w = World::new(&game(uses, "Ember", CODE), Options::default()).unwrap();
            assert!(w.spawn("Main", "", 0).is_some() && w.tick(&[]));
            let there = (w.all("Spark"), w.hash());
            assert!(why.ends_with(&w.reload(&clash).unwrap_err().message));
            assert_eq!((w.all("Spark"), w.hash()), there);
            assert!(w.reload(&fixed).is_ok() && w.tick(&[]));
            assert_eq!((w.all("Spark"), w.all("OpenSpark")), (there.0, vec![]));

            // What was proposed before also compiles, and is another game. Only a game that runs would notice
            let turned = uses.map(|u| if u.starts_with("use fire") { "use fire with Flame as FireFlame" } else { u });
            if turned != uses && !uses.contains(&"use hats") {
                let turned = game(turned, "Spark", CODE);
                assert_ne!(program(&turned).id, calm);
                assert_eq!(made(&turned), left[1] as f32);
                assert!(w.reload(&turned).is_err())
            }

            // If no code says the name, it is still there for the host. So it stays with the same one, and there is nothing to
            // explain
            let quiet = game(uses, "Spark", "object Main { }\n");
            let (_, line) = how.split_once(", as in ").unwrap();
            let one_of_them = "would both be called Spark. Give one of them another name in this file, as in";
            assert!(wrong(&quiet).ends_with(&format!("{one_of_them} {line}")), "{uses:?}: {}", wrong(&quiet));
            let calm = program(&game(uses, "OpenSpark", "object Main { }\n")).id;
            assert_eq!(program(&do_what_it_says(&quiet, false)).id, calm)
        }
    }
}

/// Two have the same name in one file, and the code says it. Nobody can know who was meant, and either would do. So the message says
/// whom the name means after what it proposes. Whoever meant the other one can see that, and give that one the name.
#[test]
fn if_nobody_can_know_whom_a_name_means_the_message_says_it() {
    let own = looks_the_same("Spark", 3);
    for (uses, own, how, left) in [
        // both files have it
        (
            ["use sparks", "use open"],
            "",
            "Spark is in sparks.jk and in open.jk. Give one of them another name, as in \"use open with Spark as OpenSpark\". Then Spark in this file means the one in sparks.jk",
            1.0,
        ),
        (
            ["use open", "use sparks"],
            "",
            "Spark is in open.jk and in sparks.jk. Give one of them another name, as in \"use sparks with Spark as SparksSpark\". Then Spark in this file means the one in open.jk",
            2.0,
        ),
        // this file has given it to both
        (
            ["use fire with Flame as Spark", "use open with Lamp as Spark"],
            "",
            "Spark is Flame in fire.jk in this file, so Lamp in open.jk needs another name here, such as OpenLamp. Then Spark in this file means Flame in fire.jk",
            1.0,
        ),
        (
            ["use open with Lamp as Spark", "use fire with Flame as Spark"],
            "",
            "Spark is Lamp in open.jk in this file, so Flame in fire.jk needs another name here, such as FireFlame. Then Spark in this file means Lamp in open.jk",
            2.0,
        ),
        // it is also the name of something in this file
        (
            ["use fire with Flame as Spark", ""],
            &own,
            "there is an object Spark in this file, so Flame in fire.jk needs another name here, such as FireFlame. Then Spark in this file means the one in main.jk",
            3.0,
        ),
    ] {
        let game = |code: &str| {
            files(&[
                ("main.jk", &format!("{}\n{own}{code}", uses.join("\n"))),
                ("fire.jk", &looks_the_same("Flame", 1)),
                ("sparks.jk", &looks_the_same("Spark", 1)),
                ("open.jk", &(looks_the_same("Spark", 2) + &looks_the_same("Lamp", 2))),
            ])
        };
        let f = game(CODE);
        let why = wrong(&f);
        assert!(why.ends_with(&format!(": {how}")), "{why}");
        // the names for the host can still be in the way of each other. Those messages keep whom the name means
        let mut fixed = do_what_it_says(&f, false);
        while check(&fixed).is_err() {
            assert!(wrong(&fixed).contains("In this file, Spark means"), "{}", wrong(&fixed));
            fixed = do_what_it_says(&fixed, false)
        }
        assert_eq!(made(&fixed), left, "{fixed:?}");
        // if no code says the name, there is nothing to explain
        if let Err(e) = check(&game("object Main { }\n")) {
            assert!(!e.message.contains(". Then ") && !e.message.contains("In this file"), "{e:?}")
        }
        // it is the same in any other file
        let mut other = f.clone();
        other.0[0].0 = "arena.jk".into();
        other.0.insert(0, ("main.jk".into(), "use arena\nobject Start { }\n".into()));
        assert_eq!(wrong(&other).replace("arena.jk", "main.jk"), why)
    }
}

const MOVES: &str =
    "That puts magic.jk before dust.jk, so its objects act first, and old recordings do not fit. To keep the order,";

/// If only another file uses the one that somebody is in, the main file needs one more `use` before it can give them another name.
/// But the main file decides the order: what it does not name comes after everything that it names. So one more `use` can change who
/// acts first, and with it the number of the program. Then the message says so, and how to keep the order.
#[test]
fn another_name_can_change_who_acts_first() {
    let means = "In this file, Spark means Flame in fire.jk, so give the other one another name here";
    let one_of_them = "Give one of them another name in this file";
    // whether the main file says the name, and whether the other one is private
    for (field, private, how) in
        [("    spark: Spark?\n", "", means), ("", "", one_of_them), ("    spark: Spark?\n", "private ", one_of_them)]
    {
        let game = |wands: &str, spark: &str| {
            let main = turn("Main").replacen("{\n", &format!("{{\n{field}"), 1);
            files(&[
                ("main.jk", &format!("use fire with Flame as Spark\nuse wands\n{main}")),
                ("fire.jk", &turn("Flame")),
                ("wands.jk", &format!("{wands}{}", turn("Wand"))),
                ("dust.jk", &turn("Dust")),
                ("magic.jk", &format!("{private}{}", turn("Spark").replace("Spark", spark))),
            ])
        };
        let line = "as in \"use magic with Spark as MagicSpark\" at the end";
        // Another file comes before that one. With only this line, somebody else acts first
        let dust_first = "use dust\nuse magic\n";
        let clash = game(dust_first, "Spark");
        let why = wrong(&clash);
        assert!(why.ends_with(&format!("{how}, {line}. {MOVES} write \"use dust\" before it")), "{why}");
        // the same game, if that object had been called like that from the beginning
        let calm = game(dust_first, "MagicSpark");
        assert_eq!(turns(&calm), "flame wand main dust spark");
        let only_this = do_what_it_says(&clash, false);
        assert_eq!(turns(&only_this), "flame wand main spark dust");
        assert_ne!(program(&only_this).id, program(&calm).id);
        let with_both = do_what_it_says(&clash, true);
        assert_eq!((turns(&with_both), program(&with_both).id), (turns(&calm), program(&calm).id));

        // no other file comes before it, so at the end of the main file, everybody stays where they are. At the top, nobody would
        let magic_first = "use magic\nuse dust\n";
        let clash = game(magic_first, "Spark");
        let why = wrong(&clash);
        assert!(why.ends_with(&format!("{how}, {line}, so that the order stays as it is")), "{why}");
        let calm = game(magic_first, "MagicSpark");
        let fixed = do_what_it_says(&clash, false);
        assert_eq!((turns(&fixed), program(&fixed).id), (turns(&calm), program(&calm).id));
        let mut at_the_top = clash.clone();
        at_the_top.0[0].1.insert_str(0, "use magic with Spark as MagicSpark\n");
        assert_eq!(
            (&turns(&calm)[..], &turns(&at_the_top)[..]),
            ("flame wand main spark dust", "spark flame wand main dust")
        );
        assert_ne!(program(&at_the_top).id, program(&calm).id)
    }
}

/// The same goes for whoever says a name that is in a file that this one does not use yet.
#[test]
fn one_more_file_can_change_who_acts_first() {
    let says = |name: &str| turn(name).replacen("{\n", "{\n    spark: Spark?\n", 1);
    // what the main file uses, what the other files use, and who says it
    for (main, wands, hats, who, how, before, after) in [
        // the main file. That can only be at its end
        (
            "use wands\n",
            "use magic\nuse dust\n",
            "",
            "Main",
            "\"use magic\" at the end of this file to use it here, so that the order stays as it is".into(),
            "wand main magic dust",
            "wand main magic dust",
        ),
        (
            "use wands\n",
            "use dust\nuse magic\n",
            "",
            "Main",
            format!("\"use magic\" at the end of this file to use it here. {MOVES} write \"use dust\" before it"),
            "wand main dust magic",
            "wand main magic dust",
        ),
        // it is in a later round, and two files come before it
        (
            "use wands\n",
            "use hats\nuse dust\n",
            "use magic\n",
            "Main",
            format!(
                "\"use magic\" at the end of this file to use it here. {} write \"use hats\" and \"use dust\" before it",
                MOVES.replace("dust", "hats")
            ),
            "wand main hat dust magic",
            "wand main magic hat dust",
        ),
        // Another file, below what it uses already. The main file can still say the order
        (
            "use wands\nuse hats\n",
            "use dust\n",
            "use magic\n",
            "Wand",
            "\"use magic\" below \"use dust\" to use it here".into(),
            "wand hat main dust magic",
            "wand hat main dust magic",
        ),
        (
            "use wands\nuse hats\n",
            "",
            "use dust\nuse magic\n",
            "Wand",
            format!(
                "\"use magic\" at the top of this file to use it here. {MOVES} also write \"use dust\" and \"use magic\" at the end of the main file"
            ),
            "wand hat main dust magic",
            "wand hat main magic dust",
        ),
        // the main file names it itself, so nobody else can change its place
        (
            "use wands\nuse magic\nuse dust\n",
            "",
            "",
            "Wand",
            "\"use magic\" at the top of this file to use it here".into(),
            "wand magic dust main",
            "wand magic dust main",
        ),
    ] {
        let game = |who: &str| {
            let one = |name: &str| if name == who { says(name) } else { turn(name) };
            files(&[
                ("main.jk", &format!("{main}{}", one("Main"))),
                ("wands.jk", &format!("{wands}{}", one("Wand"))),
                ("hats.jk", &format!("{hats}{}", one("Hat"))),
                ("dust.jk", &turn("Dust")),
                ("magic.jk", &turn("Spark").replace("spark", "magic")),
            ])
        };
        let f = game(who);
        let why = wrong(&f);
        assert!(why.ends_with(&format!(": Spark is in magic.jk. Write {how}")), "{why}");
        assert_eq!(turns(&game("nobody")), before, "{why}");
        assert_eq!([false, true].map(|keep| turns(&do_what_it_says(&f, keep))), [after, before], "{why}")
    }

    // Parts do not act, but their order is in the number of the program too
    let game = |main: &str| {
        files(&[
            ("main.jk", &format!("use wands\n{main}")),
            ("wands.jk", "use dust\nuse magic\nobject Wand { spark: Spark\n dust: Dust }\n"),
            ("dust.jk", "part Dust { n = 1 }\n"),
            ("magic.jk", "part Spark { n = 1 }\n"),
        ])
    };
    let f = game("object Main { spark: Spark }\n");
    let how = MOVES.replace(", so its objects act first", "");
    let why = wrong(&f);
    assert!(why.ends_with(&format!(" to use it here. {how} write \"use dust\" before it")), "{why}");
    let kinds = |f: &Files| program(f).kinds.iter().map(|k| k.name.to_string()).collect::<Vec<_>>();
    let [only_this, with_both] = [false, true].map(|keep| do_what_it_says(&f, keep));
    assert_eq!((kinds(&only_this), kinds(&with_both)), (kinds(&game("object Main { }\n")), kinds(&only_this)));
    assert_ne!(program(&only_this).id, program(&with_both).id);
    // a file that has nothing but `use` in it moves nobody
    let mut f = game("object Main { spark: Spark }\n");
    f.0[2].1 = "use magic\n".into();
    f.0[1].1 = f.0[1].1.replace("\n dust: Dust", "");
    assert!(wrong(&f).ends_with(" to use it here, so that the order stays as it is"), "{}", wrong(&f));
    // two files have the name, so the message says which of them this one would use
    let mut f = game("object Main { spark: Spark }\n");
    f.0[2].1 += "part Spark { n = 1 }\n";
    let why = wrong(&f);
    let how = ": Spark is in dust.jk and in magic.jk. Write \"use dust\" at the end of this file to use the first one here, so";
    assert!(why.contains(how), "{why}")
}

/// One more file brings everything that is public in there. So it can settle other names as well that this file does not know yet.
/// That happens to whoever puts an object into a file of its own: the name of somebody who was next to it is not known there any
/// more. If the new file has somebody of that name too, the game would compile with that one.
#[test]
fn one_more_file_can_settle_other_names() {
    let door = |n: u32| format!("object Door {{ n = {n} }}\n");
    let wand = "object Wand { spark: Spark?\n door: Door? }\n";
    let magic = "object Spark { n = 1 }\n".to_string() + &door(2);
    let main = format!("use magic with Door as MagicDoor\n{}", door(1));
    let game = |main: &str, wand: &str| files(&[("main.jk", main), ("wand.jk", wand), ("magic.jk", &magic)]);
    let next_to_it = program(&game(&format!("{main}{wand}"), wand)).id;
    let f = game(&format!("{main}use wand\n"), wand);
    let how = "Spark is in magic.jk. Write \"use magic\" at the top of this file to use it here";
    let door = "Then Door in this file means the one in magic.jk";
    assert_eq!(wrong(&f), format!("wand.jk:1:22: {how}. {door}"));
    // whoever meant the other door can see that. This is the same game as before, and that is another one
    assert_ne!(program(&do_what_it_says(&f, false)).id, next_to_it);
    let right = game(&format!("{main}use wand\n"), &format!("use main\nuse magic with Door as MagicDoor\n{wand}"));
    assert_eq!(program(&right).id, next_to_it);
    // nobody else has a door, or this file knows one already. Then nobody could have been meant but that one
    let mut alone = f.clone();
    alone.0[0].1 = "use wand\nuse magic\nobject Main { }\n".into();
    assert_eq!(wrong(&alone), format!("wand.jk:1:22: {how}"));
    let known = game(&format!("{main}use wand\n"), &format!("use main\n{wand}"));
    assert_eq!(
        wrong(&known),
        format!("wand.jk:2:22: {}", how.replace("at the top of this file", "below \"use main\""))
    );

    // the main file needs several, and another file would have to come first
    let main = "use wands\nobject Main { a: Spark?\n b: Door?\n c: Gate?\n d: Lamp? }\n";
    let f = files(&[
        ("main.jk", main),
        ("wands.jk", "use dust\nuse magic\nuse town\nobject Wand { }\n"),
        ("dust.jk", "object Dust { }\nobject Gate { }\n"),
        ("magic.jk", &magic),
        ("town.jk", "part Door { }\npart Gate { }\npart Lamp { }\n"),
    ]);
    let why = wrong(&f);
    let names = "Then Door in this file means the one in magic.jk, and Gate the one in dust.jk";
    assert!(why.ends_with(&format!("write \"use dust\" before it. {names}")), "{why}")
}

/// A name that a message proposes is that of nobody in the game. Otherwise it would be in the way of somebody again, or the code
/// would mean somebody else by it.
#[test]
fn a_proposed_name_is_new() {
    let game = |uses: &str, more: &str| {
        files(&[
            ("main.jk", &format!("use fire with Flame as Spark\n{uses}\nuse more\nobject Main {{ mine: Spark? }}\n")),
            ("fire.jk", "object Flame { }\n"),
            ("open.jk", "object Spark { }\nobject Lamp { }\n"),
            ("more.jk", &format!("object More {{ }}\n{more}")),
        ])
    };
    for (uses, more, new) in [
        ("use open", "", "Spark as OpenSpark"),
        ("use open", "object OpenSpark { }", "Spark as OpenSpark2"),
        ("use open", "part OpenSpark { n = 1 }", "Spark as OpenSpark2"),
        ("use open", "private part OpenSpark { n = 1 }\npart OpenSpark2 { n = 1 }", "Spark as OpenSpark3"),
        ("use open with Lamp as OpenSpark", "", "Lamp as OpenSpark, Spark as OpenSpark2"),
    ] {
        let f = game(uses, more);
        assert!(wrong(&f).ends_with(&format!("as in \"use open with {new}\"")), "{}", wrong(&f));
        program(&do_what_it_says(&f, false));
    }
    // The name that is proposed first is the one that both have. So it needs another one
    let main = "use fire with Flame as OpenSpark\nuse open with Spark as OpenSpark\nobject Main { }\n";
    let f = files(&[("main.jk", main), ("fire.jk", "object Flame { }\n"), ("open.jk", "object Spark { }\n")]);
    assert!(wrong(&f).ends_with(", so Spark in open.jk needs another name here, such as OpenSpark2"), "{}", wrong(&f));
    program(&do_what_it_says(&f, false));
    // a name has 40 letters at most, also with a number
    let long = "Spark".repeat(8);
    let main = "use fire\nuse open\nobject Main { }\n";
    let [fire, open] =
        [format!("object {long} {{ }}\n"), format!("object {long} {{ }}\nobject Open{} {{ }}\n", &long[..36])];
    let f = files(&[("main.jk", main), ("fire.jk", &fire), ("open.jk", &open)]);
    assert!(wrong(&f).ends_with(&format!(" as Open{}2\"", &long[..35])), "{}", wrong(&f));
    program(&do_what_it_says(&f, false));
}

/// Everybody in a game in the order that the specification describes, read from the text and round by round: file, name, and whether
/// it is an object. This is not how the compiler does it.
fn in_order(f: &Files) -> Vec<(String, String, bool)> {
    let text = |file: &str| f.0.iter().find(|t| t.0 == file).map(|t| t.1.lines().collect::<Vec<_>>()).unwrap();
    let named = |line: &&str| line.strip_prefix("use ").map(|l| format!("{}.jk", l.split(' ').next().unwrap()));
    let thing = |file: &str, line: &&str| {
        let line = line.strip_prefix("private ").unwrap_or(line);
        let name = |l: &str| l.split(' ').next().unwrap().to_string();
        let object = line.strip_prefix("object ").map(|l| (file.to_string(), name(l), true));
        object.or(line.strip_prefix("part ").map(|l| (file.to_string(), name(l), false)))
    };
    let all_in = |file: &String| text(file).iter().filter_map(|l| thing(file, l)).collect::<Vec<_>>();
    let main = f.0[0].0.clone();
    let (mut all, mut round, mut seen) = (vec![], vec![], vec![main.clone()]);
    for line in text(&main) {
        all.extend(thing(&main, &line));
        if let Some(file) = named(&line) {
            all.extend(all_in(&file));
            seen.push(file.clone());
            round.push(file)
        }
    }
    while !round.is_empty() {
        let next = std::mem::take(&mut round);
        for file in next.iter().flat_map(|f| text(f).iter().filter_map(named).collect::<Vec<_>>()) {
            if !seen.contains(&file) {
                all.extend(all_in(&file));
                seen.push(file.clone());
                round.push(file)
            }
        }
    }
    all
}

/// An object or a part in a random game. Its number is its place among all, and it has a field with this number that nobody else has.
struct Thing {
    file: usize,
    name: &'static str,
    is_object: bool,
    is_private: bool,
}
const NAMES: [&str; 6] = ["main", "fire", "magic", "dust", "town", "hats"];
/// Random files that use each other, in which names are in the way of each other everywhere.
fn random(rng: &mut Rng) -> (Vec<Thing>, Files) {
    let mut all = vec![];
    for file in 0..NAMES.len() {
        for name in ["Spark", "Flame", "Door"] {
            if rng.below(if file == 0 { 6 } else { 3 }) == 0 {
                all.push(Thing { file, name, is_object: rng.below(5) > 1, is_private: rng.below(4) == 0 })
            }
        }
    }
    let mut uses: Vec<Vec<usize>> = vec![vec![]; NAMES.len()];
    // everybody is used by somebody who is there already
    let mut there = vec![0];
    for f in 1..NAMES.len() {
        uses[there[rng.below(there.len())]].push(f);
        there.push(f)
    }
    for f in 0..NAMES.len() {
        let mut more: Vec<usize> = (1..NAMES.len()).filter(|to| *to != f && !uses[f].contains(to)).collect();
        // the main file has fewer, because the order can only change among those that it does not name
        for _ in 0..rng.below(if f == 0 { 2 } else { 4 }).min(more.len()) {
            let to = more.remove(rng.below(more.len()));
            let at = rng.below(uses[f].len() + 1);
            uses[f].insert(at, to)
        }
    }
    // names that a file gives to others. Only the main file can give one to a private object, and that is for the host
    let mut given: BTreeMap<(usize, usize), &str> = BTreeMap::new();
    for f in 0..NAMES.len() {
        for (i, t) in all.iter().enumerate() {
            if uses[f].contains(&t.file) && (!t.is_private || f == 0 && t.is_object) && rng.below(4) == 0 {
                given.insert((f, i), ["Spark", "Flame", "Door", "Ember", "Gate", "MagicSpark"][rng.below(6)]);
            }
        }
    }
    // The code uses the field of whoever it means. If a name can only mean one, that is the one. Otherwise it could be each of
    // them, and nobody but whoever wrote it knows which
    let mut code = |f: usize| {
        let mut out = String::new();
        for name in ["Spark", "Flame", "Door", "Ember", "Gate"] {
            let has_it = |i: &usize| !given.contains_key(&(f, *i)) && all[*i].name == name;
            let who = |is_it: &dyn Fn(&usize) -> bool| (0..all.len()).filter(is_it).collect::<Vec<_>>();
            let here = who(&|i| all[*i].file == f && has_it(i) || given.get(&(f, *i)) == Some(&name));
            let open = who(&|i| here.contains(i) && (all[*i].file == f || !all[*i].is_private));
            let used = who(&|i| uses[f].contains(&all[*i].file) && !all[*i].is_private && has_it(i));
            let far = who(&|i| all[*i].name == name && !all[*i].is_private);
            let some = if !here.is_empty() {
                // What the file says itself comes first. But the name of an object can be new in the main file, and somebody of a
                // file that it uses can have had it before
                let objects = f == 0 && open.iter().chain(&used).all(|i| all[*i].is_object);
                [&open[..], if objects && !open.is_empty() { &used } else { &[] }].concat()
            } else if !used.is_empty() {
                used
            } else if far.iter().all(|i| !given.contains_key(&(f, *i))) {
                far
            } else {
                vec![]
            };
            if !some.is_empty() && rng.below(3) > 0 {
                let who = some[rng.below(some.len())];
                out += &format!("        for each it in all({name}) {{ n += it.mark_{who} }}\n")
            }
        }
        // a file can also have nothing but parts, or nothing but `use`
        let is_needed = f == 0 || !out.is_empty() || uses[f].is_empty() || rng.below(4) == 0;
        if is_needed {
            format!("object Code{f} {{\n    n = 0\n    on update {{\n{out}    }}\n}}\n")
        } else {
            String::new()
        }
    };
    let text = |f: usize| {
        let line = |to: &usize| {
            let with = given.iter().filter(|g| g.0.0 == f && all[g.0.1].file == *to);
            let with: Vec<String> = with.map(|((_, i), to)| format!("{} as {to}", all[*i].name)).collect();
            format!("use {}{}{}\n", NAMES[*to], if with.is_empty() { "" } else { " with " }, with.join(", "))
        };
        let thing = |(i, t): (usize, &Thing)| {
            let private = if t.is_private { "private " } else { "" };
            format!("{private}{} {} {{\n    mark_{i} = 1\n}}\n", if t.is_object { "object" } else { "part" }, t.name)
        };
        let things: String = all.iter().enumerate().filter(|t| t.1.file == f).map(thing).collect();
        (format!("{}.jk", NAMES[f]), uses[f].iter().map(line).collect::<String>() + &things + &code(f))
    };
    let files = Files((0..NAMES.len()).map(text).collect());
    (all, files)
}

/// Everything that the messages propose is done in random games, one after the other, until they compile. Nothing may be different
/// after that unless a message has said so: the order only changes in the way that it says, and if a name means somebody else than
/// whoever wrote the code had in mind, the message has said whom.
#[test]
fn nothing_else_changes_unless_the_message_says_so() {
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    let mut count: BTreeMap<&str, u32> = BTreeMap::new();
    for _ in 0..std::env::var("GAMES").map_or(2000, |n| n.parse().unwrap()) {
        let (all, first) = random(&mut rng);
        let mut game = first.clone();
        // whom a name means in a file, as the messages have said it
        let mut said: BTreeMap<(String, String), (String, String)> = BTreeMap::new();
        for step in 0.. {
            let e = match check(&game) {
                Err(e) if step < 80 => e,
                Err(_) => panic!("this never ends: {first:?}"),
                Ok(p) => {
                    // the order that is worked out here is the one that the compiler has
                    let objects = in_order(&game).into_iter().filter(|t| t.2);
                    let kinds: Vec<&str> = p.kinds.iter().map(|k| &*k.columns[0].name).collect();
                    let mark = |(file, name, _): (String, String, bool)| {
                        let is_it = |t: &Thing| format!("{}.jk", NAMES[t.file]) == file && t.name == name;
                        all.iter().position(is_it).map_or("n".into(), |i| format!("mark_{i}"))
                    };
                    assert_eq!(kinds, objects.map(mark).collect::<Vec<_>>(), "{game:?}");
                    break;
                }
            };
            let tell = || format!("step {step}: {e:?}\n{game:?}\n---- at first\n{first:?}");
            if e.message.contains("no mark_") {
                // Whoever wrote this had somebody else in mind. A message has said whom the name means now, and that is true
                let text = &mut game.0.iter_mut().find(|t| t.0 == e.file).unwrap().1;
                let line = text.lines().nth(e.at.line as usize - 1).unwrap().to_string();
                let name = line.split(['(', ')']).nth(1).unwrap().to_string();
                let (file, own) =
                    said.get(&(e.file.clone(), name)).unwrap_or_else(|| panic!("nobody said so: {e:?}\n{first:?}"));
                let i = all.iter().position(|t| format!("{}.jk", NAMES[t.file]) == *file && t.name == own).unwrap();
                let new = format!("{}.mark_{i} }}", line.split(".mark_").next().unwrap());
                assert_ne!(new, line, "that is not true: {e:?}\n{first:?}");
                *text = text.replace(&line, &new);
                *count.entry("a name means somebody else").or_default() += 1;
                continue;
            }
            // whom a name means from now on: the file, and the name there
            let mut say = |name: &str, whom: &str| {
                let own = whom.strip_prefix("the one in ").map(|file| (file.to_string(), name.to_string()));
                let whom = own.unwrap_or_else(|| whom.split_once(" in ").map(|(n, f)| (f.into(), n.into())).unwrap());
                said.insert((e.file.clone(), name.into()), whom);
            };
            if let Some((_, rest)) =
                e.message.split_once(" to use the first one here").and(e.message.split_once(" is in "))
            {
                let name = e.message.split(' ').next().unwrap();
                say(name, &format!("the one in {}", rest.split(' ').next().unwrap()))
            }
            if let Some((name, rest)) = e.message.split_once(". In this file, ").and_then(|m| m.1.split_once(" means "))
            {
                say(name, rest.split(", so give").next().unwrap())
            }
            if let Some((_, rest)) = e.message.split_once(". Then ") {
                let (name, rest) = rest.split_once(" in this file means ").unwrap_or_else(|| panic!("{}", tell()));
                let mut all = rest.split(", and ");
                say(name, all.next().unwrap());
                all.map(|more| more.split_once(' ').unwrap()).for_each(|(name, whom)| say(name, whom))
            }
            // The order, before and after. Every other time, what the message says about it is done as well
            let keep = rng.below(2) == 0;
            let next = do_what_it_says(&game, keep);
            let [before, after] = [&game, &next].map(in_order);
            let change = e.message.split_once("That puts ").map(|(_, rest)| {
                let (first, rest) = rest.split_once(" before ").unwrap();
                let (second, rest) = rest.split_once(", ").unwrap();
                (first.to_string(), second.to_string(), rest.starts_with("so its objects act first"))
            });
            if change.is_none() || keep {
                assert_eq!(before, after, "{}", tell())
            } else {
                let two = |objects: bool| {
                    let [a, b] = [&before, &after].map(|all| all.iter().filter(|t| t.2 || !objects).map(|t| &t.0));
                    a.zip(b).find(|(a, b)| a != b).map(|(a, b)| (b.clone(), a.clone(), objects))
                };
                assert_eq!(change, two(true).or(two(false)), "{}", tell())
            }
            let order = change.map(|(_, _, acts)| match (keep, acts) {
                (true, _) => "the order is kept",
                (_, true) => "other objects act first",
                (_, false) => "only another program",
            });
            let kinds =
                ["for the host", "needs another name here", "Give one of them another name, as in", "Write \"use "];
            let kind = kinds.into_iter().find(|k| e.message.contains(k)).unwrap_or_else(|| panic!("{}", tell()));
            order.into_iter().chain([kind]).for_each(|what| *count.entry(what).or_default() += 1);
            game = next
        }
    }
    println!("{count:#?}");
    assert!(count.values().filter(|n| **n > 100).count() >= 7, "{count:?}")
}
