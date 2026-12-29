//! The engine and the game can have different floating-point settings on the same thread.
use juke::toolchain::{Folder, Library, compile};
use juke::{Speed, c};
use std::ffi::c_void;

#[test]
fn the_game_and_host_keep_their_own_settings() {
    run("");
    #[cfg(target_arch = "x86_64")]
    run("#define V_PORTABLE_FENV 1\n");
}

fn run(prefix: &str) {
    let src = format!("{prefix}{}\n{}", c::RUNTIME, include_str!("rounding.c"));
    let folder = Folder::new().unwrap();
    let path = compile(&folder.0, "rounding", &src, Speed::Play).unwrap();
    let library = Library::open(&path).unwrap();
    // SAFETY: check_rounding in rounding.c takes no arguments and returns a C int.
    let check = unsafe { std::mem::transmute::<*mut c_void, extern "C" fn() -> i32>(library.find("check_rounding")) };
    assert_eq!(check(), 0, "failed at this line of tests/rounding.c");
}
