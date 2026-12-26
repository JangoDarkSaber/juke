//! The command `juke`, as somebody types it.
use std::process::Command;

fn juke(args: &[&str]) -> (i32, String, String) {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/..");
    let out = Command::new(env!("CARGO_BIN_EXE_juke")).args(args).current_dir(root).output().unwrap();
    let text = |b| String::from_utf8(b).unwrap().replace("\r\n", "\n");
    (out.status.code().unwrap(), text(out.stdout), text(out.stderr))
}

#[test]
fn checking_a_file_says_that_it_is_fine_or_what_is_wrong_and_where() {
    for file in ["game/gems.jk", "game/player.jk", "native/tests/replay.jk", "native/bench/guards.jk"] {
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

/// Next to some files there is one of the reference runtime with the same name, and it is another language to `juke`.
#[test]
fn a_file_of_the_reference_is_not_taken_for_juke() {
    for name in ["game/player", "native/bench/guards", "native/bench/sparks"] {
        assert_eq!(juke(&["check", &format!("{name}.jk")]).0, 0);
        let (code, _, why) = juke(&["check", &format!("{name}.vol")]);
        assert!(code == 1 && why.starts_with(&format!("{name}.vol:")), "{why}");
    }
}

#[test]
fn the_c_names_the_file_and_a_wrong_command_says_what_there_is() {
    let (code, c, _) = juke(&["c", "game/player.jk"]);
    assert!(code == 0 && c.contains("game/player.jk") && c.contains("juke_rt.h"));
    for args in [&[][..], &["check"], &["paint", "game/player.jk"], &["check", "a", "b"]] {
        let (code, out, why) = juke(args);
        assert!(code == 2 && out.is_empty() && why.starts_with("juke check FILE"), "{args:?}: {why}")
    }
}
