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
