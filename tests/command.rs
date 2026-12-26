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
    for args in [&[][..], &["check"], &["paint", "examples/player.jk"], &["check", "a", "b"]] {
        let (code, out, why) = juke(args);
        assert!(code == 2 && out.is_empty() && why.starts_with("juke check FILE"), "{args:?}: {why}")
    }
}
