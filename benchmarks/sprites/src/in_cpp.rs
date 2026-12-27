//! The painter in C++. painter.cpp is compiled with the settings that Juke's own C gets, and reached through a small C
//! interface. JUKE_CXX says which compiler, and CXX_MORE what to tell it on top. Nobody has to have one.
use crate::{Draw, Instance, Painter, Sprite, View};
use juke::toolchain::{Folder, Library};
use std::ffi::c_void;
use std::path::Path;
use std::process::Command;
use std::rc::Rc;

const SOURCE: &str = include_str!("../painter.cpp");

type Any = *mut c_void;
/// The compiled file, for as long as somebody uses it. The functions are those at the end of painter.cpp.
pub struct Cpp {
    new: extern "C" fn(i32) -> Any,
    free: extern "C" fn(Any),
    load: extern "C" fn(Any, *const Sprite, usize),
    draw: extern "C" fn(Any, *const Sprite, usize, *const View) -> i32,
    instances: extern "C" fn(Any, *mut usize) -> *const Instance,
    draws: extern "C" fn(Any, *mut usize) -> *const Draw,
    _code: Library,
    _folder: Folder,
}
pub fn compiler() -> Option<String> {
    let works = |c: &String| Command::new(c).arg("--version").output().is_ok_and(|o| o.status.success());
    let usual = ["clang++", "c++", "g++"].map(String::from);
    std::env::var("JUKE_CXX").ok().into_iter().chain(from_visual_studio()).chain(usual).find(works)
}
/// On Windows: the Clang that Visual Studio brings. Microsoft's C++ headers refuse a Clang that is older than they expect,
/// and the one on the path can be. This one belongs to them.
fn from_visual_studio() -> Option<String> {
    let programs = std::env::var_os("ProgramFiles(x86)").filter(|_| cfg!(windows))?;
    let mut ask = Command::new(Path::new(&programs).join(r"Microsoft Visual Studio\Installer\vswhere.exe"));
    ask.args(["-utf8", "-latest", "-products", "*", "-property", "installationPath"]);
    ask.args(["-requires", "Microsoft.VisualStudio.Component.VC.Llvm.Clang"]);
    let place = String::from_utf8(ask.output().ok()?.stdout).ok()?;
    let computer = if cfg!(target_arch = "aarch64") { "ARM64" } else { "x64" };
    Some(format!(r"{}\VC\Tools\Llvm\{computer}\bin\clang++.exe", place.trim()))
}
impl Cpp {
    /// Nothing, if there is no C++ compiler. `fast` is level 2, as for playing.
    pub fn new(fast: bool) -> Option<Rc<Cpp>> {
        let folder = Folder::new().unwrap();
        let (from, to) = (folder.0.join("painter.cpp"), folder.0.join("painter.so"));
        std::fs::write(&from, SOURCE).unwrap();
        let more = std::env::var("CXX_MORE").unwrap_or_default();
        let mut run = Command::new(compiler()?);
        run.args(["-std=c++20", "-ffp-contract=off", "-fno-fast-math", "-g", "-Wall", "-shared"]);
        if cfg!(unix) {
            run.args(["-fPIC", "-fvisibility=hidden"]);
        }
        run.arg(if fast { "-O2" } else { "-O0" }).args(more.split_whitespace()).arg(&from).arg("-o").arg(&to);
        let out = run.output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let code = Library::open(&to).unwrap();
        // SAFETY: the types are those in painter.cpp, and the code stays for as long as this value.
        unsafe {
            use std::mem::transmute;
            Some(Rc::new(Cpp {
                new: transmute::<Any, extern "C" fn(i32) -> Any>(code.find("painter_new")),
                free: transmute::<Any, extern "C" fn(Any)>(code.find("painter_free")),
                load: transmute::<Any, extern "C" fn(Any, *const Sprite, usize)>(code.find("painter_load")),
                draw: transmute::<Any, extern "C" fn(Any, *const Sprite, usize, *const View) -> i32>(
                    code.find("painter_draw"),
                ),
                instances: transmute::<Any, extern "C" fn(Any, *mut usize) -> *const Instance>(
                    code.find("painter_instances"),
                ),
                draws: transmute::<Any, extern "C" fn(Any, *mut usize) -> *const Draw>(code.find("painter_draws")),
                _code: code,
                _folder: folder,
            }))
        }
    }
    pub fn painter(self: &Rc<Cpp>, which: Which) -> InCpp {
        InCpp { at: (self.new)(which as i32), code: self.clone() }
    }
}
#[derive(Clone, Copy, Debug)]
pub enum Which {
    Plain,
    Keys,
    Tuned,
    Blocks,
    Fast,
}
pub struct InCpp {
    at: Any,
    code: Rc<Cpp>,
}
impl InCpp {
    fn all<T>(&self, f: extern "C" fn(Any, *mut usize) -> *const T) -> &[T] {
        let mut n = 0;
        let at = f(self.at, &mut n);
        // SAFETY: the vector stays as it is until the next call that changes it, and that needs `&mut self`.
        if n == 0 { &[] } else { unsafe { std::slice::from_raw_parts(at, n) } }
    }
}
impl Painter for InCpp {
    fn load(&mut self, all: &[Sprite]) {
        (self.code.load)(self.at, all.as_ptr(), all.len())
    }
    fn draw(&mut self, all: &[Sprite], view: &View) -> bool {
        (self.code.draw)(self.at, all.as_ptr(), all.len(), view) != 0
    }
    fn pack(&self, to: &mut [Instance]) -> usize {
        let from = self.all(self.code.instances);
        to[..from.len()].copy_from_slice(from);
        from.len()
    }
    fn draws(&self) -> Vec<Draw> {
        self.all(self.code.draws).to_vec()
    }
}
impl Drop for InCpp {
    fn drop(&mut self) {
        (self.code.free)(self.at)
    }
}
