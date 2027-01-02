//! The command `juke`, as somebody types it.
use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;
mod linked;

fn juke(args: &[&str]) -> (i32, String, String) {
    juke_in(Path::new(env!("CARGO_MANIFEST_DIR")), args)
}
fn juke_in(folder: &Path, args: &[&str]) -> (i32, String, String) {
    juke_by(&linked::Way { here: folder.into(), shell: None, path: String::new() }, args)
}
fn juke_by(way: &linked::Way, args: &[&str]) -> (i32, String, String) {
    let mut juke = Command::new(env!("CARGO_BIN_EXE_juke"));
    juke.args(args).current_dir(&way.here);
    if let Some(shell) = &way.shell {
        juke.env("PWD", shell);
    }
    let out = juke.output().unwrap();
    let text = |b| String::from_utf8(b).unwrap().replace("\r\n", "\n");
    (out.status.code().unwrap(), text(out.stdout), text(out.stderr))
}

#[test]
fn checking_a_file_says_that_it_is_fine_or_what_is_wrong_and_where() {
    for file in [
        "examples/player.jk",
        "examples/gems/gems.jk",
        "benchmarks/gameplay/crowd.jk",
        "benchmarks/gameplay/guards.jk",
        "benchmarks/gameplay/sparks.jk",
        "benchmarks/sprites/fast.jk",
        "benchmarks/sprites/painter.jk",
        "tests/replay.jk",
    ] {
        assert_eq!(juke(&["check", file]), (0, format!("{file} is fine\n"), "".into()));
    }
    let bad = std::env::temp_dir().join(format!("juke-command-{}.jk", std::process::id()));
    std::fs::write(&bad, "object Bird {\n    body: Body(size: 1m)\n}\n").unwrap();
    let name = bad.to_str().unwrap();
    let why = format!("{name}:2:22: a Body can be given its radius and its gravity, but not size\n");
    assert_eq!(juke(&["check", name]), (1, "".into(), why));
    std::fs::remove_file(&bad).unwrap();
    let (code, out, why) = juke(&["check", name]);
    assert!(code == 2 && out.is_empty() && why.starts_with(&format!("cannot read {name}: ")), "{why}");
}

/// A file with nothing but parts is for games that are still to come. It can be looked at, but not turned into a game.
#[test]
fn a_file_of_parts_can_be_checked_by_itself() {
    let folder = std::env::temp_dir().join(format!("juke-parts-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let put = |name: &str, text: &str| std::fs::write(folder.join(name), text).unwrap();
    let path = |name: &str| folder.join(name).to_str().unwrap().to_string();
    let (health, weapon) = (path("health.jk"), path("weapon.jk"));
    put("health.jk", "part Health {\n    left = 3\n    function hurt() { left -= 1 }\n}\n");
    put("weapon.jk", "use health\npart Weapon {\n    function hit(who: Health) { who.hurt() }\n}\n");
    let fine = |what: String| (0, format!("{what}. It has no object, so it is no game by itself\n"), String::new());
    assert_eq!(juke(&["check", &health]), fine(format!("{health} is fine")));
    assert_eq!(juke(&["check", &weapon]), fine(format!("{weapon} is fine, with 1 more file")));
    for what in ["c", "steps"] {
        let why = format!("{health}:1:1: there is no object in this file\n");
        assert_eq!(juke(&[what, &health]), (1, String::new(), why))
    }
    put("health.jk", "part Health {\n    left = 3\n    function hurt() { lefft -= 1 }\n}\n");
    assert_eq!(juke(&["check", &weapon]), (1, String::new(), format!("{health}:3:23: lefft is not defined\n")));
    // nothing at all is what is left of a file that is just being saved
    put("health.jk", "\n");
    let why = format!("{health}:1:1: there is no object in this file\n");
    assert_eq!(juke(&["check", &health]), (1, String::new(), why));
    std::fs::remove_dir_all(&folder).unwrap()
}

/// The language from before Juke is another language to `juke`. history/runtime/src/vm/native.rs tries its real files.
#[test]
fn a_file_of_the_reference_is_not_taken_for_juke() {
    let old = std::env::temp_dir().join(format!("juke-command-{}.vol", std::process::id()));
    std::fs::write(&old, "play module lab\n@tuning\nstruct Tuning {\n    run_speed: Speed = 6mps\n}\n").unwrap();
    let name = old.to_str().unwrap();
    let why = format!("{name}:2:1: @ does not belong here\n");
    assert_eq!(juke(&["check", name]), (1, "".into(), why));
    std::fs::remove_file(&old).unwrap();
}

#[test]
fn the_c_names_the_file_and_a_wrong_command_says_what_there_is() {
    let (code, c, _) = juke(&["c", "examples/player.jk"]);
    assert!(code == 0 && c.contains("examples/player.jk") && c.contains("juke_rt.h"));
    let (code, steps, _) = juke(&["steps", "examples/gems/gems.jk"]);
    let last = steps.lines().last().unwrap();
    let why = "asks one by one, because the question cannot be worked out for many at once";
    let gem = format!("line 267, Gem.update: this loop over everyone reads by row in 3 places, and {why}");
    assert!(code == 0 && last == gem, "{last}");
    for args in [&[][..], &["check"], &["paint", "examples/player.jk"], &["check", "a", "b"]] {
        let (code, out, why) = juke(args);
        assert!(code == 2 && out.is_empty() && why.starts_with("juke check FILE"), "{args:?}: {why}")
    }
}

/// `juke c FILE | head` is no error: whoever reads has seen enough.
#[test]
fn nobody_has_to_read_all_of_what_comes_out() {
    use std::{io::Read, process::Stdio};
    for what in ["c", "steps"] {
        let mut juke = Command::new(env!("CARGO_BIN_EXE_juke"))
            .args([what, "examples/gems/gems.jk"])
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut start = [0; 8];
        let mut from = juke.stdout.take().unwrap();
        from.read_exact(&mut start).unwrap();
        drop(from);
        let out = juke.wait_with_output().unwrap();
        assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stderr)), (Some(0), "".into()), "{what}");
        assert_eq!(&start, if what == "c" { b"#include" } else { b"Program " });
    }
}

/// Every other error is told, or half a file would look like a whole one.
#[test]
#[cfg(target_os = "linux")]
fn a_full_disk_is_an_error() {
    for what in ["check", "c", "steps"] {
        let full = std::fs::OpenOptions::new().write(true).open("/dev/full").unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_juke"))
            .args([what, "examples/player.jk"])
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .stdout(full)
            .output()
            .unwrap();
        let why = String::from_utf8(out.stderr).unwrap();
        assert!(out.status.code() == Some(2) && why.starts_with("cannot write what comes out: "), "{what}: {why}");
    }
}

/// The main file is enough. The others are found from its folder, wherever somebody calls the command, and only those count
/// that the game names.
#[test]
fn a_game_in_several_files_is_found_from_its_main_file() {
    let folder = std::env::temp_dir().join(format!("juke-files-{}", std::process::id()));
    std::fs::create_dir_all(folder.join("enemies")).unwrap();
    let put = |name: &str, text: &str| std::fs::write(folder.join(name), text).unwrap();
    put("arena.jk", "use hero\nuse enemies/wolf    // a file in a folder\nobject Arena { on update { } }\n");
    put("hero.jk", "object Hero { left = 3 }\n");
    put(
        "enemies/wolf.jk",
        "use hero\nuse arena\n\nobject Wolf {\n    foe: Hero?\n    on update { if foe { foe.left -= 1 } }\n}\n",
    );
    put("enemies/notes.jk", "nobody uses this\n");
    let (main, wolf) = (folder.join("arena.jk"), folder.join("enemies/wolf.jk"));
    let (main, wolf) = (main.to_str().unwrap(), wolf.to_str().unwrap());
    let fine = |n: &str| (0, format!("{main} is fine, with {n}\n"), String::new());
    assert_eq!(juke(&["check", main]), fine("2 more files"));
    // from inside of its folder as well, where the file has no folder in front of it
    let out =
        Command::new(env!("CARGO_BIN_EXE_juke")).args(["check", "arena.jk"]).current_dir(&folder).output().unwrap();
    assert_eq!(String::from_utf8(out.stdout).unwrap(), "arena.jk is fine, with 2 more files\n");
    let (code, c, _) = juke(&["c", main]);
    // where a debugger finds them. The message of a running game says it as the game does
    let at = |line: &str, file: &str| {
        c.lines().any(|l| l.starts_with(line) && l.contains("juke-files-") && l.ends_with(&format!("{file}\"")))
    };
    assert!(code == 0 && at("#line 6 ", "enemies/wolf.jk") && at("#line 3 ", "arena.jk"), "{c}");
    assert!(c.contains("{ \"arena.jk\", 0 }, { \"hero.jk\", 3 }, { \"enemies/wolf.jk\", 4 },"), "{c}");

    put("enemies/wolf.jk", "use hero\n\nobject Wolf {\n    foe: Heroo?\n}\n");
    let why = |at: &str, m: &str| (1, String::new(), format!("{at}: {m}\n"));
    assert_eq!(juke(&["check", main]), why(&format!("{wolf}:4:10"), "there is no type called Heroo"));
    put("hero.jk", "object Hero {\n");
    let hero = folder.join("hero.jk");
    let end = why(&format!("{}:1:1", hero.display()), "expected a name, but found the end of the file");
    assert_eq!(juke(&["check", main]), end);
    // small and capital letters differ on every machine, also where the disk does not care
    std::fs::rename(&hero, folder.join("hero.tmp")).unwrap();
    std::fs::rename(folder.join("hero.tmp"), folder.join("Hero.jk")).unwrap();
    assert_eq!(juke(&["check", main]), why(&format!("{main}:1:1"), "there is no file called hero.jk"));
    std::fs::remove_dir_all(&folder).unwrap();
}

/// A library can be looked at by itself, and it finds the same others as in a game. It does not matter from where somebody does that.
#[test]
fn a_library_can_be_checked_by_itself() {
    let root = std::env::temp_dir().join(format!("juke-library-{}", std::process::id()));
    let put = |name: &str, text: &str| {
        let path = root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap()
    };
    put("farm.jk", "use library weather\nobject Farm { wet: Wet }\n");
    put("libraries/weather/main.jk", "use clouds\nuse library wind\npart Wet {\n    sky: Sky\n    wind: Wind\n}\n");
    put("libraries/weather/clouds.jk", "part Sky { n = 1 }\n");
    put("libraries/wind/main.jk", "use more/gusts\npart Wind { n = 1 }\n");
    put("libraries/wind/more/gusts.jk", "object Gust { n = 1 }\n");
    let library = root.join("libraries/weather");
    let ways = [
        (root.clone(), "libraries/weather/main.jk"),
        (library.clone(), "main.jk"),
        (root.join("libraries"), "weather/main.jk"),
        (root.join("libraries/wind"), "../weather/main.jk"),
    ];
    for (folder, main) in &ways {
        assert_eq!(juke_in(folder, &["check", main]), (0, format!("{main} is fine, with 3 more files\n"), "".into()))
    }
    // the whole path, and the game
    let whole = library.join("main.jk").display().to_string();
    assert_eq!(juke(&["check", &whole]).0, 0);
    assert_eq!(juke_in(&root, &["check", "farm.jk"]).1, "farm.jk is fine, with 4 more files\n");
    // a mistake in another file, and in another library. Somebody can open what the message names
    for (file, text) in
        [("weather/clouds.jk", "part Sky { n = m }\n"), ("wind/more/gusts.jk", "object Gust { n = m }\n")]
    {
        let why = format!(":1:{}: m is not known here. A first value can only use tuning from above\n", text.len() - 3);
        let old = std::fs::read_to_string(root.join("libraries").join(file)).unwrap();
        put(&format!("libraries/{file}"), text);
        for (folder, main) in &ways {
            let (code, out, said) = juke_in(folder, &["check", main]);
            let place = folder.join(said.strip_suffix(&why).unwrap_or_else(|| panic!("{said}")));
            assert!(code == 1 && out.is_empty(), "{said}");
            let is = root.join("libraries").join(file);
            assert_eq!(place.canonicalize().unwrap(), is.canonicalize().unwrap(), "{said}")
        }
        // with a short name, if it can have one
        for main in ["farm.jk", "libraries/weather/main.jk"] {
            assert_eq!(juke_in(&root, &["check", main]), (1, String::new(), format!("libraries/{file}{why}")))
        }
        put(&format!("libraries/{file}"), &old)
    }
    // what is not there, seen from the library and from the game
    std::fs::remove_dir_all(root.join("libraries/wind")).unwrap();
    let why = "2:1: there is no library called wind. Its main file would be libraries/wind/main.jk\n";
    assert_eq!(juke_in(&library, &["check", "main.jk"]), (1, String::new(), format!("main.jk:{why}")));
    let why = format!("libraries/weather/main.jk:{why}");
    assert_eq!(juke_in(&root, &["check", "farm.jk"]), (1, String::new(), why));
    std::fs::remove_dir_all(&root).unwrap()
}

/// A text that stands in C, as it is meant. Every unusual character is written as `\` and three digits there.
fn out_of_c(text: &str) -> String {
    let mut parts = text.split('\\');
    let mut all = parts.next().unwrap().as_bytes().to_vec();
    for part in parts {
        all.push(u8::from_str_radix(&part[..3], 8).unwrap());
        all.extend(&part.as_bytes()[3..])
    }
    String::from_utf8(all).unwrap()
}
/// Several games can share a library that is somewhere else. In the folder `libraries` of each, there is only a link to it. It is
/// like a folder, whatever way somebody writes to it: it is called what the link is called, and finds the libraries that are next to
/// the link. What is around the place where the link leads to has nothing to do with the game.
#[test]
fn a_library_can_be_a_link() {
    let root = std::env::temp_dir().join(format!("juke+link-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (games, mut wrong) = (linked::games(&root), vec![]);
    for g in &games {
        let fine =
            |main: &str, n: u32, more: &str| (0, format!("{main} is fine, with {n} more files{more}\n"), String::new());
        let game = fine("game.jk", 3, "");
        assert_eq!(juke_in(&g.folder, &["check", "game.jk"]), game);
        // the shell can speak of another folder, if somebody else has started this
        let other = linked::Way { here: g.folder.clone(), shell: Some(g.inside()), path: String::new() };
        assert_eq!(juke_by(&other, &["check", "game.jk"]), game);
        for (way, g) in g.ways() {
            let at = |file: &str| way.path.clone() + file;
            let mut is = |what: &str, is: bool| {
                if !is {
                    wrong.push(format!("{what}: {} {}, in {}", g.library, at(""), way.here.display()))
                }
            };
            let alone = ". It has no object, so it is no game by itself";
            is("check", juke_by(&way, &["check", &at("main.jk")]) == fine(&at("main.jk"), 2, alone));
            is("check a demo", juke_by(&way, &["check", &at("demo.jk")]) == fine(&at("demo.jk"), 3, ""));
            // where a debugger finds the files. Each of them says what place it is from
            let (_, c, _) = juke_by(&way, &["c", &at("demo.jk")]);
            let lines = c
                .lines()
                .filter_map(|l| l.strip_prefix("#line ")?.split_once(' ')?.1.strip_prefix('"')?.strip_suffix('"'));
            let files: BTreeSet<String> = lines.filter(|f| *f != "juke").map(out_of_c).collect();
            let texts: BTreeSet<_> = files.iter().map(|f| std::fs::read_to_string(way.here.join(f)).ok()).collect();
            let all: BTreeSet<_> = g.found("demo.jk").into_iter().map(|f| Some(f.1)).collect();
            is("c", texts.len() > 1 && texts.is_subset(&all));
            // a mistake in every other file. Somebody can open what the message names
            for (name, text) in &g.found("main.jk")[1..] {
                let broken = text.replace("n = 1", "n = m");
                std::fs::write(g.folder.join(name), &broken).unwrap();
                let (code, _, why) = juke_by(&way, &["check", &at("main.jk")]);
                let file = why.split_once(": m is not known here").and_then(|w| w.0.rsplitn(3, ':').nth(2));
                is(
                    name,
                    code == 1
                        && file.is_some_and(|f| std::fs::read_to_string(way.here.join(f)).is_ok_and(|t| t == broken)),
                );
                std::fs::write(g.folder.join(name), text).unwrap()
            }
        }
    }
    assert!(wrong.is_empty(), "{} are wrong:\n{}", wrong.len(), wrong.join("\n"));
    std::fs::remove_dir_all(&root).unwrap()
}
