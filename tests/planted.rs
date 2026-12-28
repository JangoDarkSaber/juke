//! Mistakes that are planted on purpose. Tests are worth something if they notice when the compiler is wrong, and whether
//! they do can be tried out: tests/planted has one file of mistakes for each part of it, and each mistake names the test
//! that has to fail.
//!
//! `cargo test --test planted -- --ignored --nocapture` plants all of them, one after the other, in a copy of the
//! repository, and runs these tests there, first without any mistake. That takes more than ten minutes, because the compiler
//! is compiled again for each. `PLANT=near` only takes those that have this word in their name, in the test or in the name
//! of the file.
//!
//! Whether they still can be planted is looked at every time. Whoever changes a line of the compiler that is in there has to
//! write down the same mistake for the new one, and then run it.
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Debug)]
struct Mistake {
    list: &'static str,
    what: &'static str,
    /// Which file it is in, and which test has to notice it, as in `near::sparse_and_dense`.
    file: &'static str,
    test: (&'static str, &'static str),
    is: String,
    becomes: String,
}
/// In such a file, a mistake is a line that says what is wrong, a line with the file and the test, and then the lines that
/// are taken away and those that come in their place, as in a diff. Lines that begin with `#` are for people.
fn all() -> Vec<Mistake> {
    let files = std::fs::read_dir(root().join("tests/planted")).unwrap().map(|f| f.unwrap().path());
    let mut out = vec![];
    for file in files.collect::<BTreeSet<_>>() {
        let list: &str = file.file_stem().unwrap().to_string_lossy().into_owned().leak();
        let text: &str = std::fs::read_to_string(&file).unwrap().replace("\r\n", "\n").leak();
        let lines = text.lines().filter(|l| !l.starts_with('#')).collect::<Vec<_>>();
        for m in lines.split(|l| l.is_empty()).filter(|m| !m.is_empty()) {
            let [what, place, code @ ..] = m else { panic!("{list}: {m:?}") };
            let (file, test) = place.split_once(", ").unwrap_or_else(|| panic!("{list}, {what}: a file and a test"));
            let side = |c| code.iter().filter_map(|l| l.strip_prefix(c)).collect::<Vec<_>>().join("\n");
            let (is, becomes) = (side('-'), side('+'));
            assert!(code.iter().all(|l| l.starts_with(['-', '+'])), "{list}, {what}: neither old nor new");
            out.push(Mistake { list, what, file, test: test.split_once("::").expect("file::test"), is, becomes })
        }
    }
    out
}
fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn every_mistake_can_be_planted() {
    let all = all();
    for m in &all {
        let text = std::fs::read_to_string(root().join(m.file)).unwrap().replace("\r\n", "\n");
        let n = text.matches(&m.is).count();
        assert!(!m.is.is_empty() && m.is != m.becomes, "{}: nothing changes", m.what);
        assert_eq!(n, 1, "{}: this has to be in {} once\n{}", m.what, m.file, m.is);
        let tests = std::fs::read_to_string(root().join(format!("tests/{}.rs", m.test.0))).unwrap();
        assert!(tests.contains(&format!("fn {}()", m.test.1)), "{}: there is no test {}", m.what, m.test.1)
    }
    assert!(all.len() > 60, "{}", all.len())
}

/// Everything but what was built, and what git knows.
fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().map(Result::unwrap) {
        let (at, name) = (entry.path(), entry.file_name());
        if at.is_file() {
            std::fs::copy(&at, to.join(&name)).unwrap();
        } else if name != "target" && name != ".git" {
            copy(&at, &to.join(&name))
        }
    }
}
/// Runs one test in the copy. Gives back what it said if it failed. A test that never ends has failed as well.
fn fails(copy: &Path, (file, test): (&str, &str)) -> Option<String> {
    let (said, temporary) = (copy.join("said.txt"), copy.join("temporary"));
    let out = std::fs::File::create(&said).unwrap();
    // some mistakes end the whole program, and what it leaves behind must not be in the way of the next one
    let _ = std::fs::remove_dir_all(&temporary);
    std::fs::create_dir(&temporary).unwrap();
    let mut run = Command::new(env!("CARGO"));
    run.args(["test", "--locked", "-p", "juke", "--test", file, "--", "--exact", test]);
    run.current_dir(copy).env("CARGO_TARGET_DIR", copy.join("target"));
    ["TMPDIR", "TMP", "TEMP"].iter().for_each(|t| _ = run.env(t, &temporary));
    let mut run = run.stdout(out.try_clone().unwrap()).stderr(Stdio::from(out)).spawn().unwrap();
    let from = Instant::now();
    let done = loop {
        if let Some(done) = run.try_wait().unwrap() {
            break done.success();
        }
        if from.elapsed() > Duration::from_secs(600) {
            let _ = run.kill();
            let _ = run.wait();
            return Some("it did not end".into());
        }
        std::thread::sleep(Duration::from_millis(50))
    };
    let said = String::from_utf8_lossy(&std::fs::read(&said).unwrap()).into_owned();
    assert!(!said.contains("could not compile"), "this mistake is not even a program:\n{said}");
    assert!(said.contains("running 1 test"), "the test did not run:\n{said}");
    (!done).then_some(said)
}
#[test]
#[ignore = "compiles the compiler again for every mistake, and that takes ten minutes for all of them"]
fn every_mistake_is_noticed() {
    let words = std::env::var("PLANT").unwrap_or_default();
    // some are only about GCC
    let fits = |m: &Mistake| m.list != "gcc" || juke::toolchain::is_gcc();
    let is_wanted = |m: &Mistake| fits(m) && [m.list, m.what, m.test.1].iter().any(|t| t.contains(&words));
    let place = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("planted");
    // what has been built there before may stay
    for old in std::fs::read_dir(&place).into_iter().flatten().map(Result::unwrap).filter(|e| e.file_name() != "target")
    {
        if old.path().is_dir() { std::fs::remove_dir_all(old.path()) } else { std::fs::remove_file(old.path()) }
            .unwrap()
    }
    copy(root(), &place);
    let wanted: Vec<Mistake> = all().into_iter().filter(is_wanted).collect();
    // a test that fails anyway would notice everything
    for test in wanted.iter().map(|m| m.test).collect::<BTreeSet<_>>() {
        if let Some(said) = fails(&place, test) {
            panic!("{}::{} fails without any mistake:\n{said}", test.0, test.1)
        }
    }
    let (mut n, mut missed) = (0, vec![]);
    for m in wanted {
        let (file, from) = (place.join(m.file), Instant::now());
        let text = std::fs::read_to_string(&file).unwrap().replace("\r\n", "\n");
        std::fs::write(&file, text.replace(&m.is, &m.becomes)).unwrap();
        let noticed = fails(&place, m.test);
        std::fs::write(&file, text).unwrap();
        n += 1;
        // what the test said about it, in one line
        let why = noticed.as_deref().unwrap_or("MISSED").lines().skip_while(|l| !l.contains("panicked at")).nth(1);
        let why = why.or(noticed.as_deref().and_then(|n| n.lines().find(|l| l.contains("mistake in Juke"))));
        let state = if noticed.is_some() { "noticed" } else { "MISSED" };
        println!("{state} in {:.0} s by {}::{}: {}", from.elapsed().as_secs_f32(), m.test.0, m.test.1, m.what);
        println!("    {}", why.unwrap_or_default().chars().take(150).collect::<String>());
        if noticed.is_none() {
            missed.push(m.what)
        }
    }
    println!("{n} mistakes, {} of them missed", missed.len());
    assert!(n > 0 && missed.is_empty(), "{missed:#?}")
}
