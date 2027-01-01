//! What a message proposes if a name is in the way. Whoever does what it says should have changed nothing else: every name means
//! who it did, and everybody acts in the same order. If the compiler cannot know that, the message has to say what changes. Most
//! objects here look the same, so the wrong one would do as well, and only the message can tell.
use juke::syntax::Error;
use juke::{Event, Files, Options, Value, World, check::check, ir};
use std::collections::BTreeMap;

mod divide;
mod follow;
mod rules;
use divide::Rng;
use follow::do_what_it_says;
use rules::{Who, can_mean, in_order, library};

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

/// Several have a name, and the message gives another one to only one of them. As long as more than one is left after that, the name
/// still means nobody. So nothing says whom it means until that is true.
#[test]
fn as_long_as_several_are_left_a_name_means_nobody() {
    const FILES: [&str; 4] = ["ash", "bay", "elm", "fir"];
    let game = |main: &str, thing: &str, private: &str| {
        let mut all = files(&[("main.jk", main)]);
        for (i, file) in FILES.iter().enumerate() {
            let is_private = if *file == private { "private " } else { "" };
            all.0.push((format!("{file}.jk"), format!("{is_private}{}", looks_the_same(thing, i as u32 + 1))))
        }
        all
    };
    // two, three or four files have it, and each of them can be the first one
    for (n, first) in [(2, 0), (2, 1), (3, 0), (3, 1), (3, 2), (4, 0), (4, 3)] {
        let all: Vec<usize> = (first..first + n).map(|i| i % n).collect();
        let uses: String = all.iter().map(|i| format!("use {}\n", FILES[*i])).collect();
        let mut f = game(&format!("{uses}{CODE}"), "Spark", "");
        for left in (2..=n).rev() {
            let there: Vec<String> = all[..left].iter().map(|i| format!("{}.jk", FILES[*i])).collect();
            let last = FILES[all[left - 1]];
            let new = format!("{}{}Spark", last[..1].to_uppercase(), &last[1..]);
            let how = format!("of them another name, as in \"use {last} with Spark as {new}\"");
            let how = match left {
                2 => format!("Give one {how}. Then Spark in this file means the one in {}", there[0]),
                _ => format!("Give all but one {how}"),
            };
            assert_eq!(wrong(&f), format!("main.jk:{}:11: Spark is in {}. {how}", n + 2, there.join(" and in ")));
            f = do_what_it_says(&f, false)
        }
        assert_eq!(made(&f), first as f32 + 1.0, "{f:?}")
    }

    // This file has given it to three, or to two next to one of its own. Something private does not count, because the code here
    // cannot mean it
    let is_lamp = |new: &str| {
        let (file, name) = (new.to_lowercase(), format!("{new}Lamp"));
        format!("Spark is Lamp in ash.jk in this file, so Lamp in {file}.jk needs another name here, such as {name}")
    };
    let is_own = |new: &str| is_lamp(new).replace("Spark is Lamp in ash.jk", "there is an object Spark");
    let [then_lamp, then_own] =
        ["Lamp in ash.jk", "the one in main.jk"].map(|who| format!(". Then Spark in this file means {who}"));
    for (uses, own, private, steps, left) in [
        (&FILES[..3], "", "", vec![is_lamp("Bay"), is_lamp("Elm") + &then_lamp], 1.0),
        (&FILES[..], "", "", vec![is_lamp("Bay"), is_lamp("Elm"), is_lamp("Fir") + &then_lamp], 1.0),
        (&FILES[..3], "", "elm", vec![is_lamp("Bay") + &then_lamp, is_lamp("Elm")], 1.0),
        (&FILES[..3], "", "bay", vec![is_lamp("Bay"), is_lamp("Elm") + &then_lamp], 1.0),
        (&FILES[..2], "own", "", vec![is_own("Ash"), is_own("Bay") + &then_own], 9.0),
        (&FILES[..2], "own", "bay", vec![is_own("Ash") + &then_own, is_own("Bay")], 9.0),
    ] {
        let uses: String = uses.iter().map(|file| format!("use {file} with Lamp as Spark\n")).collect();
        let own = if own.is_empty() { String::new() } else { looks_the_same("Spark", 9) };
        for code in [CODE, "object Main { }\n"] {
            let mut f = game(&format!("{uses}{own}{code}"), "Lamp", private);
            for step in &steps {
                // if no code says the name, there is nothing to explain
                let how = if code == CODE { step } else { step.split(". Then ").next().unwrap() };
                let why = wrong(&f);
                assert!(why.ends_with(&format!(": {how}")), "{why}\n{how}");
                f = do_what_it_says(&f, false)
            }
            assert!(code != CODE || made(&f) == left, "{f:?}");
            program(&f);
        }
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

/// Somebody puts an object into a file of its own, and that one does not know yet whom its names have meant. What the message about
/// one of them proposes can settle another one as well. Then the game compiles, and a door is made, but not the same one as before.
/// So the message has to say whom that name means then. This looks at who is really there after a step.
#[test]
fn code_that_moves_can_have_meant_somebody_else() {
    let wand = "object Wand {\n    on update {\n        make Spark\n        make Door\n    }\n}\n";
    let magic = "use magic with Door as MagicDoor\n";
    for (uses, own, town, new_file) in [
        // only the old file calls that gate a door
        ("use town with Gate as Door\n", "", "object Gate { }\n", Some("use town with Gate as Door\n")),
        // the door is next to it, and nobody else can use it
        ("use town\n", "private object Door { }\n", "object Gate { }\n", None),
        ("use town\n", "object Door { }\n", "object Gate { }\n", Some("use main\n")),
        // another file has a door as well
        ("use town\n", "", "object Door { }\n", Some("use town\n")),
    ] {
        let game = |main: &str, wand: &str| {
            files(&[
                ("main.jk", &format!("{uses}{magic}{main}{own}object Main {{ }}\n")),
                ("wand.jk", wand),
                ("town.jk", town),
                ("magic.jk", "object Spark { }\nobject Door { }\n"),
            ])
        };
        let doors = |f: &Files| {
            let mut w = World::new(f, Options::default()).unwrap_or_else(|e| panic!("{e:?}\n{f:?}"));
            assert!(w.spawn("Wand", "", 0).is_some() && w.tick(&[]));
            (["Spark", "Door", "MagicDoor"].map(|name| w.all(name).len()), w)
        };
        let before = game(wand, wand);
        let (there, mut running) = doors(&before);
        assert_eq!(there, [1, 1, 0]);

        let moved = game("use wand\n", wand);
        let how = "Spark is in magic.jk. Write \"use magic\" at the top of this file to use it here";
        let then = "Then Door in this file means the one in magic.jk";
        assert_eq!(wrong(&moved), format!("wand.jk:3:14: {how}. {then}"));
        let followed = do_what_it_says(&moved, false);
        assert_eq!(doors(&followed).0, [1, 0, 1], "the message says so, and so it is");
        assert_ne!(program(&followed).id, program(&before).id);
        // a game that runs does not take the one for the other
        assert!(running.reload(&followed).is_err());

        // if the new file says what the old one has said, it is the same game as before
        if let Some(lines) = new_file {
            let right = game("use wand\n", &format!("{lines}{magic}{wand}"));
            assert_eq!((doors(&right).0, program(&right).id), (there, program(&before).id));
            assert!(running.reload(&right).is_ok())
        }
    }
}

/// One more file brings everything that is public in there. If the code says some of it and this file does not know that yet, the
/// message names all of that, also if nobody else in the game has such a name.
#[test]
fn one_more_file_can_settle_other_names() {
    let magic = "object Spark { }\nobject Door { }\nobject Gate { }\nprivate object Lamp { }\npart Key { n = 1 }\nobject Hat { }\n";
    for (says, then) in [
        ("", ""),
        ("Door", ". Then Door in this file means the one in magic.jk"),
        ("Gate Door Gate", ". Then Door and Gate in this file mean the ones in magic.jk"),
        // it is private in there, so the code can only have meant somebody else
        ("Lamp", ""),
        // this file knows one already, or has one itself. If two could be meant after that, the next message says so
        ("Key", ""),
        ("Hat", ""),
        // nobody has one
        ("Coin", ""),
        ("Key Door Lamp Hat Coin", ". Then Door in this file means the one in magic.jk"),
    ] {
        let fields = says.split_whitespace().enumerate().map(|(i, n)| format!("    f{i}: {n}?\n")).collect::<String>();
        let wand = format!("object Wand {{\n    spark: Spark?\n{fields}}}\npart Hat {{ n = 1 }}\n");
        let town = "use magic\nobject Key { }\n";
        let f = files(&[
            ("main.jk", "use wand\nobject Main { }\n"),
            ("wand.jk", &format!("use town\n{wand}")),
            ("town.jk", town),
            ("magic.jk", magic),
        ]);
        let how = "Write \"use magic\" below \"use town\" to use it here";
        assert_eq!(wrong(&f), format!("wand.jk:3:12: Spark is in magic.jk. {how}{then}"));
        // The same if all that is in the main file, where the object comes from. That one can have any name
        for (main, how) in [
            ("main", "Write \"use main\" below \"use town\" to use it here"),
            ("My game", "Call that file My_game.jk, and write \"use My_game\" at the top of this one"),
        ] {
            let f = files(&[
                (&format!("{main}.jk"), &format!("use wand\n{magic}")),
                ("wand.jk", &format!("use town\n{wand}")),
                ("town.jk", town.trim_start_matches("use magic\n")),
            ]);
            let then = then.replace("magic", main);
            assert_eq!(wrong(&f), format!("wand.jk:3:12: Spark is in {main}.jk. {how}{then}"))
        }
    }

    // The main file needs several, and another file would have to come first. That one can have such names too. If both have one, it
    // is unclear again
    let fields = "a: Spark?\n b: Door?\n c: Gate?\n d: Key?\n e: Lamp?";
    let f = files(&[
        ("main.jk", &format!("use wands\nobject Main {{ {fields} }}\n")),
        ("wands.jk", "use dust\nuse magic\nuse town\nobject Wand { }\n"),
        ("dust.jk", "object Dust { }\nobject Gate { }\nobject Key { }\n"),
        ("magic.jk", "object Spark { }\nobject Door { }\npart Key { n = 1 }\n"),
        ("town.jk", "part Door { }\npart Gate { }\npart Lamp { }\n"),
    ]);
    let (only_this, _) = MOVES.split_once(". To keep").unwrap();
    let only_this = format!("{only_this}. Then Door and Key in this file mean the ones in magic.jk");
    let both = "Key in this file could mean the one in dust.jk or the one in magic.jk";
    let with_both =
        format!("write \"use dust\" before it. Then Gate in this file means the one in dust.jk, and {both}");
    let how = "Write \"use magic\" at the end of this file to use it here";
    assert_eq!(
        wrong(&f),
        format!("main.jk:2:18: Spark is in magic.jk. {how}. {only_this}. To keep the order, {with_both}")
    );
    let why = wrong(&do_what_it_says(&f, true));
    assert!(why.contains(": Key is in dust.jk and in magic.jk. Give one of them another name"), "{why}")
}

/// A name that a message proposes is that of nobody in the game, and the code here does not say it yet. Otherwise it would be in the
/// way of somebody again, or the code would mean somebody else by it.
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
    // Code that comes from another file says it, and nobody knows here who that was. If that were the new name of the one in open.jk,
    // the code would mean that one, and nothing would say so
    for (uses, says, how) in [
        ("use fire with Flame as Spark\nuse open", "OpenSpark", "as in \"use open with Spark as OpenSpark2\""),
        ("use sparks\nuse open", "OpenSpark", "as in \"use open with Spark as OpenSpark2\""),
        ("use fire with Flame as Spark\nuse open with Lamp as Spark", "OpenLamp", "such as OpenLamp2"),
    ] {
        let main = format!("{uses}\nobject Main {{\n    mine: Spark?\n    other: {says}?\n}}\n");
        let f = files(&[
            ("main.jk", &main),
            ("fire.jk", "object Flame { }\n"),
            ("sparks.jk", "part Spark { }\n"),
            ("open.jk", "object Spark { }\nobject Lamp { }\n"),
        ]);
        assert!(wrong(&f).contains(how), "{}", wrong(&f));
        let mut fixed = do_what_it_says(&f, false);
        // the object in open.jk that is not in the way of the code can still be in the way for the host
        if wrong(&fixed).contains("for the host, ") {
            fixed = do_what_it_says(&fixed, false)
        }
        assert!(wrong(&fixed).ends_with(&format!(": there is no type called {says}")), "{}", wrong(&fixed))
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

/// The names that the code in a file says, in lines that are made for that.
fn said_in(text: &str) -> Vec<&str> {
    text.lines().filter_map(|l| l.trim().strip_prefix("for each it in all(")?.split(')').next()).collect()
}
/// Whom names mean after somebody has done what a message says, as it says it. If that is several, it says that they could.
fn says(message: &str, keep_the_order: bool) -> BTreeMap<String, Vec<Who>> {
    let mut all = BTreeMap::new();
    if let Some((first, _)) = message.split_once(". Write \"use ") {
        // the one that the message is about
        let (name, files) = first.split_once(" is in ").unwrap();
        all.insert(name.to_string(), vec![(files.split(' ').next().unwrap().to_string(), name.to_string())]);
    }
    let (first, order) = message.split_once(". To keep the order, ").unwrap_or((message, ""));
    for part in [first, if keep_the_order { order } else { "" }] {
        for one in part.split_once(". Then ").iter().flat_map(|p| p.1.split(", and ")) {
            let (names, who) = one.split_once(" in this file ").unwrap_or_else(|| panic!("{message}"));
            let could = who.strip_prefix("could mean ");
            let who = could
                .or(who.strip_prefix("means "))
                .or(who.strip_prefix("mean "))
                .unwrap_or_else(|| panic!("{message}"));
            for name in names.split(" and ") {
                let whom = |one: &str| {
                    let (own, file) = one.split_once(" in ").unwrap();
                    (file.to_string(), if own.starts_with("the one") { name } else { own }.to_string())
                };
                let whom: Vec<Who> = who.split(" or ").map(whom).collect();
                assert_eq!(could.is_some(), whom.len() > 1, "{message}");
                all.insert(name.to_string(), whom);
            }
        }
    }
    all
}

const NAMES: [&str; 6] = ["main", "fire", "magic", "dust", "town", "hats"];
/// Random files that use each other, in which names are in the way of each other everywhere. All things look the same, but each has
/// a field with its own number as well.
fn random(rng: &mut Rng) -> Files {
    // file, name, whether it is an object, and whether it is private
    let mut all: Vec<(usize, &str, bool, bool)> = vec![];
    for file in 0..NAMES.len() {
        for name in ["Spark", "Flame", "Door"] {
            if rng.below(if file == 0 { 6 } else { 3 }) == 0 {
                all.push((file, name, rng.below(5) > 1, rng.below(4) == 0))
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
    // The names that the code says, and that a file gives to others. Some of them are like the ones that messages propose
    const SAID: [&str; 7] = ["Spark", "Flame", "Door", "Ember", "Gate", "MagicSpark", "FireDoor"];
    let mut text = |f: usize| {
        let mut out = String::new();
        for to in &uses[f] {
            let mut with = vec![];
            for (_, name, is_object, is_private) in all.iter().filter(|t| t.0 == *to) {
                // only the main file can give a name to a private object, and that is for the host
                if (!is_private || f == 0 && *is_object) && rng.below(4) == 0 {
                    with.push(format!("{name} as {}", SAID[rng.below(SAID.len())]))
                }
            }
            let with = if with.is_empty() { String::new() } else { format!(" with {}", with.join(", ")) };
            out += &format!("use {}{with}\n", NAMES[*to])
        }
        for (i, (_, name, is_object, is_private)) in all.iter().enumerate().filter(|t| t.1.0 == f) {
            let word =
                if *is_private { "private " } else { "" }.to_string() + if *is_object { "object" } else { "part" };
            out += &format!("{word} {name} {{\n    left = 1\n    mark_{i} = 1\n}}\n")
        }
        let code: Vec<&str> = SAID.into_iter().filter(|_| rng.below(3) == 0).collect();
        let code: String =
            code.iter().map(|n| format!("        for each it in all({n}) {{ n += it.left }}\n")).collect();
        // a file can also have nothing but parts, or nothing but `use`
        if f == 0 || !code.is_empty() || uses[f].is_empty() || rng.below(4) == 0 {
            out += &format!("object Code{f} {{\n    n = 0\n    on update {{\n{code}    }}\n}}\n")
        }
        (format!("{}.jk", NAMES[f]), out)
    };
    Files((0..NAMES.len()).map(&mut text).collect())
}

/// Which files there are in `with_libraries`. Everybody can use what stands next to them, and the `main.jk` of a library that is further
/// down. In the second one, most of the order is a matter of the library.
const PLACES: [&[(&str, usize)]; 2] = [
    &[
        ("main", 0),
        ("fire", 0),
        ("hats", 0),
        ("libraries/magic/main", 1),
        ("libraries/magic/dust", 1),
        ("libraries/magic/more/spell", 1),
        ("libraries/town/main", 2),
        ("libraries/town/gate", 2),
        ("libraries/wind/main", 3),
        ("libraries/wind/air", 3),
    ],
    &[
        ("main", 0),
        ("libraries/magic/main", 1),
        ("libraries/magic/dust", 1),
        ("libraries/magic/more/spell", 1),
        ("libraries/magic/more/wand", 1),
        ("libraries/magic/hats", 1),
        ("libraries/magic/ring", 1),
        ("libraries/magic/book", 1),
        ("libraries/wind/main", 2),
    ],
];
/// The same as `random` with libraries. They use each other, and some are only there because another one needs them.
fn with_libraries(rng: &mut Rng) -> Files {
    let places = PLACES[rng.below(2)];
    let is_main = |f: usize| places[f].0.ends_with("main");
    let can_name = |f: usize, to: usize| {
        let (here, there) = (places[f].1, places[to].1);
        f != to && (here == there || here < there && is_main(to))
    };
    let mut all: Vec<(usize, &str, bool, bool)> = vec![];
    for file in 0..places.len() {
        for name in ["Spark", "Flame", "Door"] {
            if rng.below(if file == 0 { 6 } else { 4 }) == 0 {
                all.push((file, name, rng.below(5) > 1, rng.below(5) == 0))
            }
        }
    }
    let mut uses: Vec<Vec<usize>> = vec![vec![]; places.len()];
    for f in 1..places.len() {
        let there: Vec<usize> = (0..f).filter(|x| can_name(*x, f)).collect();
        uses[there[rng.below(there.len())]].push(f)
    }
    for f in 0..places.len() {
        let mut more: Vec<usize> = (1..places.len()).filter(|to| can_name(f, *to) && !uses[f].contains(to)).collect();
        for _ in 0..rng.below(if is_main(f) { 2 } else { 3 }).min(more.len()) {
            uses[f].push(more.remove(rng.below(more.len())))
        }
    }
    const SAID: [&str; 7] = ["Spark", "Flame", "Door", "Ember", "Gate", "DustSpark", "MagicDoor"];
    // what the `main.jk` of a library calls the objects in there. The main file of the game goes by that
    let mut outside: BTreeMap<usize, &str> = BTreeMap::new();
    let mut texts = vec![String::new(); places.len()];
    for f in (0..places.len()).rev() {
        let mut lines = vec![];
        for to in &uses[f] {
            let mut with: Vec<(&str, &str)> = vec![];
            for (i, (file, name, is_object, is_private)) in all.iter().enumerate() {
                let is_next_door = places[f].1 == places[*to].1;
                let name = if is_next_door || file == to { *name } else { outside.get(&i).copied().unwrap_or(name) };
                // code can use it, or a main file says what others call it
                let can_be = if file == to {
                    !is_private || *is_object && (f == 0 || is_next_door && is_main(f))
                } else {
                    f == 0 && !is_next_door && places[*file].1 == places[*to].1 && *is_object
                };
                if can_be && with.iter().all(|w| w.0 != name) && rng.below(4) == 0 {
                    let new = SAID[rng.below(SAID.len())];
                    with.push((name, new));
                    if f > 0 && is_next_door && is_main(f) {
                        outside.insert(i, new);
                    }
                }
            }
            let with: Vec<String> = with.iter().map(|(from, to)| format!("{from} as {to}")).collect();
            let with = if with.is_empty() { String::new() } else { format!(" with {}", with.join(", ")) };
            let path = places[*to].0.trim_start_matches("libraries/");
            lines.push(match path.split_once('/') {
                Some((_, rest)) if places[f].1 == places[*to].1 => format!("use {rest}{with}\n"),
                Some((library, _)) => format!("use library {library}{with}\n"),
                None => format!("use {path}{with}\n"),
            })
        }
        for (i, (_, name, is_object, is_private)) in all.iter().enumerate().filter(|t| t.1.0 == f) {
            let word =
                if *is_private { "private " } else { "" }.to_string() + if *is_object { "object" } else { "part" };
            lines.push(format!("{word} {name} {{\n    left = 1\n    mark_{i} = 1\n}}\n"))
        }
        let code: Vec<&str> = SAID.into_iter().filter(|_| rng.below(4) == 0).collect();
        let code: String =
            code.iter().map(|n| format!("        for each it in all({n}) {{ n += it.left }}\n")).collect();
        if f == 0 || !code.is_empty() || lines.is_empty() || rng.below(4) == 0 {
            lines.push(format!("object Code{f} {{\n    n = 0\n    on update {{\n{code}    }}\n}}\n"))
        }
        // from top to bottom, a main file decides the order, and everybody stands somewhere in it
        while !lines.is_empty() {
            texts[f] += &lines.remove(rng.below(lines.len()))
        }
    }
    Files(places.iter().zip(texts).map(|(p, text)| (format!("{}.jk", p.0), text)).collect())
}

#[test]
fn nothing_else_changes_unless_the_message_says_so() {
    let count = follow_everything(&random);
    assert!(count.values().filter(|n| **n > 50).count() >= 11, "{count:?}")
}
/// A change in the order of a library is put right in its `main.jk`, and a change between libraries in the main file of the game.
#[test]
fn nothing_else_changes_with_libraries_either() {
    let count = follow_everything(&with_libraries);
    for what in ["inside of a library", "outside of a library", "a circle", "the order is kept by a library"] {
        assert!(count[what] > 10, "{what}: {count:?}")
    }
    assert!(count.values().filter(|n| **n > 50).count() >= 11, "{count:?}")
}
/// Everything that the messages propose is done in random games, one after the other, until they compile. Each time, this looks at
/// every name that the code of any file says, and at the order, before and after:
///
/// - A name that could only mean one still means that one. Another file can be in the way for a while, and then the game does not
///   compile. But what the next messages propose leads back to the same one.
/// - If nobody knew whom a name means, and now it can only mean one, the message has said whom.
/// - Everything that the message says about names and about the order is true.
fn follow_everything(random: &dyn Fn(&mut Rng) -> Files) -> BTreeMap<&'static str, u32> {
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    let mut count: BTreeMap<&str, u32> = BTreeMap::new();
    for _ in 0..std::env::var("GAMES").map_or(2000, |n| n.parse().unwrap()) {
        let first = random(&mut rng);
        let mut game = first.clone();
        // whom a name in a file could only mean at some time
        let mut meant: BTreeMap<(String, String), Who> = BTreeMap::new();
        for step in 0.. {
            assert!(step < 200, "this never ends: {first:?}");
            let Err(e) = check(&game) else { break };
            let tell = || format!("step {step}: {e:?}\n{game:?}\n---- at first\n{first:?}");
            let kinds = [
                ("for the host, ", "for the host"),
                ("outside of this library, ", "outside of a library"),
                (" needs another name here, such as ", "one name for two in a file"),
                (". Give one of them another name, as in ", "two files have it"),
                (". Give all but one of them another name, as in ", "more files have it"),
                (". Write \"use ", "one more file"),
            ];
            let Some((_, kind)) = kinds.into_iter().find(|k| e.message.contains(k.0)) else {
                // Nothing is proposed, because nobody can have this name here. So the code does not say it any more
                let text = &mut game.0.iter_mut().find(|t| t.0 == e.file).unwrap().1;
                let line = text.lines().nth(e.at.line as usize - 1).unwrap().to_string();
                let new = match line.split_once(" with ") {
                    None if line.contains(" in all(") => String::new(),
                    // the library calls somebody something else since then, or there was never anybody of this name for others
                    Some((path, with)) => {
                        let at = e.at.col as usize - 1 - path.len() - " with ".len();
                        let gone = with[at..].split(',').next().unwrap();
                        let rest: Vec<&str> = with.split(", ").filter(|w| *w != gone).collect();
                        *count.entry("nobody has that name outside").or_default() += 1;
                        if rest.is_empty() { format!("{path}\n") } else { format!("{path} with {}\n", rest.join(", ")) }
                    }
                    _ => panic!("{e:?}\n{first:?}"),
                };
                let border = [(" is inside of the library ", "inside of a library"), (" in a circle", "a circle")];
                for (_, what) in border.into_iter().filter(|b| e.message.contains(b.0)) {
                    *count.entry(what).or_default() += 1
                }
                *text = text.replacen(&(line + "\n"), &new, 1);
                continue;
            };
            *count.entry(kind).or_default() += 1;
            // every other time, what the message says about the order is done as well
            let keep = rng.below(2) == 0;
            let next = do_what_it_says(&game, keep);

            // whom a name means already, as the reason why the other one gets another name
            if let Some((name, rest)) = e.message.split_once(". In this file, ").and_then(|m| m.1.split_once(" means "))
            {
                let [(file, own)] = &can_mean(&game, &e.file, name)[..] else { panic!("{}", tell()) };
                let whom = [format!("{own} in {file}, so give"), format!("the one in {file}, so give")];
                assert!(rest.starts_with(&whom[usize::from(own == name)]), "{}", tell());
                *count.entry("said whom it means already").or_default() += 1
            }
            let said = says(&e.message, keep);
            for (name, whom) in &said {
                let now = can_mean(&next, &e.file, name);
                assert_eq!(&now, whom, "{name} in {} does not mean what the message says. {}", e.file, tell());
                *count.entry(if whom.len() > 1 { "said to be unclear" } else { "said whom it means" }).or_default() += 1
            }
            for (file, text) in &game.0 {
                for name in said_in(text) {
                    let [before, after] = [&game, &next].map(|f| can_mean(f, file, name));
                    let place = (file.clone(), name.to_string());
                    if let [one] = &before[..] {
                        meant.insert(place.clone(), one.clone());
                    }
                    if let Some(one) = meant.get(&place) {
                        assert!(after.contains(one), "{name} in {file} meant {one:?}, and now {after:?}. {}", tell());
                        let count = count.entry("in the way for a while").or_default();
                        *count += u32::from(before.len() > 1 && after.len() == 1)
                    } else if let [_] = &after[..] {
                        let said = said.get(name).filter(|_| *file == e.file);
                        assert_eq!(said, Some(&after), "nobody says whom {name} in {file} means now. {}", tell())
                    }
                }
            }

            let [before, after] = [&game, &next].map(in_order);
            let change = e.message.split_once("That puts ").map(|(_, rest)| {
                let (first, rest) = rest.split_once(" before ").unwrap();
                let (second, rest) = rest.split_once(", ").unwrap();
                (first.to_string(), second.to_string(), rest.starts_with("so its objects act first"))
            });
            if change.is_none() || keep {
                assert_eq!(before, after, "{}", tell())
            } else {
                // from outside, a library is one file
                let show = |file: &str, other: &str| match library(file) {
                    Some(l) if library(other) != Some(l) => format!("the library {l}"),
                    _ => file.to_string(),
                };
                let two = |objects: bool| {
                    let [a, b] = [&before, &after].map(|all| all.iter().filter(|t| t.2 || !objects).map(|t| &t.0));
                    a.zip(b).find(|(a, b)| a != b).map(|(a, b)| (show(b, a), show(a, b), objects))
                };
                assert_eq!(change, two(true).or(two(false)), "{}", tell())
            }
            if let Some((_, _, acts)) = change {
                let order =
                    [["only another program", "other objects act first"][usize::from(acts)], "the order is kept"];
                *count.entry(order[usize::from(keep)]).or_default() += 1;
                if keep && e.message.contains(" at the end of libraries/") {
                    *count.entry("the order is kept by a library").or_default() += 1
                }
            }
            game = next
        }

        // Now it compiles, and the compiler means the same by every name as this test, and has the same order
        let mark = |file: &str, name: &str| {
            let text = &game.0.iter().find(|t| t.0 == file).unwrap().1;
            let own = text
                .lines()
                .skip_while(|l| !l.contains(&format!("object {name} {{")) && !l.contains(&format!("part {name} {{")));
            own.take(3)
                .find_map(|l| l.trim().split(' ').next().filter(|w| w.starts_with("mark_")))
                .unwrap_or("n")
                .to_string()
        };
        let mut exact = game.clone();
        for (file, text) in &mut exact.0 {
            for name in said_in(&text.clone()) {
                let [(of, own)] = &can_mean(&game, file, name)[..] else {
                    panic!("{name} in {file} is unclear: {game:?}")
                };
                let line = |field: &str| format!("all({name}) {{ n += it.{field} }}");
                *text = text.replace(&line("left"), &line(&mark(of, own)))
            }
        }
        let objects = in_order(&game).into_iter().filter(|t| t.2).map(|(file, name, _)| mark(&file, &name));
        let kinds = program(&exact).kinds;
        let kinds = kinds
            .iter()
            .map(|k| k.columns.iter().find(|c| c.name.starts_with("mark_")).map_or("n".into(), |c| c.name.to_string()));
        assert!(kinds.eq(objects), "{game:?}");
        *count.entry("games").or_default() += 1
    }
    println!("{count:#?}");
    count
}
