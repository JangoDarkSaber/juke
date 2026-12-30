//! Finds a C compiler, runs it, and loads what comes out. The C is an intermediate step: nobody has to read it.
use crate::c;
use std::ffi::{CString, c_char, c_void};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};

/// Quick to compile and easy to look at in a debugger while the game is being made, or quick to run for playing.
/// Both give the same results, to the last bit.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Speed {
    Edit,
    Play,
    /// For testing the compiler: as for editing, but wherever shortcuts.rs has left out a look, somebody looks after all.
    /// If that leads to another place, the program ends at once.
    Check,
}
/// How every C file is compiled. The compiler may not reorder or merge calculations with numbers: that could change
/// the last bit of a result, and with it the game.
const ALWAYS: [&str; 8] = [
    "-Wno-parentheses-equality",
    "-std=gnu11",
    "-ffp-contract=off",
    "-fno-fast-math",
    "-g",
    "-Wall",
    "-Wno-unused-function",
    "-Wno-unknown-warning-option",
];

pub struct Library(*mut c_void);
#[cfg(unix)]
mod sys {
    use super::*;
    unsafe extern "C" {
        pub fn dlopen(file: *const c_char, how: i32) -> *mut c_void;
        pub fn dlsym(from: *mut c_void, name: *const c_char) -> *mut c_void;
        pub fn dlclose(it: *mut c_void) -> i32;
        pub fn dlerror() -> *const c_char;
    }
}
#[cfg(windows)]
mod sys {
    use super::*;
    unsafe extern "system" {
        pub fn LoadLibraryA(file: *const c_char) -> *mut c_void;
        pub fn GetProcAddress(from: *mut c_void, name: *const c_char) -> *mut c_void;
        pub fn FreeLibrary(it: *mut c_void) -> i32;
    }
}
impl Library {
    pub fn open(p: &Path) -> Result<Library, String> {
        let file = CString::new(p.to_string_lossy().as_bytes()).map_err(|e| e.to_string())?;
        // SAFETY: the name ends in a zero byte. What is loaded is what we have just compiled.
        #[cfg(unix)]
        let at = unsafe { sys::dlopen(file.as_ptr(), 2) };
        #[cfg(windows)]
        let at = unsafe { sys::LoadLibraryA(file.as_ptr()) };
        if at.is_null() {
            #[cfg(unix)]
            // SAFETY: after a failed dlopen there is a message.
            let why = unsafe { std::ffi::CStr::from_ptr(sys::dlerror()) }.to_string_lossy().into_owned();
            #[cfg(windows)]
            let why = std::io::Error::last_os_error().to_string();
            return Err(format!("cannot load {}: {why}", p.display()));
        }
        Ok(Library(at))
    }
    pub fn find(&self, name: &str) -> *mut c_void {
        let name = CString::new(name).expect("name");
        // SAFETY: the library is open for as long as this value exists.
        #[cfg(unix)]
        let at = unsafe { sys::dlsym(self.0, name.as_ptr()) };
        #[cfg(windows)]
        let at = unsafe { sys::GetProcAddress(self.0, name.as_ptr()) };
        assert!(!at.is_null(), "{name:?} is missing");
        at
    }
}
impl Drop for Library {
    fn drop(&mut self) {
        // SAFETY: opened once, closed once. Whoever uses its code keeps the library.
        #[cfg(unix)]
        unsafe {
            sys::dlclose(self.0)
        };
        #[cfg(windows)]
        unsafe {
            sys::FreeLibrary(self.0)
        };
    }
}

/// The C compiler: what JUKE_CC says, or clang, or else whatever is called cc or gcc.
pub fn compiler() -> Result<&'static str, String> {
    found().map(|c| &*c.0)
}
/// Whether that is GCC, whatever it is called.
pub fn is_gcc() -> bool {
    found().is_ok_and(|c| c.1)
}
fn found() -> Result<&'static (String, bool), String> {
    static FOUND: OnceLock<Option<(String, bool)>> = OnceLock::new();
    let ask = |c: String| {
        let it = Command::new(&c).arg("--version").output().ok().filter(|o| o.status.success())?;
        Some((c, String::from_utf8_lossy(&it.stdout).contains("Free Software Foundation")))
    };
    let all = || std::env::var("JUKE_CC").ok().into_iter().chain(["clang", "cc", "gcc"].map(String::from));
    FOUND
        .get_or_init(|| all().find_map(ask))
        .as_ref()
        .ok_or_else(|| "no C compiler was found. Install clang, or say where one is in the variable JUKE_CC".into())
}

/// A folder of our own that goes away with the last thing that is loaded from it.
pub struct Folder(pub PathBuf);
impl Folder {
    pub fn new() -> Result<Folder, String> {
        Folder::within(&std::env::temp_dir())
    }
    /// The same in another place. A program that crashes leaves its folders behind, and some day another one gets the same
    /// number, so a name can be taken. Whatever is there stays as it is, because it is not ours, and the next name is tried.
    pub fn within(place: &Path) -> Result<Folder, String> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        loop {
            let p = place.join(format!("juke-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
            match std::fs::create_dir(&p) {
                Ok(()) => return Ok(Folder(p)),
                Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
                Err(e) => return Err(format!("cannot make {}: {e}", p.display())),
            }
        }
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
/// A library that `compile` has made before, as it was read from its file. In a new folder it can be loaded again.
pub fn put_back(folder: &Path, name: &str, compiled: &[u8]) -> Result<PathBuf, String> {
    let to = folder.join(format!("{name}{}", std::env::consts::DLL_SUFFIX));
    std::fs::write(&to, compiled).map_err(|e| format!("cannot write {}: {e}", to.display()))?;
    Ok(to)
}
/// Compiles one C file into a library that can be loaded.
pub fn compile(folder: &Path, name: &str, c: &str, speed: Speed) -> Result<PathBuf, String> {
    compile_and_ask(folder, name, c, speed, &[]).map(|it| it.0)
}
/// The same with more options, and with what the C compiler says about it. That is for tests, which ask it what it has done.
pub fn compile_and_ask(
    folder: &Path,
    name: &str,
    c: &str,
    speed: Speed,
    more: &[&str],
) -> Result<(PathBuf, String), String> {
    let (from, to) = (folder.join(format!("{name}.c")), folder.join(format!("{name}{}", std::env::consts::DLL_SUFFIX)));
    let write = |p: &Path, s: &str| std::fs::write(p, s).map_err(|e| format!("cannot write {}: {e}", p.display()));
    write(&folder.join("juke_rt.h"), c::HEADER)?;
    write(&from, c)?;
    let mut run = Command::new(compiler()?);
    run.args(ALWAYS).arg(if speed == Speed::Play { "-O2" } else { "-O0" }).arg("-shared");
    if speed == Speed::Check {
        run.arg("-DV_CHECK");
    }
    if cfg!(unix) {
        run.args(["-fPIC", "-fvisibility=hidden"]);
    }
    if is_gcc() && speed == Speed::Play {
        // The first makes GCC look at `V_IN_GROUPS` and `V_TOGETHER` in juke_rt.h. The second says that nobody asks `errno`
        // whether a root went well, because older ones stop at that. With both, every calculation comes out as without.
        run.args(["-fopenmp-simd", "-fno-math-errno"]);
    }
    if !is_gcc() {
        // clang stops at 256 brackets inside of each other, and a program can have more
        run.arg("-fbracket-depth=4096");
    }
    run.args(more).arg("-I").arg(folder).arg(&from).arg("-o").arg(&to);
    if cfg!(target_os = "linux") {
        run.arg("-lm");
    }
    let out = run.output().map_err(|e| format!("cannot run {}: {e}", compiler().unwrap_or("clang")))?;
    let said = String::from_utf8_lossy(&out.stderr);
    if !out.status.success() {
        return Err(format!("the C compiler refused what Juke made. That is a mistake in Juke:\n{said}"));
    }
    Ok((to, said.into_owned()))
}
