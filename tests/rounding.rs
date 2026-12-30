//! The engine and the game can have different floating-point settings on the same thread.
use juke::toolchain::{Folder, Library, compile};
use juke::{Options, Speed, Value, World, c};
use std::ffi::c_void;

#[test]
fn the_game_and_host_keep_their_own_settings() {
    run("");
    #[cfg(target_arch = "x86_64")]
    run("#define V_PORTABLE_FENV 1\n");
}

/// The compiler works on the thread of the host as well. A game that is loaded or edited there has the same numbers in it.
#[test]
fn a_game_has_the_same_numbers_whatever_the_host_does_while_loading() {
    let (_folder, library) = compiled("");
    // SAFETY: both take and give a C int.
    let [host_does, host_still_does] = ["host_does", "host_still_does"]
        .map(|f| unsafe { std::mem::transmute::<*mut c_void, extern "C" fn(i32) -> i32>(library.find(f)) });
    let game = |by: &str| {
        let many: String = (1..500).map(|i| format!("    a{i} = 0.{i:03} * {by}\n")).collect();
        format!(
            "object A {{\n{many}    tiny = 1 / 100000000000000000000000000000000000000 / 100\n    x = 0\n    on update {{ x += 0.7 / 3 }}\n}}"
        )
    };
    // what comes out, the first time and after an edit
    let play = |host: i32| {
        assert!(host_does(host) == 1);
        let mut w = World::new(&game("1.1"), Options { speed: Speed::Edit, ..Default::default() }).unwrap();
        let loaded = host_still_does(host) == 1;
        let a = w.spawn("A", "a", 0).unwrap();
        w.tick(&[]);
        let first = w.hash();
        w.reload(&game("0.9")).unwrap();
        w.tick(&[]);
        let (edited, tiny, still) = (w.hash(), w.get(a, "tiny"), host_still_does(host) == 1);
        assert!(host_does(0) == 1);
        assert!(loaded && still, "the host has not got its settings back");
        (first, edited, tiny)
    };
    let usual = play(0);
    assert!(matches!(usual.2, Some(Value::Num(v)) if v > 0.0 && v < f32::MIN_POSITIVE), "{usual:?}");
    for host in 1..8 {
        assert_eq!(play(host), usual, "host {host}")
    }
}

fn compiled(prefix: &str) -> (Folder, Library) {
    let src = format!("{prefix}{}\n{}", c::RUNTIME, include_str!("rounding.c"));
    let folder = Folder::new().unwrap();
    let path = compile(&folder.0, "rounding", &src, Speed::Play).unwrap();
    let library = Library::open(&path).unwrap();
    (folder, library)
}
fn run(prefix: &str) {
    let (_folder, library) = compiled(prefix);
    // SAFETY: check_rounding in rounding.c takes no arguments and returns a C int.
    let check = unsafe { std::mem::transmute::<*mut c_void, extern "C" fn() -> i32>(library.find("check_rounding")) };
    assert_eq!(check(), 0, "failed at this line of tests/rounding.c");
}
