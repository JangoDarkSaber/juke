//! How often somebody asks for memory, and how much. count.c does the counting, for C++, Rust and Juke alike, in a program
//! that was started with it. Only on Linux.
use juke::toolchain::Folder;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone, Copy, Default, Debug)]
pub struct Memory {
    /// How often memory was asked for.
    pub calls: i64,
    /// Bytes, now and at most.
    pub held: i64,
    pub most: i64,
}
#[cfg(target_os = "linux")]
mod c {
    use super::Memory;
    use std::ffi::{CStr, c_char, c_void};
    unsafe extern "C" {
        fn dlsym(from: *mut c_void, name: *const c_char) -> *mut c_void;
    }
    fn call(name: &CStr) -> Option<extern "C" fn()> {
        // SAFETY: these functions take nothing and give nothing back.
        unsafe {
            std::mem::transmute::<*mut c_void, Option<extern "C" fn()>>(dlsym(std::ptr::null_mut(), name.as_ptr()))
        }
    }
    pub fn begin() -> bool {
        call(c"counted_begin").map(|f| f()).is_some()
    }
    pub fn again() {
        call(c"counted_again").expect("begun")()
    }
    pub fn end() {
        call(c"counted_end").expect("begun")()
    }
    pub fn go_on() {
        call(c"counted_go_on").expect("begun")()
    }
    pub fn so_far() -> Memory {
        let mut out = [0i64; 3];
        // SAFETY: it writes three numbers, and `long` has 64 bits here.
        unsafe {
            let f = dlsym(std::ptr::null_mut(), c"counted_so_far".as_ptr());
            std::mem::transmute::<*mut c_void, extern "C" fn(*mut i64)>(f)(out.as_mut_ptr())
        }
        Memory { calls: out[0], held: out[1], most: out[2] }
    }
}
#[cfg(not(target_os = "linux"))]
mod c {
    use super::Memory;
    pub fn begin() -> bool {
        false
    }
    pub fn again() {}
    pub fn end() {}
    pub fn go_on() {}
    pub fn so_far() -> Memory {
        Memory::default()
    }
}
pub use c::{again, begin, end, go_on, so_far};

/// The counting, compiled, for programs that are started with it in front of the C library. Does nothing where that
/// cannot be done.
pub struct Counting(Option<(Folder, PathBuf)>);
impl Counting {
    pub fn new() -> Counting {
        let make = || {
            let folder = Folder::new().ok()?;
            let to = folder.0.join("count.so");
            let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("count.c");
            let mut cc = Command::new(juke::toolchain::compiler().ok()?);
            let made = cc.args(["-O2", "-shared", "-fPIC", "-o"]).arg(&to).arg(source).arg("-ldl").status();
            made.is_ok_and(|s| s.success()).then_some((folder, to))
        };
        Counting(if cfg!(target_os = "linux") { make() } else { None })
    }
    pub fn add_to(&self, run: &mut Command) {
        if let Some((_, to)) = &self.0 {
            run.env("LD_PRELOAD", to);
        }
    }
}
