//! How deep a program can go. What goes too deep has a message, and everything else runs. Neither depends on how large the
//! stack of the host is.
use juke::{Options, Speed, Value, World, c, check::check, room::DEEPEST, syntax::parse};

/// Functions that call each other in a row, each one deeper than the one before. The last one is the deepest place.
fn chain(n: usize, call: &str, last: &str) -> Vec<String> {
    let one = |i: usize| match i == n {
        false => format!(" function f{i}(v: number) {{ {} }}\n", call.replace("NEXT", &format!("f{}", i + 1))),
        true => format!(" function f{n}(v: number) {{ {last} }}\n"),
    };
    (0..=n).map(one).collect()
}
fn object(update: &str, functions: &[String]) -> String {
    format!("object A {{\n x = 1\n on update {{ {update} }}\n{}}}\n", functions.concat())
}
/// Hosts call from threads with little room. On macOS, all but the first one have half a megabyte.
fn in_a_small_thread<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    with(512, work)
}
fn with<T: Send + 'static>(kilobytes: usize, work: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::Builder::new().stack_size(kilobytes << 10).spawn(work).unwrap().join().unwrap()
}
fn wrong(src: String) -> String {
    let e = in_a_small_thread(move || check(&src).map(|_| ()).expect_err("this is too deep"));
    format!("{}:{}: {}", e.at.line, e.at.col, e.message)
}
const TOO_DEEP: &str =
    "this is nested too deeply: functions that call each other, with their blocks and brackets, can go 500 deep";

/// The compiler begins with whoever is written down first, and what it has seen once it does not look at again. So functions
/// in a row are tried in any order. What counts is how deep it goes from somebody who calls them.
#[test]
fn functions_in_a_row_have_a_limit() {
    assert_eq!(DEEPEST, 500);
    // the update, 498 functions, and what the last one adds
    let most = 497;
    for (n, fits) in [(most, true), (most + 1, false)] {
        for turn in [0, 1, 2, n / 2, n, n + 1] {
            for back in [false, true] {
                let mut row = chain(n, "NEXT(v)", "x += v");
                row.insert(0, " on update { f0(1) }\n".into());
                row.rotate_left(turn);
                if back {
                    row.reverse()
                }
                let src = format!("object A {{\n x = 1\n{}}}\n", row.concat());
                let e = in_a_small_thread(move || check(&src).map(|_| ()));
                assert_eq!(e.is_ok(), fits, "{n} in a row, turned by {turn}, back: {back}: {e:?}");
                assert_eq!(e.map_err(|e| e.message).err().as_deref(), (!fits).then_some(TOO_DEEP))
            }
        }
    }
    // the message is at the first function that is too deep, or at the call of one that has been seen before
    let mut row = chain(most + 1, "NEXT(v)", "x += v");
    assert_eq!(wrong(object("f0(1)", &row)), format!("{}:29: {TOO_DEEP}", most + 5));
    row.reverse();
    row.push(" on update { f0(1) }\n".into());
    assert_eq!(wrong(format!("object A {{\n x = 1\n{}}}\n", row.concat())), format!("{}:14: {TOO_DEEP}", most + 5));
    // what a function calls first is as deep as what it calls last
    row.insert(0, " function f() { f2(1)\n x += 1 }\n function g() { f()\n x += 1 }\n".into());
    let src = format!("object A {{\n x = 1\n{}}}\n", row.concat()).replace("f0(1) }", "g() }");
    assert_eq!(wrong(src), format!("{}:14: {TOO_DEEP}", most + 9));
    // blocks and brackets on the way count as well
    let in_blocks = "if x > 0 { for each i in 1 to 2 { NEXT(v) } }";
    assert!(check(&object("f0(1)", &chain(165, in_blocks, "x += v"))).is_ok());
    assert!(wrong(object("f0(1)", &chain(166, in_blocks, "x += v"))).ends_with(TOO_DEEP));
    // one after the other is not deep
    let wide: Vec<String> = (0..2000).map(|i| format!(" function f{i}() {{ x += 1 }}\n")).collect();
    let calls: String = (0..2000).map(|i| format!("f{i}()\n")).collect();
    assert!(check(&object(&calls, &wide)).is_ok());
}

/// Whatever somebody writes, or a program writes for them: there is a message, and the host goes on.
#[test]
fn nothing_is_too_deep_for_a_message() {
    let terms = |times: usize| (0..times).fold("x".to_string(), |x, _| format!("({x}{})", " + x".repeat(99)));
    let many = "this has too many terms";
    let nested = "this is nested too deeply";
    for (update, message) in [
        (format!("x = x{}", ".x".repeat(10_000)), many),
        (format!("x = f(1){}", ".f(1)".repeat(10_000)), many),
        (format!("x = x{}", "[0]".repeat(10_000)), many),
        (format!("x = {}", terms(11)), many),
        (format!("x = {}", terms(9)), TOO_DEEP),
        (format!("x = {}x{}", "(".repeat(10_000), ")".repeat(10_000)), nested),
        (format!("x = {}x", "-".repeat(10_000)), nested),
        (format!("{}{}", "if x > 0 { ".repeat(10_000), "}".repeat(10_000)), nested),
        (format!("if x > 0 {{ }}{}", " else if x > 0 { }".repeat(10_000)), nested),
    ] {
        let begins: String = update.chars().take(30).collect();
        let e = wrong(object(&update, &[" function f(v: number) { return v }\n".into()]));
        assert_eq!(e.split_once(": ").unwrap().1, message, "{begins}")
    }
    // a first value is worked out by the compiler itself
    let first = |times| format!("object A {{ x = {} }}", terms(times).replace('x', "1"));
    let deep = first(10);
    assert!(in_a_small_thread(move || check(&deep).is_ok()));
    assert!(wrong(first(11)).ends_with(many));
    // it begins again with every statement
    let long: String = "x = x + x + x\n".repeat(2000);
    assert!(check(&object(&long, &[])).is_ok())
}

/// The deepest programs that there can be, and what x is after their first tick. It begins as 1.
fn deepest() -> Vec<(f32, String)> {
    let wrap = |n: usize, a: &str, mid: &str, b: &str| format!("{}{mid}{}", a.repeat(n), b.repeat(n));
    let loops: String = (0..98).map(|i| format!("for each a{i} in all(A) {{ ")).collect();
    let sum = (0..4).fold("x".to_string(), |s, _| format!("({s}{})", " + x".repeat(99)));
    let id = [" function f(v: number) { return v + 1 }\n".to_string()];
    vec![
        (498.0, object("f0(1)", &chain(496, "NEXT(v + 1)", "x += v"))),
        (249.0, object("x = f0(1)", &chain(248, "return NEXT(v + 1)", "return v"))),
        (125.0, object("x = f0(1)", &chain(124, "if x > 0 { return NEXT(v) + 1 }\n return 2", "return v"))),
        (5.0, object(&wrap(98, "if x > 0 { ", "x = 5", " }"), &[])),
        (2.0, object(&format!("{loops}x += 1{}", " }".repeat(98)), &[])),
        (397.0, object(&format!("x = {sum}"), &[])),
        (99.0, object(&format!("x = {}", wrap(98, "(x + ", "x", ")")), &[])),
        (99.0, object(&format!("x = {}", wrap(98, "f(", "x", ")")), &id)),
    ]
}

/// They become games that run, for both speeds, on a thread with little room. The C compiler has to take them as well.
#[test]
fn the_deepest_programs_run() {
    for speed in [Speed::Edit, Speed::Play] {
        for (i, (want, src)) in deepest().into_iter().enumerate() {
            let got = in_a_small_thread(move || {
                let how = Options { speed, ..Default::default() };
                let mut w = World::new(&src, how).unwrap_or_else(|e| panic!("{i}: {}: {}", e.line, e.message));
                let a = w.spawn("A", "A", 0).unwrap();
                assert!(w.tick(&[]) && w.next_message().is_none());
                let x = w.get(a, "x");
                // only a comment is new, so it looks whether this is the same program
                w.reload(&format!("// new\n{src}")).unwrap();
                assert!(w.tick(&[]));
                x
            });
            assert_eq!(got, Some(Value::Num(want)), "{i}, {speed:?}")
        }
    }
}

/// Each part of the compiler has room for them, even if nearly nothing is left where it is called.
#[test]
fn every_part_of_the_compiler_brings_its_own_room() {
    let gems = include_str!("../examples/gems/gems.jk").to_string();
    for src in deepest().into_iter().map(|d| d.1).chain([gems]) {
        let write = move || (parse(&src).unwrap().len(), c::write(&check(&src).unwrap(), ""));
        assert!(with(128, write.clone()) == write())
    }
}
