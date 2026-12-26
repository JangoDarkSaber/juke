//! The command `juke`, as somebody types it.
use std::process::Command;

fn juke(args: &[&str]) -> (i32, String, String) {
    let root = env!("CARGO_MANIFEST_DIR");
    let out = Command::new(env!("CARGO_BIN_EXE_juke")).args(args).current_dir(root).output().unwrap();
    let text = |b| String::from_utf8(b).unwrap().replace("\r\n", "\n");
    (out.status.code().unwrap(), text(out.stdout), text(out.stderr))
}

#[test]
fn checking_a_file_says_that_it_is_fine_or_what_is_wrong_and_where() {
    for file in ["examples/gems/gems.jk", "examples/player.jk", "tests/replay.jk", "benchmarks/gameplay/guards.jk"] {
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
    for (new, old) in [
        ("examples/player.jk", "history/game/player.vol"),
        ("benchmarks/gameplay/guards.jk", "history/runtime/bench/guards.vol"),
        ("benchmarks/gameplay/sparks.jk", "history/runtime/bench/sparks.vol"),
    ] {
        assert_eq!(juke(&["check", new]).0, 0);
        let (code, _, why) = juke(&["check", old]);
        assert!(code == 1 && why.starts_with(&format!("{old}:")), "{why}");
    }
}

#[test]
fn the_c_names_the_file_and_a_wrong_command_says_what_there_is() {
    let (code, c, _) = juke(&["c", "examples/player.jk"]);
    assert!(code == 0 && c.contains("examples/player.jk") && c.contains("juke_rt.h"));
    for args in [&[][..], &["check"], &["paint", "examples/player.jk"], &["check", "a", "b"]] {
        let (code, out, why) = juke(args);
        assert!(code == 2 && out.is_empty() && why.starts_with("juke check FILE"), "{args:?}: {why}")
    }
}
