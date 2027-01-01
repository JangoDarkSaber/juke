//! Libraries: what `use library weather` means, who can use what in there, the order of a game with libraries, what the host calls
//! their objects, and what a running game does if one of them is edited.
use juke::names::{Names, Past, Somebody};
use juke::syntax::Error;
use juke::{Event, Files, Options, Value, World, check, check::check, files::uses, files::uses_in, ir};
use std::collections::{BTreeMap, BTreeSet};

mod divide;
mod follow;
mod rules;
mod shelf;
mod twins;
use divide::Rng;
use follow::do_what_it_says;
use rules::{for_the_host, in_order, reached};
use shelf::{For, Shelf, Way};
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
fn wrong(f: &Files) -> String {
    let Err(Error { file, at, message }) = check(f) else { panic!("this should not compile: {f:?}") };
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
/// Everything about a program that decides what becomes of it, without the lines that it comes from.
fn what_it_does(p: &ir::Program) -> String {
    let ir::Program { kinds, funs, texts, rows, vectors, names_parts, at_once, id, lines: _, names: _ } = p;
    let form = format!("{:?}", (kinds, funs, texts, rows, vectors, names_parts, at_once, id));
    let mut parts = form.split("line: ");
    let first = parts.next().unwrap().to_string();
    parts.fold(first, |out, p| out + "line" + p.trim_start_matches(|c: char| c.is_ascii_digit()))
}

/// `library` is a name like any other, and a file can be called that. With a name behind it, in the same line, it means a library.
#[test]
fn use_library_means_two_things() {
    // the library and the two files all have something of the same name, and `n` says whose it is
    let game = |line: &str, name: &str| {
        files(&[
            ("game.jk", &format!("{line}\nobject Game {{ it: {name} }}\n")),
            ("library.jk", "part Foo { n = 1 }\npart Wet { n = 1 }\n"),
            ("weather.jk", "part Foo { n = 2 }\npart Wet { n = 2 }\n"),
            ("libraries/weather/main.jk", "part Foo { n = 3 }\npart Wet { n = 3 }\n"),
            ("library/weather.jk", "part Foo { n = 4 }\npart Wet { n = 4 }\n"),
        ])
    };
    for (line, name, file, n) in [
        ("use library", "Foo", "library.jk", 1.0),
        ("use library with Foo as Bar", "Bar", "library.jk", 1.0),
        ("use library weather", "Wet", "libraries/weather/main.jk", 3.0),
        ("use library weather with Wet as Damp", "Damp", "libraries/weather/main.jk", 3.0),
        ("use library/weather", "Wet", "library/weather.jk", 4.0),
        ("use weather", "Wet", "weather.jk", 2.0),
        ("  use   library   weather  // rain", "Wet", "libraries/weather/main.jk", 3.0),
        // it is a name also if only a part of it is that word
        ("use library\nuse library weather with Wet as Damp, Foo as Bar", "Damp", "library.jk", 3.0),
    ] {
        let f = game(line, name);
        assert_eq!(uses(&f.0[0].1)[0], file, "{line}");
        let mut w = World::new(&f, Options::default()).unwrap_or_else(|e| panic!("{line}: {e:?}"));
        let it = w.spawn("Game", "", 0).unwrap();
        assert_eq!(w.get(it, "it.n"), Some(Value::Num(n)), "{line}")
    }
    // every word can be the name of a library but `with`, because that one says what comes next
    for name in ["if", "object", "use", "as", "library", "part", "_rain2"] {
        let f = files(&[
            ("game.jk", &format!("use library {name} with Wet as Damp\nobject Game {{ it: Damp }}\n")),
            (&format!("libraries/{name}/main.jk"), "part Wet { n = 1 }\n"),
        ]);
        program(&f);
    }
    // it stays a name everywhere else
    program(&files(&[("game.jk", "object library {\n    library = 1\n    on update { library += 1 }\n}\n")]));

    let one_word = "a library is named with one word, as in use library weather";
    let only_as_one = "what is in the folder libraries can only be used as a library, as in use library weather";
    for (line, why) in [
        ("use library weather/clouds", format!("1:5: {one_word}")),
        ("use library weather.jk", format!("1:5: {one_word}")),
        ("use library \"weather\"", format!("1:5: {one_word}")),
        ("use library \"with\"", format!("1:5: {one_word}")),
        ("use library weather wind", "1:21: this line should end here, but there is more: wind".into()),
        ("use library weather with", "1:25: expected a name, but found the end of the line".into()),
        ("use libraries/weather", format!("1:5: {only_as_one}")),
        ("use libraries/weather/main", format!("1:5: {only_as_one}")),
        ("use libraries/weather/clouds with Wet as Damp", format!("1:5: {only_as_one}")),
    ] {
        let why_not = wrong(&game(line, "Wet"));
        assert_eq!(why_not, format!("game.jk:{why}"), "{line}");
        // and nobody looks for a file because of it
        let is_a_line = !why.contains(one_word) && !why.contains(only_as_one) && !why.contains("there is more");
        assert_eq!(uses(line).len(), usize::from(is_a_line), "{line}")
    }
}

/// From outside, only the `main.jk` of a library is open, and no path leads around it: not in the game, not in the library, and not from
/// one library into another one.
#[test]
fn no_path_leads_around_the_border() {
    let f = files(&[
        ("game.jk", "use library weather\nobject Game { wet: Wet }\n"),
        ("farm.jk", "part Farm { n = 1 }\n"),
        ("libraries/weather/main.jk", "use clouds\npart Wet { n = 1 }\n"),
        ("libraries/weather/clouds.jk", "use more/rain\npart Sky { n = 1 }\n"),
        ("libraries/weather/more/rain.jk", "use main\npart Rain { n = 1 }\n"),
        ("libraries/wind/main.jk", "part Wind { n = 1 }\n"),
        ("libraries/wind/gusts.jk", "part Gust { n = 1 }\n"),
        ("libraries/loose.jk", "part Loose { n = 1 }\n"),
    ]);
    program(&f);
    let only_as_one = |library: &str| {
        format!("what is in the folder libraries can only be used as a library, as in use library {library}")
    };
    let not_there = |file: &str| {
        format!(
            "there is no file called libraries/weather/{file}. A library only finds its own files and other libraries"
        )
    };
    let clouds = "libraries/weather/clouds.jk";
    for (file, line, why) in [
        // out of the game
        ("game.jk", "use libraries/weather/clouds", only_as_one("weather")),
        ("game.jk", "use libraries/weather/more/rain", only_as_one("weather")),
        ("game.jk", "use libraries/loose", only_as_one("loose")),
        (
            "game.jk",
            "use library loose",
            "there is no library called loose. Its main file would be libraries/loose/main.jk".into(),
        ),
        ("game.jk", "use weather/clouds", "there is no file called weather/clouds.jk".into()),
        // out of a library, into the game and into another library
        (clouds, "use farm", not_there("farm.jk")),
        (clouds, "use game", not_there("game.jk")),
        (clouds, "use libraries/wind/gusts", only_as_one("wind")),
        (clouds, "use wind/main", not_there("wind/main.jk")),
        // paths begin in the folder of the library, and not in that of the file
        ("libraries/weather/more/rain.jk", "use rain", not_there("rain.jk")),
        // a library knows what is in it
        (
            clouds,
            "use library weather",
            "this file is in the library weather itself, so it names the others in there one by one, as in use main"
                .into(),
        ),
        (
            "libraries/weather/main.jk",
            "use library weather",
            "a file knows what is in it, so it does not use itself".into(),
        ),
        ("libraries/weather/main.jk", "use main", "a file knows what is in it, so it does not use itself".into()),
    ] {
        let mut bad = f.clone();
        bad.0.iter_mut().find(|t| t.0 == file).unwrap().1 += &format!("{line}\n");
        let n = bad.0.iter().find(|t| t.0 == file).unwrap().1.lines().count();
        let why_not = wrong(&bad);
        assert!([1, 5].iter().any(|col| why_not == format!("{file}:{n}:{col}: {why}")), "{line}: {why_not}")
    }
    for (line, it) in [("use library weather", "the library weather"), ("use farm", "farm")] {
        let twice = with(&f, "game.jk", "use library weather\n", &format!("use library weather\nuse farm\n{line}\n"));
        assert_eq!(wrong(&twice), format!("game.jk:3:1: this file uses {it} already"))
    }
    // a folder of that name is only special in one place, and a file of that name nowhere
    program(&files(&[
        (
            "game.jk",
            "use town/libraries/weather/clouds\nuse libraries\nobject Game {\n    sky: Sky\n    shelf: Shelf\n}\n",
        ),
        ("town/libraries/weather/clouds.jk", "part Sky { n = 1 }\n"),
        ("libraries.jk", "part Shelf { n = 1 }\n"),
    ]));
    // what nobody names is not in the game, so it can be anything
    let with_more = with(&f, "libraries/wind/gusts.jk", "part Gust { n = 1 }", "part Gust {");
    assert_eq!(format!("{:?}", program(&with_more)), format!("{:?}", program(&f)))
}

/// Two libraries that need each other could only be used together, so they would be one. Files in one library can need each other.
#[test]
fn libraries_cannot_need_each_other() {
    let why = "Libraries cannot use each other in a circle, because those that need each other are one";
    let library = |uses: &str, name: &str| format!("{uses}part {name} {{ n = 1 }}\n");
    // the line that is wrong can be in any file of a library, and libraries that only lead to the circle are fine
    let f = files(&[
        ("game.jk", "use library sky\nobject Game { }\n"),
        ("libraries/sky/main.jk", &library("use library weather\n", "Sky")),
        ("libraries/weather/main.jk", &library("use library sound\nuse clouds\n", "Wet")),
        ("libraries/weather/clouds.jk", &library("use main\nuse library wind\n", "Cloud")),
        ("libraries/wind/main.jk", &library("use gusts\n", "Wind")),
        ("libraries/wind/gusts.jk", &library("use main\n", "Gust")),
        ("libraries/sound/main.jk", &library("", "Sound")),
    ]);
    program(&f);
    let close = |library: &str| {
        with(&f, "libraries/wind/gusts.jk", "use main\n", &format!("use main\nuse library {library}\n"))
    };
    let two = "libraries/weather/clouds.jk:2:1: weather uses wind, and wind uses weather";
    assert_eq!(wrong(&close("weather")), format!("{two}. {why}"));
    let three = "libraries/sky/main.jk:1:1: sky uses weather, weather uses wind, and wind uses sky";
    assert_eq!(wrong(&close("sky")), format!("{three}. {why}"));
    program(&close("sound"));
    // that is so for a library by itself as well
    let mut alone = close("weather");
    alone.0.rotate_left(2);
    assert_eq!(alone.0[0].0, "libraries/weather/main.jk");
    let Err(e) = check::library(&alone) else { panic!("this is a circle") };
    assert_eq!(
        (&*e.file, e.at.line, e.message),
        ("libraries/weather/clouds.jk", 2, format!("weather uses wind, and wind uses weather. {why}"))
    );
    // somebody has a name that only a library knows that needs this one
    let named = with(&f, "libraries/wind/gusts.jk", "n = 1", "wet: Wet?");
    let round = "Libraries cannot use each other in a circle";
    assert_eq!(
        wrong(&named),
        format!("libraries/wind/gusts.jk:2:18: Wet is in libraries/weather/main.jk, and weather uses wind. {round}")
    );
    // a long chain is no circle, and a shared one is none either
    let chain = |last: &str| {
        let mut all = vec![("game.jk".to_string(), "use library l0\nobject Game { }\n".to_string())];
        for i in 0..200 {
            let uses = if i < 199 { format!("use library l{}\nuse library l199\n", i + 1) } else { last.to_string() };
            let uses = uses.replace("use library l199\nuse library l199\n", "use library l199\n");
            all.push((format!("libraries/l{i}/main.jk"), format!("{uses}part P{i} {{ n = 1 }}\n")))
        }
        Files(all)
    };
    program(&chain(""));
    // everybody in the chain uses the last one, so that one is read long before the one that it uses itself
    let message = wrong(&chain("use library l198\n"));
    assert_eq!(message, format!("libraries/l199/main.jk:1:1: l199 uses l198, and l198 uses l199. {why}"))
}

/// A library with something of every kind inside, and ways to it that are all public.
const WEATHER: &str = "use clouds
object Weather {
    sky: Sky
    newest: Cloud?
    clouds: list of Cloud
    drops: list of Drop
    private secret = 1
    on update { sky.drift() }
    function last() { return newest }
    function keep(it: Cloud) { newest = it }
    function rain() { drops.add(Drop()) }
}
part Wet {
    water = 0
    sky: Sky
    private marks = 0
    function dry() { water = 0 }
}
private part Hidden { n = 1 }
";
const CLOUDS: &str = "use main
part Sky {
    tuning { wide = 2 }
    left = 1
    deep: Deep
    function drift() { make Cloud }
    task wait_a_while() { wait 1s }
}
part Deep { n = 1 }
part Drop { n = 1 }
object Cloud {
    left = 3
    body: Body(radius: 1m)
    on update {
        for each wet in all(Wet) { wet.water += 1 }
        for each weather in all(Weather) { weather.keep(self) }
        left -= 1
        if left <= 0 { destroy self }
    }
}
";
fn farm(code: &str) -> Files {
    let game =
        format!("use library weather\nobject Farm {{\n    weather: Weather?\n    wet: Wet\n    n = 0\n{code}}}\n");
    files(&[("farm.jk", &game), ("libraries/weather/main.jk", WEATHER), ("libraries/weather/clouds.jk", CLOUDS)])
}
/// What is inside of a library is for that library alone, however code comes to it. That goes by what something is, as for what is
/// private in a file. So it can be kept, compared and handed back, and nothing in it can be used.
#[test]
fn what_is_inside_of_a_library_stays_there() {
    let inside = |what: &str| format!("{what} is inside of the library weather, so only that library can use it");
    let on_update =
        |code: &str| format!("    on update {{\n        if weather {{\n            {code}\n        }}\n    }}\n");
    for (code, name) in [
        // by its name, wherever a name can stand
        ("    it: Sky\n".to_string(), "Sky"),
        ("    it: Cloud?\n".into(), "Cloud"),
        ("    it: list of Cloud\n".into(), "Cloud"),
        ("    it: list of Drop\n".into(), "Drop"),
        ("    function f(it: Cloud) { }\n".into(), "Cloud"),
        ("    task f(it: Cloud) { wait 1s }\n".into(), "Cloud"),
        ("    on touch(it: Cloud) { }\n    body: Body(radius: 1m)\n".into(), "Cloud"),
        (on_update("make Cloud"), "Cloud"),
        (on_update("n = all(Cloud).count"), "Cloud"),
        (on_update("for each it in all(Sky) { n += 1 }"), "Sky"),
        (on_update("weather.drops.add(Drop(n: 2))"), "Drop"),
        // through a part, and a part of that
        (on_update("n = weather.sky.left"), "Sky"),
        (on_update("weather.sky.left = 2"), "Sky"),
        (on_update("n = wet.sky.wide"), "Sky"),
        (on_update("weather.sky.drift()"), "Sky"),
        (on_update("start wet.sky.wait_a_while()"), "Sky"),
        (on_update("stop wet.sky.wait_a_while"), "Sky"),
        (on_update("n = wet.sky.deep.n"), "Sky"),
        // through a local
        (on_update("let sky = weather.sky\n            n = sky.left"), "Sky"),
        (on_update("let deep = weather.sky\n            let more = deep.deep"), "Sky"),
        // through a link, and what a function gives back
        (on_update("if weather.newest { n = weather.newest.left }"), "Cloud"),
        (on_update("let it = weather.last()\n            if it { n = it.left }"), "Cloud"),
        (on_update("let it = weather.last()\n            if it { it.left = 9 }"), "Cloud"),
        (on_update("let it = weather.last()\n            if it { it.body.velocity.x = 1m/s }"), "Cloud"),
        (on_update("if weather.newest { destroy weather.newest }"), "Cloud"),
        // out of a list of objects, and of parts
        (on_update("for each it in weather.clouds { n += it.left }"), "Cloud"),
        (on_update("for each it in weather.clouds { destroy it }"), "Cloud"),
        (on_update("for each it in weather.drops { n += it.n }"), "Drop"),
        (on_update("n = weather.drops[0].n"), "Drop"),
        (on_update("weather.drops[0].n = 1"), "Drop"),
        (on_update("weather.drops.clear()"), "Drop"),
        (on_update("weather.drops[0] = weather.drops[1]"), "Drop"),
    ] {
        let why = wrong(&farm(&code));
        assert!(why.starts_with("farm.jk:") && why.ends_with(&format!(": {}", inside(name))), "{code}: {why}");
        // whoever is in the library can do all of that
        let mut f = farm("");
        let there = format!("object Farm {{\n    weather: Weather?\n    wet: Wet\n    n = 0\n{code}}}\n");
        f.0[1].1 += &there;
        f.0[0].1 = "use library weather\nobject Game { }\n".into();
        assert!(check(&f).is_ok(), "{code}: {:?}", check(&f).map(|_| ()))
    }
    // it can be held, looked for, compared and handed back
    for code in [
        on_update("let it = weather.newest\n            if it == weather.newest { weather.newest = it }"),
        on_update("let it = weather.last()\n            if it { weather.keep(it) }"),
        on_update("n = weather.clouds.count + weather.drops.count"),
        on_update("weather.clouds.clear()\n            if weather.newest { weather.clouds.add(weather.newest) }"),
        on_update("for each it in weather.clouds { n += 1 }"),
        on_update("weather.rain()\n            wet.dry()\n            n = wet.water"),
        "    others: list of Wet\n".replace("list of Wet", "Wet?"),
    ] {
        program(&farm(&code));
    }
    // `private` still ends at the file, also in `main.jk` and inside of the library
    let private = |what: &str, file: &str| format!("{what} is private in {file}, so only that file can use it");
    let main = "libraries/weather/main.jk";
    for (code, what) in [
        (on_update("n = weather.secret"), "secret"),
        (on_update("wet.marks += 1"), "marks"),
        ("    it: Hidden\n".to_string(), "Hidden"),
    ] {
        assert!(wrong(&farm(&code)).ends_with(&private(what, main)), "{code}: {}", wrong(&farm(&code)));
        let inside = with(
            &farm(""),
            "libraries/weather/clouds.jk",
            "part Deep {",
            &format!("object Farm {{\n    weather: Weather?\n    wet: Wet\n    n = 0\n{code}}}\npart Deep {{"),
        );
        let inside = with(&inside, "farm.jk", "object Farm", "object Game");
        assert!(wrong(&inside).ends_with(&private(what, main)), "{code}: {}", wrong(&inside))
    }
    // a library knows nobody in the game, and no other library knows what is inside of this one
    let in_wind = |code: &str| {
        let mut f = farm("");
        f.0[0].1 += "use library wind\n";
        f.0.push(("libraries/wind/main.jk".into(), format!("use library weather\n{code}")));
        f
    };
    program(&in_wind("part Wind { wet: Wet }\n"));
    for (code, why) in [
        ("part Wind { farm: Farm? }\n", "Farm is in farm.jk, and a library cannot use files of the game".to_string()),
        ("part Wind { sky: Sky }\n", inside("Sky")),
        ("part Wind {\n    wet: Wet\n    function f() { wet.sky.left = 1 }\n}\n", inside("Sky")),
        ("part Wind { hidden: Hidden }\n", private("Hidden", main)),
    ] {
        assert!(wrong(&in_wind(code)).ends_with(&format!(": {why}")), "{}", wrong(&in_wind(code)))
    }
}

/// For the order, a library is one file. So it stands where the main file names it, or round by round behind all of that, and it can be
/// divided.
#[test]
fn a_library_has_one_place_in_the_order() {
    let library = |name: &str, text: String| (format!("libraries/{name}/main.jk"), text);
    let own = |name: &str| turn(&format!("{}{}", name[..1].to_uppercase(), &name[1..]));
    let game = |main: &str, libraries: &[(&str, &str)]| {
        let mut f = vec![("main.jk".to_string(), main.to_string())];
        f.extend(libraries.iter().map(|(name, uses)| library(name, format!("{uses}{}", own(name)))));
        f.push(("crops.jk".into(), turn("Crops")));
        Files(f)
    };
    let (a, b) = (turn("First"), turn("Last"));
    let use_all = |all: &[&str]| all.iter().map(|l| format!("use library {l}\n")).collect::<String>();
    // two libraries need the same one. It is there once, in the round in which it is found first
    let diamond = [("rain", "use library sky\n"), ("wind", "use library sky\n"), ("sky", "")];
    for (main, want) in [
        (format!("{a}{}{b}", use_all(&["rain", "wind"])), "first rain wind last sky"),
        (format!("{a}{}{b}", use_all(&["wind", "rain"])), "first wind rain last sky"),
        (format!("{}{a}{}{b}", use_all(&["rain"]), use_all(&["wind"])), "rain first wind last sky"),
        // also directly, before and after the others
        (format!("{a}{}{b}", use_all(&["rain", "wind", "sky"])), "first rain wind sky last"),
        (format!("{a}{}{b}", use_all(&["sky", "rain", "wind"])), "first sky rain wind last"),
        (format!("{a}{b}{}", use_all(&["rain", "sky"])), "first last rain sky"),
        // ordinary files and libraries are in the same rounds
        (format!("{a}use crops\n{}{b}", use_all(&["rain", "wind"])), "first crops rain wind last sky"),
    ] {
        assert_eq!(turns(&game(&main, &diamond)), want, "{main}")
    }
    // several levels deep: round by round, and not one branch after the other
    let deep = [
        ("rain", "use library sky\nuse library sound\n"),
        ("wind", "use library dice\n"),
        ("sky", "use library stars\n"),
        ("sound", ""),
        ("dice", "use library sound\n"),
        ("stars", ""),
    ];
    for (names, want) in [
        (["rain", "wind"], "first rain wind last sky sound dice stars"),
        (["wind", "rain"], "first wind rain last dice sky sound stars"),
    ] {
        assert_eq!(turns(&game(&format!("{a}{}{b}", use_all(&names)), &deep)), want)
    }

    // One library in one file, and divided in several ways. Nothing is ever between two of its objects, and the game stays the same
    let whole = ["One", "Two", "Three", "Four"].map(turn);
    let [one, two, three, four] = &whole;
    let game = |inside: &[(&str, String)]| {
        let main = format!("{a}{}{b}", use_all(&["rain", "wind"]));
        let mut f = vec![("main.jk".to_string(), main), library("wind", format!("use library sky\n{}", own("wind")))];
        f.extend(inside.iter().map(|(name, text)| (format!("libraries/rain/{name}.jk"), text.clone())));
        f.extend([library("sky", own("sky")), library("sound", own("sound"))]);
        Files(f)
    };
    let in_one = game(&[("main", format!("use library sound\n{}", whole.concat()))]);
    assert_eq!(turns(&in_one), "first one two three four wind last sound sky");
    for inside in [
        vec![("main", format!("{one}use a\n{four}")), ("a", format!("{two}use library sound\n{three}"))],
        vec![
            ("main", "use a\nuse b\n".into()),
            ("a", format!("{one}{two}")),
            ("b", format!("use library sound\n{three}{four}")),
        ],
        // what only another file in there names comes last, but it is still a part of the library
        vec![
            ("main", format!("{one}use a\n{three}")),
            ("a", format!("use more/b\n{two}")),
            ("more/b", format!("{four}use library sound\n")),
        ],
        vec![
            ("main", "use library sound\nuse a\n".into()),
            ("a", format!("{one}use b\n")),
            ("b", format!("{two}use c\n")),
            ("c", format!("use a\n{three}{four}")),
        ],
    ] {
        let f = game(&inside);
        assert_eq!(what_it_does(&program(&f)), what_it_does(&program(&in_one)), "{inside:?}");
        assert_eq!(turns(&f), turns(&in_one));
        // whatever the host hands over first
        let mut mixed = f.clone();
        for _ in 1..mixed.0.len() {
            mixed.0[1..].rotate_left(1);
            assert_eq!(format!("{:?}", program(&mixed)), format!("{:?}", program(&f)))
        }
    }
    // its own `main.jk` decides the order inside
    let turned = game(&[
        ("main", format!("use library sound\nuse b\nuse a\n")),
        ("a", format!("{one}{two}")),
        ("b", format!("{three}{four}")),
    ]);
    assert_eq!(turns(&turned), "first three four one two wind last sound sky");
    assert_ne!(program(&turned).id, program(&in_one).id);
    // where a library names another one counts as well, in the order of the whole library: `a` stands before `b` here
    let two_more = |a: &str, b: &str| {
        game(&[
            ("main", format!("use a\nuse b\n{one}")),
            ("a", format!("use library {a}\n{two}")),
            ("b", format!("use library {b}\n{three}")),
        ])
    };
    assert_eq!(turns(&two_more("sound", "sky")), "first two three one wind last sound sky");
    assert_eq!(turns(&two_more("sky", "sound")), "first two three one wind last sky sound")
}

/// The main file decides what the host calls an object, also if it is inside of a library. Nobody can use that name in code.
#[test]
fn the_host_tells_everybody_apart() {
    let spark = |n: u32| format!("object Spark {{ n = {n} }}\n");
    let game = |main: &str, weather: &str, clouds: &str| {
        files(&[
            ("game.jk", &format!("{main}object Game {{ }}\n")),
            ("libraries/weather/main.jk", weather),
            ("libraries/weather/clouds.jk", clouds),
            ("libraries/weather/rain.jk", &spark(3)),
            ("libraries/wind/main.jk", &spark(4)),
        ])
    };
    let host = |f: &Files| {
        let mut w = World::new(f, Options::default()).unwrap_or_else(|e| panic!("{e:?}\n{f:?}"));
        let mut all: Vec<String> = vec![];
        for kind in program(f).kinds.iter().filter(|k| &*k.name != "Game") {
            let it = w.spawn(&kind.name, "", 0).unwrap();
            let Some(Value::Num(n)) = w.get(it, "n") else { panic!("{}", kind.name) };
            all.push(format!("{} {n}", kind.name))
        }
        all.sort();
        all.join(", ")
    };
    // an object keeps its own name, also if the library hides it
    let f = game("use library weather\n", "use clouds\n", &spark(1));
    assert_eq!(host(&f), "Spark 1");
    let f = game("use library weather with Spark as RainSpark\n", "use clouds\n", &format!("private {}", spark(1)));
    assert_eq!(host(&f), "RainSpark 1");

    // two in one library: its `main.jk` has to tell them apart, and then the main file of the game can name both
    let outside = "outside of this library, Spark in libraries/weather/clouds.jk and Spark in libraries/weather/rain.jk would both be called Spark";
    let both = game("use library weather\n", "use clouds\nuse rain\n", &spark(1));
    let how = "Give one of them another name in this file, as in \"use rain with Spark as RainSpark\". The host calls it that as well";
    assert_eq!(wrong(&both), format!("libraries/weather/main.jk:2:1: {outside}. {how}"));
    let fixed = do_what_it_says(&both, false);
    assert_eq!(host(&fixed), "RainSpark 3, Spark 1");
    // that is so whatever the game says about them
    let by_the_game = with(&both, "game.jk", "use library weather\n", "use library weather with Spark as Glow\n");
    assert_eq!(wrong(&by_the_game), wrong(&both));
    assert_eq!(host(&do_what_it_says(&by_the_game, false)), "Glow 1, RainSpark 3");
    for (line, want) in [
        ("use library weather with Spark as One, RainSpark as Two\n", "One 1, Two 3"),
        ("use library weather with Spark as RainSpark, RainSpark as Spark\n", "RainSpark 1, Spark 3"),
    ] {
        assert_eq!(host(&with(&fixed, "game.jk", "use library weather\n", line)), want)
    }
    let inner_name =
        game("use library weather with Spark as One\n", "use clouds with Spark as CloudSpark\n", &spark(1));
    let called = "Spark in libraries/weather/clouds.jk is called CloudSpark outside of its library";
    assert_eq!(wrong(&inner_name), format!("game.jk:1:26: {called}"));

    // Something that everybody can use has the name, and an object inside as well. The host would only hear of one. But the game could
    // not say whom it means
    let part = game("use library weather\n", "part Spark { }\nuse clouds\n", &spark(1));
    let outside = "outside of this library, Spark in libraries/weather/main.jk and Spark in libraries/weather/clouds.jk would both be called Spark";
    let how = "Call the part something else, or give the object another name in this file, as in \"use clouds with Spark as CloudsSpark\". The host calls it that as well, so old recordings do not fit";
    assert_eq!(wrong(&part), format!("libraries/weather/main.jk:2:1: {outside}. {how}"));
    assert_eq!(host(&do_what_it_says(&part, false)), "CloudsSpark 1");
    // nobody else can use a private part, so that one is not in the way
    let private = with(&part, "libraries/weather/main.jk", "part Spark", "private part Spark");
    assert_eq!(host(&private), "Spark 1");
    assert_eq!(host(&with(&private, "game.jk", "weather\n", "weather with Spark as Glow\n")), "Glow 1");

    // two libraries, and the game and a library. Only the main file of the game knows both
    let line = "Give one of them another name in this file, as in \"use library weather with Spark as WeatherSpark\"";
    let two = game("use library weather\nuse library wind\n", "use clouds\n", &spark(1));
    let clash = "Spark in libraries/weather/clouds.jk and Spark in libraries/wind/main.jk would both be called Spark";
    assert_eq!(wrong(&two), format!("game.jk:1:1: for the host, {clash}. {line}"));
    assert_eq!(host(&do_what_it_says(&two, false)), "Spark 4, WeatherSpark 1");
    let own = with(&f, "game.jk", " with Spark as RainSpark\n", &format!("\n{}", spark(5)));
    let clash = "Spark in libraries/weather/clouds.jk and Spark in game.jk would both be called Spark";
    assert_eq!(wrong(&own), format!("game.jk:1:1: for the host, {clash}. {line}"));
    assert_eq!(host(&do_what_it_says(&own, false)), "Spark 5, WeatherSpark 1");
    // what a library calls it can be in the way of others, too
    let new =
        game("use library weather\nobject CloudSpark { n = 6 }\n", "use clouds with Spark as CloudSpark\n", &spark(1));
    let clash = "Spark in libraries/weather/clouds.jk and CloudSpark in game.jk would both be called CloudSpark";
    let line = "Give one of them another name in this file, as in \"use library weather with CloudSpark as WeatherCloudSpark\"";
    assert_eq!(wrong(&new), format!("game.jk:1:1: for the host, {clash}. {line}"));
    assert_eq!(host(&do_what_it_says(&new, false)), "CloudSpark 6, WeatherCloudSpark 1");

    // such a name opens nothing. Code cannot use it, not even in the main file, and nobody else can give one
    let named = game("use library weather with Spark as Glow\n", "use clouds\n", &spark(1));
    let inside = "Spark is inside of the library weather, so only that library can use it";
    for code in ["make Glow", "for each it in all(Glow) { it.n = 1 }", "let n = all(Glow).count"] {
        let f = with(
            &named,
            "game.jk",
            "object Game { }",
            &format!("object Game {{\n    on update {{\n        {code}\n    }}\n}}"),
        );
        let why = wrong(&f);
        assert!(why.ends_with(&format!(": Glow is only a name for the host. {inside}")), "{why}");
        let f = with(&f, "game.jk", code, &code.replace("Glow", "Spark"));
        assert!(wrong(&f).ends_with(&format!(": {inside}")), "{}", wrong(&f))
    }
    let mut by_another = named.clone();
    by_another.0[0].1 = "use more\nobject Game { }\n".into();
    by_another.0.push(("more.jk".into(), "use library weather with Spark as Glow\n".into()));
    let who = "The main file can say what the host calls it";
    assert_eq!(wrong(&by_another), format!("more.jk:1:26: {inside}. {who}"));
    let by_a_library = game("use library weather\n", "use library wind with Spark as Glow\n", "");
    let by_a_library = with(&by_a_library, "libraries/wind/main.jk", "object Spark", "use gusts\npart Wind");
    let mut by_a_library = by_a_library;
    by_a_library.0.push(("libraries/wind/gusts.jk".into(), spark(7)));
    let inside = "Spark is inside of the library wind, so only that library can use it";
    let who = "The main file of a game can say what the host calls it";
    assert_eq!(wrong(&by_a_library), format!("libraries/weather/main.jk:1:23: {inside}. {who}"));
    // A name that a message proposes is that of nobody, also not of somebody who has it from a library
    let taken =
        game("use library weather\nuse library wind\n", "use clouds with Spark as WindSpark\nuse rain\n", &spark(1));
    let taken = with(&taken, "game.jk", "object Game", &format!("{}object Game", spark(5)));
    let taken = with(&taken, "libraries/weather/main.jk", "use rain\n", "use rain with Spark as RainSpark\n");
    let how = "as in \"use library wind with Spark as WindSpark2\"";
    assert!(wrong(&taken).ends_with(how), "{}", wrong(&taken));
    assert_eq!(host(&do_what_it_says(&taken, false)), "RainSpark 3, Spark 5, WindSpark 1, WindSpark2 4");

    // A library by itself cannot know what else will be in a game. So it is no mistake of it if two others share a name, and only a
    // game has to tell them apart
    let mut alone = files(&[
        ("libraries/storm/main.jk", "use library weather\nuse library wind\npart Storm { n = 1 }\n"),
        ("libraries/weather/main.jk", "use clouds\npart Wet { n = 1 }\n"),
        ("libraries/weather/clouds.jk", &spark(1)),
        ("libraries/wind/main.jk", "use gusts\npart Wind { n = 1 }\n"),
        ("libraries/wind/gusts.jk", &spark(4)),
    ]);
    assert!(check::library(&alone).is_ok());
    let clash = "Spark in libraries/weather/clouds.jk and Spark in libraries/wind/gusts.jk would both be called Spark";
    let why = "Only the main file of a game can give one of them another name, and this one is in a library itself";
    assert_eq!(wrong(&alone), format!("libraries/storm/main.jk:1:1: for the host, {clash}. {why}"));
    alone.0.insert(0, ("game.jk".into(), "use library storm\nobject Game { }\n".into()));
    let Err(e) = check::library(&alone) else { panic!("this is a game") };
    let how = "Give one of them another name in this file, as in \"use library weather with Spark as WeatherSpark\" at the end";
    assert_eq!(e.message, format!("for the host, {clash}. {how}, so that the order stays as it is"));
    // but two in one library are a mistake of that one, also if nobody else is there
    let own = with(&alone, "libraries/storm/main.jk", "part Storm", "use rain\nuse hail\npart Storm");
    let mut own = Files(own.0.into_iter().skip(1).collect());
    own.0.extend([("libraries/storm/rain.jk".into(), spark(2)), ("libraries/storm/hail.jk".into(), spark(3))]);
    let Err(e) = check::library(&own) else { panic!("nobody can tell them apart") };
    assert!(e.message.starts_with("outside of this library, ") && e.file == "libraries/storm/main.jk", "{e:?}");

    // a part has no name for the host
    let of_a_part = game("use library weather with Sky as Glow\n", "use clouds\n", "part Sky { n = 1 }\n");
    assert_eq!(wrong(&of_a_part), "game.jk:1:26: Sky is inside of the library weather, so only that library can use it")
}

/// An object inside of a library that only another library uses has a name that somebody else has for the host. Then the main file
/// needs one more line with `use`, and that can change who acts first. So the message says what changes, and how to keep the order.
#[test]
fn one_more_library_can_change_who_acts_first() {
    let game = |main: &str, more: &[(&str, &str)]| {
        let mut f = files(&[
            ("game.jk", main),
            ("libraries/rain/main.jk", &format!("use library sky\nuse library wind\n{}", turn("Rain"))),
            ("libraries/sky/main.jk", &turn("Sky")),
            ("libraries/wind/main.jk", "use gusts\npart Wind { n = 1 }\n"),
            ("libraries/wind/gusts.jk", &turn("Gust")),
        ]);
        f.0.extend(more.iter().map(|(n, t)| (n.to_string(), t.to_string())));
        f
    };
    let own = turn("Gust").replace("gust", "own");
    let host = "for the host, Gust in game.jk and Gust in libraries/wind/gusts.jk would both be called Gust. Give one of them another name in this file";
    let moves = "That puts the library wind before the library sky, so its objects act first, and old recordings do not fit. To keep the order, write \"use library sky\" before it";
    let clash = game(&format!("use library rain\n{own}"), &[]);
    let line = "as in \"use library wind with Gust as WindGust\" at the end";
    assert_eq!(wrong(&clash), format!("game.jk:1:1: {host}, {line}. {moves}"));
    // the same game, if that object had been called like that from the beginning
    let calm = with(&clash, "libraries/wind/gusts.jk", "Gust", "WindGust");
    assert_eq!(turns(&calm), "rain own sky gust");
    let [only_this, with_both] = [false, true].map(|keep| do_what_it_says(&clash, keep));
    assert_eq!((&*turns(&only_this), &*turns(&with_both)), ("rain own gust sky", "rain own sky gust"));
    assert!(program(&only_this).id != program(&calm).id && program(&with_both).id == program(&calm).id);

    // Two libraries need it, and one of them comes first. Nothing changes if no other one is between
    let shared = game(
        &format!("use library snow\nuse library rain\n{own}"),
        &[("libraries/snow/main.jk", &format!("use library wind\n{}", turn("Snow")))],
    );
    assert_eq!(wrong(&shared), format!("game.jk:1:1: {host}, {line}, so that the order stays as it is"));
    assert_eq!(turns(&do_what_it_says(&shared, false)), "snow rain own gust sky");

    // the line is there already, with another name in it
    let named = with(&clash, "game.jk", "use library rain\n", "use library rain\nuse library wind with Wind as Blow\n");
    let both = "for the host, Gust in libraries/wind/gusts.jk and Gust in game.jk would both be called Gust";
    let line =
        "Give one of them another name in this file, as in \"use library wind with Wind as Blow, Gust as WindGust\"";
    assert_eq!(wrong(&named), format!("game.jk:2:1: {both}. {line}"));
    assert_eq!(turns(&do_what_it_says(&named, false)), "rain gust own sky");

    // Three of them: one after the other, and each time the message only says what is true for these two
    let three =
        game(&format!("use library rain\n{own}"), &[("libraries/sky/stars.jk", &turn("Gust").replace("gust", "star"))]);
    let three = with(&three, "libraries/sky/main.jk", "object Sky", "use stars\nobject Sky");
    let first = do_what_it_says(&three, true);
    let why = wrong(&three);
    assert!(
        why.contains("Gust in game.jk and Gust in libraries/sky/stars.jk")
            && why.ends_with("so that the order stays as it is"),
        "{why}"
    );
    let why = wrong(&first);
    assert!(
        why.contains("Gust in libraries/wind/gusts.jk")
            && why.ends_with("at the end, so that the order stays as it is"),
        "{why}"
    );
    let second = do_what_it_says(&first, true);
    assert_eq!(turns(&second), "rain own star sky gust");
    let names: Vec<String> = program(&second).kinds.iter().map(|k| k.name.to_string()).collect();
    assert_eq!(names, ["Rain", "Gust", "SkyGust", "Sky", "WindGust"]);

    // A file says a name that is in a library. That line also settles other names that it says, and the order can change as well
    let says = |more: &str| {
        let farm = format!("object Farm {{\n    wind: Wind\n{more}    on update {{ cue(\"farm\") }}\n}}\n");
        let f = game("use library rain\nuse farm\n", &[("farm.jk", &farm)]);
        with(&f, "libraries/wind/main.jk", "part Wind", "part Breeze { n = 1 }\npart Wind")
    };
    let how = "Write \"use library wind\" at the top of this file to use it here";
    let keep = "To keep the order, also write \"use library sky\" and \"use library wind\" at the end of the main file";
    let what =
        "That puts the library wind before the library sky, so its objects act first, and old recordings do not fit";
    let first = with(&says(""), "game.jk", "use library rain\nuse farm\n", "use farm\nuse library rain\n");
    assert_eq!(wrong(&first), format!("farm.jk:2:11: Wind is in libraries/wind/main.jk. {how}. {what}. {keep}"));
    assert_eq!(turns(&do_what_it_says(&first, false)), "farm rain gust sky");
    assert_eq!(turns(&do_what_it_says(&first, true)), "farm rain sky gust");
    let more = says("    breeze: Breeze\n");
    assert_eq!(
        wrong(&more),
        format!(
            "farm.jk:2:11: Wind is in libraries/wind/main.jk. {how}. Then Breeze in this file means the one in libraries/wind/main.jk"
        )
    );
    assert_eq!(turns(&do_what_it_says(&more, false)), "rain farm sky gust");

    // Only parts of libraries change places. If the game does not reach them, they do not count, and nobody knows yet whether it does
    let parts = |more: &str, library: &str| {
        let sound = (format!("libraries/{library}/main.jk"), "part Tone { n = 1 }\n".to_string());
        let mut f = files(&[
            ("game.jk", "use first\nuse second\nobject Game { }\n"),
            ("first.jk", "part First { tone: Tone? }\n"),
            ("second.jk", &format!("{more}use library {library}\npart Second {{ n = 1 }}\n")),
            ("third.jk", "part Third { n = 1 }\n"),
            ("libraries/echo/main.jk", "part Echo { n = 1 }\n"),
        ]);
        f.0.push(sound);
        f
    };
    for (more, before, fit) in
        [("use third\n", "third.jk", "do not fit"), ("use library echo\n", "the library echo", "may not fit")]
    {
        let why = wrong(&parts(more, "sound"));
        let what =
            format!("That puts the library sound before {before}, and old recordings {fit}. To keep the order, ");
        assert!(why.contains(&what), "{why}");
        let plain = parts(more, "sound").0.into_iter().map(|(n, t)| (n, t.replace("tone: Tone?", "n = 1"))).collect();
        let order = |f: &Files| in_order(f).into_iter().map(|t| t.1).collect::<Vec<_>>();
        assert_eq!(order(&do_what_it_says(&parts(more, "sound"), true)), order(&Files(plain)))
    }

    // Inside of a library, its `main.jk` decides. So that is where the order is kept, and the game does not have to know
    let inside = |says: &str| {
        files(&[
            ("game.jk", &format!("use library rain\n{}", turn("Own"))),
            ("libraries/rain/main.jk", &format!("use drops\n{}", turn("Rain"))),
            ("libraries/rain/drops.jk", &format!("use mist\nuse fog\n{}", turn("Drop"))),
            ("libraries/rain/mist.jk", &turn("Mist").replace("{\n", &format!("{{\n{says}"))),
            ("libraries/rain/fog.jk", &format!("use hail\n{}", turn("Fog"))),
            ("libraries/rain/hail.jk", &turn("Hail")),
            ("libraries/rain/ice.jk", &turn("Ice")),
        ])
    };
    let inside = |says: &str| with(&inside(says), "libraries/rain/fog.jk", "use hail\n", "use ice\nuse hail\n");
    assert_eq!(turns(&inside("")), "drop rain mist fog ice hail own");
    let why = wrong(&inside("    hail: Hail?\n"));
    let how = "Write \"use hail\" at the top of this file to use it here";
    let what = "That puts libraries/rain/hail.jk before libraries/rain/ice.jk, so its objects act first, and old recordings do not fit";
    let keep = "To keep the order, also write \"use mist\" and \"use fog\" and \"use ice\" and \"use hail\" at the end of libraries/rain/main.jk";
    assert_eq!(why, format!("libraries/rain/mist.jk:2:11: Hail is in libraries/rain/hail.jk. {how}. {what}. {keep}"));
    assert_eq!(turns(&do_what_it_says(&inside("    hail: Hail?\n"), false)), "drop rain mist fog hail ice own");
    assert_eq!(turns(&do_what_it_says(&inside("    hail: Hail?\n"), true)), turns(&inside("")))
}

/// The main file of a game can be in a library itself: a small game that shows what the library can do, also what is inside. A host
/// that compiles it finds every file again by the name that it has given to it.
#[test]
fn the_main_file_can_be_in_a_library() {
    let f = files(&[
        (
            "libraries/weather/demo.jk",
            "use clouds\nuse library wind\nobject Demo {
    sky: Sky
    wind: Wind
    on update {
        if sky.more() + wind.more() == 3 { cue(\"both\") }
    }
}
",
        ),
        (
            "libraries/weather/clouds.jk",
            "part Sky {\n    n = 0\n    function more() {\n        n += 1\n        return n\n    }\n}\n",
        ),
        (
            "libraries/wind/main.jk",
            "part Wind {\n    n = 0\n    function more() {\n        n += 2\n        return n\n    }\n}\n",
        ),
    ]);
    let mut w = World::new(&f, Options::default()).unwrap();
    w.spawn("Demo", "", 0).unwrap();
    assert!(w.tick(&[]));
    assert!(matches!(&w.events()[..], [Event::Cue { name, .. }] if name == "both"));
    let c = juke::c::write(&program(&f), "");
    let named: BTreeSet<&str> = c.lines().filter_map(|l| l.strip_prefix("#line ")?.split('"').nth(1)).collect();
    let all = f.0.iter().map(|f| f.0.as_str()).chain(["juke"]);
    assert_eq!(named, all.collect())
}

/// A game with a library that needs another one, and everybody in it does something: fields, lists, tuning, and tasks that wait.
const GARDEN: &str = "use library weather
object Pumpkin {
    tuning { thirst = 2 }
    wet: Wet
    size = 1
    days = 0
    on update {
        if days == 0 {
            days = 1
            start grow()
        }
        wet.water += 1
    }
    task grow() {
        while true {
            wait 0.05s
            size += wet.water / thirst
            wet.dry()
        }
    }
}
";
const RAIN: &str = "use clouds
use library wind
object Weather {
    sky: Sky
    wind: Wind
    rained = 0
    on update {
        if rained == 0 {
            rained = 1
            start rain()
        }
    }
    task rain() {
        while true {
            wait 0.03s
            rained += wind.force()
            sky.drift()
        }
    }
}
part Wet {
    water = 0
    function dry() { water = 0 }
}
";
const SKY: &str = "use main
part Sky {
    tuning { slow = 3 }
    drifted = 0
    last: Cloud?
    function drift() {
        drifted += 1 / slow
        last = make Cloud
    }
}
object Cloud {
    left = 9
    on update {
        for each wet in all(Wet) { wet.water += 1 }
        left -= 1
        if left <= 0 { destroy self }
    }
}
";
const WIND: &str = "use gusts
part Wind {
    blown = 0
    function force() {
        blown += 1
        return blown
    }
}
";
/// The libraries can have any name, and so can a file in one of them.
fn garden_with(weather: &str, wind: &str, gusts: &str) -> Files {
    let line = |l: &str| match l {
        "use library weather" => format!("use library {weather}\n"),
        "use library wind" => format!("use library {wind}\n"),
        "use gusts" => format!("use {gusts}\n"),
        _ => format!("{l}\n"),
    };
    let text = |t: &str| t.lines().map(line).collect::<String>();
    files(&[
        ("garden.jk", &text(GARDEN)),
        (&format!("libraries/{weather}/main.jk"), &text(RAIN)),
        (&format!("libraries/{weather}/clouds.jk"), SKY),
        (&format!("libraries/{wind}/main.jk"), &text(WIND)),
        (&format!("libraries/{wind}/{gusts}.jk"), "object Gust { n = 1 }\n"),
    ])
}
fn garden() -> Files {
    garden_with("weather", "wind", "gusts")
}
const KINDS: [&str; 4] = ["Pumpkin", "Weather", "Cloud", "Gust"];
/// Everything in a world that somebody outside can see: what the host calls whom, the tuning, and the values.
fn seen(w: &World) -> String {
    let all = KINDS.iter().flat_map(|k| w.all(k).into_iter().map(move |who| (k, who)));
    let all: Vec<_> =
        all.map(|(k, who)| (k, who, w.host_id(who), w.tuning(who, "thirst"), w.tuning(who, "sky.slow"))).collect();
    format!("{} {:?} {all:?} {}", w.hash(), w.tunings(), w.live_tasks())
}
/// Both worlds of a twin, with something in them that only the host knows, and with a value of their own.
fn growing(f: &Files, kinds: &[&str]) -> Both {
    let mut both = Both::new(f, kinds);
    for w in [&mut both.w, &mut both.twin] {
        for (i, kind) in kinds.iter().enumerate() {
            let who = w.all(kind)[0];
            assert!(w.set_host_id(who, 70 + i as u64));
            if *kind == "Pumpkin" {
                assert!(w.tune(who, "thirst", Some(5.0)))
            }
        }
    }
    both
}
/// This edit does not compile, and nobody in the game notices that there was one.
fn does_not_compile(both: &mut Both, f: &Files, message: &str) {
    let before = seen(&both.w);
    let why = both.w.reload(f).expect_err(message);
    assert!(why.code && format!("{}:{}: {}", why.file, why.line, why.message).ends_with(message), "{why:?}");
    assert_eq!(seen(&both.w), before);
    both.go_on(12)
}

/// All files go in together or not at all, whichever library they are in. What runs goes on if it is the same program, and otherwise
/// it comes to its end in the old code.
#[test]
fn a_library_is_edited_while_the_game_runs() {
    let f = garden();
    let (main, clouds, wind) = ("libraries/weather/main.jk", "libraries/weather/clouds.jk", "libraries/wind/main.jk");
    for busy in [&KINDS[..], &[]] {
        let mut both = growing(&f, busy);
        assert_eq!(both.w.live_tasks(), if busy.is_empty() { 0 } else { 2 });
        // folders and files can have other names, one after the other and all at once, and the host can hand them over in another order
        let mut turned = f.clone();
        turned.0[1..].reverse();
        for same in [
            garden_with("climate", "wind", "gusts"),
            garden_with("climate", "air", "gusts"),
            garden_with("climate", "air", "more/storm"),
            turned,
            f.clone(),
        ] {
            both.goes_on_in(&same)
        }
        // what a library shows is gone, and the game or the library above it is in the way
        let only_there = |what: &str, file: &str| format!("{what} is private in {file}, so only that file can use it");
        for (file, from, to, message) in [
            (wind, "function force", "private function force", format!("{main}:16: {}", only_there("force", wind))),
            (wind, "part Wind", "part Breeze", format!("{main}:5: there is no type called Wind")),
            (main, "function dry", "private function dry", format!("garden.jk:18: {}", only_there("dry", main))),
            (main, "part Wet", "private part Wet", format!("garden.jk:4: {}", only_there("Wet", main))),
            (clouds, "left -= 1", "left -= 1s", format!("{clouds}:15: cannot subtract a plain number and a time")),
            (
                "libraries/wind/gusts.jk",
                "object Gust { n = 1 }\n",
                "",
                "libraries/wind/gusts.jk:1: there is nothing in this file".into(),
            ),
            (
                main,
                "use library wind\n",
                "use library wind\nuse library rain\n",
                format!("{main}:3: there is no library called rain. Its main file would be libraries/rain/main.jk"),
            ),
            (
                wind,
                "use gusts\n",
                "use gusts\nuse library weather\n",
                format!(
                    "{main}:2: weather uses wind, and wind uses weather. Libraries cannot use each other in a circle, because those that need each other are one"
                ),
            ),
        ] {
            does_not_compile(&mut both, &with(&f, file, from, to), &message)
        }
        let mut inside = with(&f, main, "part Wet {\n    water = 0\n    function dry() { water = 0 }\n}\n", "");
        inside.0[2].1 += "part Wet {\n    water = 0\n    function dry() { water = 0 }\n}\n";
        does_not_compile(
            &mut both,
            &inside,
            "garden.jk:4: Wet is inside of the library weather, so only that library can use it",
        );
        // and now something else in a library that only another library uses. It goes in for the whole game
        let windy = with(&f, wind, "blown += 1", "blown += 2");
        both.both_take(&windy);
        both.w.reload(with(&windy, wind, "blown += 2", "blown += 2    // a lot")).unwrap();
        both.go_on(12);
        both.both_take(&f);
        if !busy.is_empty() {
            let blown = both.w.get(both.w.all("Weather")[0], "wind.blown");
            assert!(matches!(blown, Some(Value::Num(n)) if n > 20.0), "{blown:?}")
        }
    }

    // a file of the game becomes a library, and the other way round
    let small = |line: &str, file: &str| {
        let wet = "part Wet {\n    water = 0\n    function dry() { water = 0 }\n}\n";
        files(&[("garden.jk", &GARDEN.replace("use library weather", line)), (file, wet)])
    };
    let mut both = growing(&small("use weather", "weather.jk"), &["Pumpkin"]);
    both.goes_on_in(&small("use library weather", "libraries/weather/main.jk"));
    both.goes_on_in(&small("use weather", "weather.jk"))
}

/// Who is who goes by files and names, as without libraries. So a folder can only get another name as long as that is certain, and the
/// same name in two libraries can be in the way.
#[test]
fn a_library_moves_only_if_it_is_certain_who_is_who() {
    let f = garden();
    // a part moves to another file of its library as it is, and somebody else of that name is nowhere
    let both = || growing(&f, &KINDS);
    let sky = "part Sky {\n    tuning { slow = 3 }\n    drifted = 0\n    last: Cloud?\n    function drift() {\n        drifted += 1 / slow\n        last = make Cloud\n    }\n}\n";
    let in_main = with(
        &with(&f, "libraries/weather/clouds.jk", sky, ""),
        "libraries/weather/main.jk",
        "object Weather {",
        &format!("{sky}object Weather {{"),
    );
    let mut b = both();
    b.w.reload(&in_main).unwrap();
    // it has another place in the order, so this is another program, and everybody keeps what they have
    let weather = [&b.w, &b.twin].map(|w| w.get(w.all("Weather")[0], "sky.drifted"));
    assert_eq!(weather[0], weather[1]);

    // moved and changed at the same time
    let changed = with(&in_main, "libraries/weather/main.jk", "drifted += 1 / slow", "drifted += 2 / slow");
    both().refuses(
        &changed,
        "Sky",
        "libraries/weather/main.jk:3: Sky in libraries/weather/clouds.jk has become Sky in libraries/weather/main.jk, and is not the same any more. Save the move by itself first, and the change after that",
    );
    let renamed = garden_with("climate", "wind", "gusts");
    let changed = with(&renamed, "libraries/climate/main.jk", "water = 0 }", "water = 1 }");
    both().refuses(
        &changed,
        "Wet",
        "libraries/climate/main.jk:21: Wet in libraries/weather/main.jk has become Wet in libraries/climate/main.jk, and is not the same any more. Save the move by itself first, and the change after that",
    );

    // another library has a Wet as well, and it looks the same. Then nobody can be certain
    let two = |weather: &str, wind: &str| {
        let wet = "part Wet {\n    water = 0\n    function dry() { water = 0 }\n}\n";
        let f = garden_with(weather, wind, "gusts");
        with(&f, &format!("libraries/{wind}/main.jk"), "part Wind {\n", &format!("{wet}part Wind {{\n    wet: Wet\n"))
    };
    let mut b = growing(&two("weather", "wind"), &KINDS);
    let why = |weather: &str, why: &str| {
        format!(
            "libraries/{weather}/clouds.jk:11: Cloud in libraries/weather/clouds.jk has become Cloud in libraries/{weather}/clouds.jk, and {why}"
        )
    };
    let several =
        why("climate", "names Wet. Several have had that name, so it is not certain that this is still the same one");
    b.refuses(&two("climate", "wind"), "Cloud", &several);
    b.refuses(&two("climate", "air"), "Cloud", &several);
    // whoever stands where another one of that name was is that one. So this is a cloud that waters somebody else
    b.refuses(
        &two("wind", "weather"),
        "Cloud",
        &why("wind", "is not the same any more. Save the move by itself first, and the change after that"),
    );
    b.goes_on_in(&with(&two("weather", "wind"), "garden.jk", "object Pumpkin", "// a pumpkin\nobject Pumpkin"))
}

/// What the host has once known by a name never becomes somebody else: not in an empty world, not in several steps, and not if the two
/// look the same.
#[test]
fn a_name_for_the_host_stays_with_whoever_had_it() {
    let spark = "object Spark {\n    n = 1\n    on update { n += 1 }\n}\n";
    let game = |line: &str| {
        files(&[
            ("game.jk", &format!("{line}object Game {{ }}\n")),
            ("libraries/weather/main.jk", "use clouds\npart Wet { n = 1 }\n"),
            ("libraries/weather/clouds.jk", spark),
            ("libraries/wind/main.jk", "use gusts\npart Wind { n = 1 }\n"),
            ("libraries/wind/gusts.jk", spark),
        ])
    };
    let use_two = |a: &str, b: &str| game(&format!("use library weather{a}\nuse library wind{b}\n"));
    let first = use_two("", " with Spark as Gust");
    let [clouds, gusts] = ["libraries/weather/clouds.jk", "libraries/wind/gusts.jk"];
    let how = "A name cannot come to mean another object while the game runs. Use another one, or start the game again";
    let refused = |line: u32, name: &str, was: &str, is: &str| {
        format!("game.jk:{line}: for the host, {name} is Spark in {was}, and it would be Spark in {is} now. {how}")
    };
    for busy in [&["Spark", "Gust"][..], &[]] {
        // in one step
        let mut both = Both::new(&first, busy);
        both.refuses(&use_two(" with Spark as Gust", ""), "Gust", &refused(1, "Gust", gusts, clouds));
        // in two steps, and the name was not used in between
        let between = use_two("", " with Spark as Breeze");
        if busy.is_empty() {
            both.both_take(&between);
            both.refuses(
                &use_two(" with Spark as Gust", " with Spark as Breeze"),
                "Gust",
                &refused(1, "Gust", gusts, clouds),
            );
            // and the library is not even there any more
            both.both_take(&game("use library weather\n"));
            both.refuses(&game("use library weather with Spark as Gust\n"), "Gust", &refused(1, "Gust", gusts, clouds));
            both.both_take(&first)
        } else {
            let why = format!(
                "game.jk:2: for the host, Spark in {gusts} is Gust, and some of them are in the level. It can only be called Breeze when they are gone"
            );
            both.refuses(&between, "Gust", &why)
        }
        both.goes_on_in(&first);
        // the name can also come from the library itself. It is still a name for the same one
        let by_the_library =
            with(&use_two("", ""), "libraries/wind/main.jk", "use gusts", "use gusts with Spark as Gust");
        both.goes_on_in(&by_the_library);
        let turned = with(
            &use_two(" with Spark as Gust", ""),
            "libraries/wind/main.jk",
            "use gusts",
            "use gusts with Spark as Breath",
        );
        both.refuses(&turned, "Gust", &refused(1, "Gust", gusts, clouds));
        both.both_take(&first)
    }
}

/// Random games with up to four libraries, which use each other and have names that are in the way of each other. Each time, the
/// compiler has to come to what the specification says about the text, and to the same program as for everybody in a file of their own.
#[test]
fn a_game_with_libraries_is_what_the_specification_says() {
    let mut rng = Rng(0x2545_f491_4f6c_dd1d);
    let (mut not_reached, mut by_others) = (0, 0);
    let games = games(500);
    for _ in 0..games {
        let s = Shelf::new(&mut rng);
        let f = s.files();
        let p = program(&f);

        // the order, and who is at the end because the game does not reach them
        let (all, reached) = (in_order(&f), reached(&f));
        let counts = |t: &&(String, String, bool)| reached.contains(&(t.0.clone(), t.1.clone()));
        let (first, last): (Vec<_>, Vec<_>) = all.iter().partition(counts);
        let want = first.iter().chain(&last).map(|t| (t.0.clone(), t.1.clone(), t.2));
        let is = p.names.all.iter().map(|n| (n.id.file.as_deref().unwrap().into(), n.id.name.to_string(), n.is_object));
        assert!(want.eq(is), "{f:?}");
        assert_eq!(p.names.reached, first.len(), "{f:?}");
        not_reached += last.len();

        // what the host calls them
        let called = for_the_host(&f);
        for n in p.names.all.iter().filter(|n| n.is_object) {
            assert_eq!(*n.called.0, called[&(n.id.file.as_deref().unwrap().into(), n.id.name.to_string())], "{f:?}")
        }

        // the same program without any library
        let order: Vec<usize> = first.iter().map(|t| s.who(&t.0, &t.1)).collect();
        assert_eq!(what_it_does(&program(&s.one_by_one(&order))), what_it_does(&p), "{f:?}");

        // in which order the host hands the files over makes no difference
        let mut mixed = f.clone();
        for i in (2..mixed.0.len()).rev() {
            mixed.0.swap(i, 1 + rng.below(i))
        }
        assert_eq!(check(&mixed).map(|p| format!("{p:?}")), Ok(format!("{p:?}")), "{f:?}");
        // and whoever looks for them finds these and no others
        let mut found = vec![f.0[0].0.clone()];
        for next in 0.. {
            let Some(name) = found.get(next) else { break };
            let more = uses_in(name, rules::text(&f, name));
            found.extend(more.into_iter().filter(|n| !found.contains(n)).collect::<Vec<_>>())
        }
        assert!(found.iter().eq(p.lines.0.iter().map(|l| &l.0)), "{f:?}");
        by_others += s.found().iter().filter(|l| s.is_main(**l) && !s.uses(0).contains(l)).count() as u32
    }
    assert!(not_reached as u32 > games / 3 && by_others > games / 3, "{not_reached} {by_others}")
}

/// In the same games, somebody tries to use somebody else: by a name, or through somebody whom they can use. That works if they could
/// use that one in any other way too, and if not, the message says why.
#[test]
fn nobody_reaches_over_a_border() {
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    let mut count: BTreeMap<String, u32> = BTreeMap::new();
    let games = games(1000);
    for _ in 0..games {
        let s = Shelf::new(&mut rng);
        let name_is_alone = |i: usize| s.all.iter().filter(|o| o.name == s.all[i].name).count() == 1;
        let why_not = |f: usize, i: usize| {
            let (name, file) = (&s.all[i].name, &s.files[s.all[i].file]);
            let why = match s.library(s.all[i].file) {
                _ if s.library(f) == s.library(s.all[i].file) || s.is_main(s.all[i].file) && s.all[i].file > 0 => {
                    format!("is private in {file}.jk, so only that file can use it")
                }
                Some(library) => format!("is inside of the library {library}, so only that library can use it"),
                None => format!("is in {file}.jk, and a library cannot use files of the game"),
            };
            format!("{name} {why}")
        };
        // whether code in a file can use somebody, whoever it has them from
        let can_use = |f: usize, i: usize| {
            let (home, hides) = (s.all[i].file, s.all[i].hides);
            f == home || !hides && (s.library(f) == s.library(home) || home > 0 && s.is_main(home))
        };
        let mut tries: BTreeMap<&str, Vec<(usize, usize, String)>> = BTreeMap::new();
        for f in 0..s.files.len() {
            for i in (0..s.all.len()).filter(|i| !can_use(f, *i) && name_is_alone(*i)) {
                let code = format!("    function f() {{ n += all({}).count }}\n", s.all[i].name);
                tries.entry("by a name").or_default().push((f, i, code))
            }
            for i in s.there(f) {
                for (_, by) in s.all[i].names.iter().filter(|n| s.all[n.1].role != For::Lists) {
                    let it = s.other[f].get(by).filter(|_| s.all[*by].file != f).unwrap_or(&s.all[*by].name);
                    for (k, (way, to)) in s.all[*by].names.iter().enumerate() {
                        let is_data = s.all[*to].role == For::Lists;
                        let (what, code) = match way {
                            Way::Has => ("a part", format!("x.f{k}.n += 1")),
                            Way::Link => ("a link", format!("if x.f{k} {{ x.f{k}.n += 1 }}")),
                            Way::Keeps if is_data => ("a list of parts", format!("x.f{k}[0].n += 1")),
                            Way::Keeps => ("a list of objects", format!("for each it in x.f{k} {{ it.n += 1 }}")),
                            Way::Gives => ("a function", format!("let it = x.g{k}()\n        if it {{ it.n += 1 }}")),
                            _ => continue,
                        };
                        let code = format!("    function f(x: {it}) {{\n        {code}\n    }}\n");
                        tries.entry(what).or_default().push((f, *to, code))
                    }
                }
            }
        }
        for (what, mut tries) in tries {
            // those that are not possible are more interesting, and there are fewer of them
            if tries.iter().any(|t| !can_use(t.0, t.1)) && rng.below(4) > 0 {
                tries.retain(|t| !can_use(t.0, t.1))
            }
            let (f, i, code) = tries.remove(rng.below(tries.len()));
            let mut all = s.files();
            all.0[f].1 += &format!("part Hand {{\n    n = 0\n{code}}}\n");
            let can = can_use(f, i);
            match check(&all) {
                Ok(_) => assert!(can, "{what}: {code}{all:?}"),
                Err(e) => {
                    let Error { file, message, .. } = e;
                    assert!(!can, "{what}: {file}: {message}\n{code}{all:?}");
                    assert_eq!((&file, &message), (&all.0[f].0, &why_not(f, i)), "{what}: {code}{all:?}")
                }
            }
            *count.entry(format!("{what}, {}", if can { "open" } else { "closed" })).or_default() += 1
        }
    }
    println!("{count:#?}");
    assert!(count.len() == 11 && count.values().all(|n| *n > games / 50), "{count:?}")
}

/// Random games are edited again and again: folders and files get other names, people move, change, go and come back. Who is who after
/// that, and whether a running game can go on with it at all, is the same as if the files of the libraries were files of the game.
#[test]
fn who_is_who_as_without_libraries() {
    type Live = (Names, Past);
    let mut rng = Rng(0xa54f_f53a_5f1d_36f1);
    let mut count: BTreeMap<String, u32> = BTreeMap::new();
    let games = games(150);
    // parts that the game does not reach are somebody else, see reached.rs
    let only_reached = |s: &mut Shelf| {
        while let Some(i) = {
            let (f, all) = (s.files(), 0..s.all.len());
            let reached = reached(&f);
            let who = |i: &usize| (format!("{}.jk", s.files[s.all[*i].file]), s.all[*i].name.clone());
            all.filter(|i| s.is_there(*i)).find(|i| !reached.contains(&who(i)))
        } {
            s.take_out(i)
        }
    };
    let names = |f: &Files| check(f).map(|p| p.names);
    for _ in 0..games {
        let mut s = Shelf::new(&mut rng);
        only_reached(&mut s);
        if s.lines.iter().any(Vec::is_empty) {
            continue;
        }
        let begin = |new: Names| {
            let (who, past) = Names::default().go_on(&new, &Past::default(), &|_| false).unwrap();
            (Names { who, ..new }, past)
        };
        let mut live: [Live; 2] = [s.files(), s.without_libraries()].map(|f| begin(names(&f).unwrap()));
        // which number in one of them is which in the other one
        let mut same: BTreeMap<usize, usize> = BTreeMap::new();
        for step in 0..8 {
            let before = s.clone();
            let mut whats = vec![];
            for _ in 0..1 + rng.below(2) {
                whats.push(s.edit(&mut rng))
            }
            if whats.contains(&None) {
                s = before;
                continue;
            }
            only_reached(&mut s);
            let both = [s.files(), s.without_libraries()];
            if s.lines.iter().any(Vec::is_empty) || s.needs_another_name() {
                s = before;
                continue;
            }
            let new = both.each_ref().map(|f| names(f).unwrap_or_else(|e| panic!("{whats:?}: {e:?}\n{f:?}")));
            let in_level = rng.below(2) == 0;
            let [a, b] = [0, 1].map(|k| live[k].0.go_on(&new[k], &live[k].1, &|_| in_level));
            let tell =
                || format!("step {step}, {whats:?}: {a:?}\n{b:?}\n{:?}\n---- before\n{:?}", both[0], before.files());
            match (&a, &b) {
                (Ok((a, _)), Ok((b, _))) => {
                    let who = |k: usize, who: &[usize], i: usize| {
                        let path = match k {
                            0 => format!("{}.jk", s.files[s.all[i].file]),
                            _ if s.all[i].file == 0 => "game.jk".into(),
                            _ => format!("{}.jk", s.files[s.all[i].file].replace("libraries/", "of/")),
                        };
                        let is_it = |n: &Somebody| n.id.file.as_deref() == Some(&path) && *n.id.name == *s.all[i].name;
                        who[new[k].all.iter().position(is_it).unwrap()]
                    };
                    for i in (0..s.all.len()).filter(|i| s.is_there(*i)) {
                        let (a, b) = (who(0, a, i), who(1, b, i));
                        assert_eq!(*same.entry(a).or_insert(b), b, "{} is {a} and {b}, {}", s.all[i].name, tell())
                    }
                    assert_eq!(same.values().collect::<BTreeSet<_>>().len(), same.len(), "{}", tell());
                    whats.iter().flatten().for_each(|w| *count.entry(w.to_string()).or_default() += 1)
                }
                (Err(a), Err(b)) => {
                    // about the same one, or about another one that is in the way as well
                    assert_eq!(a.code, b.code);
                    *count.entry("refused".into()).or_default() += 1;
                    s = before;
                    continue;
                }
                _ => panic!("{}", tell()),
            }
            let [new_a, new_b] = new;
            let ((who_a, past_a), (who_b, past_b)) = (a.unwrap(), b.unwrap());
            live = [(Names { who: who_a, ..new_a }, past_a), (Names { who: who_b, ..new_b }, past_b)]
        }
    }
    println!("{count:#?}");
    assert!(count.len() == 10 && count.values().all(|n| *n > games / 20), "{count:?}")
}

/// Random edits of random games that run. Whatever does not go in, because it does not compile or because nobody can be certain who is
/// who, leaves everything as it was: the game cannot be told from one that nobody has edited.
#[test]
fn a_refused_edit_leaves_nothing_behind() {
    let mut rng = Rng(0x1f83_d9ab_fb41_bd6b);
    let (mut taken, mut refused, mut wrong) = (0, 0, 0);
    let games = games(10);
    for _ in 0..games {
        let mut s = Shelf::new(&mut rng);
        let f = s.files();
        let kinds: Vec<String> = program(&f).kinds.iter().map(|k| k.name.to_string()).collect();
        let mut both = Both::new(&f, &kinds.iter().map(|k| &**k).collect::<Vec<_>>());
        for world in [&mut both.w, &mut both.twin] {
            for (i, kind) in kinds.iter().enumerate() {
                let who = world.all(kind)[0];
                assert!(world.set_host_id(who, 70 + i as u64))
            }
        }
        for _ in 0..8 {
            let before = s.clone();
            // this also leaves games that do not compile
            _ = (0..1 + rng.below(2)).all(|_| s.edit(&mut rng).is_some());
            let f = s.files();
            let see = |w: &World| {
                let ids: Vec<_> = kinds
                    .iter()
                    .map(|k| w.all(k).iter().map(|who| (*who, w.host_id(*who))).collect::<Vec<_>>())
                    .collect();
                let kept = w.kept();
                format!(
                    "{} {} {ids:?} {:?} {:?}",
                    w.hash(),
                    w.live_tasks(),
                    w.tunings(),
                    (kept.versions, kept.kinds, kept.texts)
                )
            };
            let now = see(&both.w);
            match both.w.reload(&f) {
                Ok(()) => {
                    both.twin.reload(&f).unwrap();
                    taken += 1
                }
                Err(why) => {
                    assert_eq!(see(&both.w), now, "{why:?}: {f:?}");
                    *if why.code { &mut wrong } else { &mut refused } += 1;
                    s = before
                }
            }
            both.go_on(3)
        }
    }
    println!("{taken} taken, {refused} refused, {wrong} did not compile");
    assert!(taken > games && refused > games && wrong > games / 5)
}
