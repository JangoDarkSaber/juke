//! Rust declarations for c_api/include/juke.h, and a small safe wrapper. The functions for games that make and destroy
//! their own objects are in objects.rs. Nothing else in here touches Juke, and both use nothing but the C interface.
use std::{ffi::c_char, marker::PhantomData, ptr::NonNull};

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Handle {
    slot: u32,
    generation: u32,
}
#[repr(C)]
pub(crate) struct RawDiagnostic {
    line: u32,
    column: u32,
    message: [u8; 256],
    field: [u8; 64],
    task: [u8; 64],
    owner: [u8; 64],
}
/// A file of a game: its name, as in `enemies/wolf.jk`, and its text. The first one is the main file.
pub type File = (String, String);
#[repr(C)]
pub(crate) struct RawFile {
    name: *const c_char,
    name_length: usize,
    source: *const c_char,
    length: usize,
}
pub(crate) fn raw(files: &[File]) -> Vec<RawFile> {
    let one = |(name, source): &File| RawFile {
        name: name.as_ptr().cast(),
        name_length: name.len(),
        source: source.as_ptr().cast(),
        length: source.len(),
    };
    files.iter().map(one).collect()
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Input {
    pub object: Handle,
    pub move_x: f32,
    pub move_y: f32,
    pub flags: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Move {
    pub object: Handle,
    pub host_id: u64,
    pub dx: f32,
    pub dy: f32,
    pub dz: f32,
    reserved: u32,
}
#[repr(C)]
struct RawMessage {
    is_fault: u32,
    was_undone: u32,
    tick: u64,
    text: [u8; 256],
}
/// Something for whoever makes the game.
#[derive(Clone, PartialEq, Debug)]
pub struct Told {
    pub fault: bool,
    /// The step that said it has failed later, so what it tells about has not happened.
    pub undone: bool,
    pub text: String,
}
#[repr(C)]
struct RawTuning {
    name: [u8; 64],
    ty: [u8; 32],
    default_value: f32,
}
const _: () = assert!(
    size_of::<RawDiagnostic>() == 456
        && size_of::<Input>() == 20
        && size_of::<Move>() == 32
        && size_of::<RawMessage>() == 272
        && size_of::<RawTuning>() == 100
);
pub const ON_GROUND: u32 = 1;
pub const JUMP: u32 = 2;
pub const DASH: u32 = 4;
#[repr(C)]
pub(crate) struct RawWorld {
    _private: [u8; 0],
}
type Status = i32;
const OK: Status = 0;

unsafe extern "C" {
    fn juke_abi_version() -> u32;
    fn juke_world_create(
        source: *const c_char,
        length: usize,
        hz: u32,
        max_tasks: u32,
        out: *mut *mut RawWorld,
        why: *mut RawDiagnostic,
    ) -> Status;
    fn juke_world_destroy(world: *mut RawWorld);
    fn juke_spawn(
        world: *mut RawWorld,
        ty: *const c_char,
        ty_len: usize,
        name: *const c_char,
        name_len: usize,
        host_id: u64,
        out: *mut Handle,
    ) -> Status;
    fn juke_despawn(world: *mut RawWorld, object: Handle) -> Status;
    fn juke_live_tasks(world: *const RawWorld) -> u32;
    fn juke_tick(world: *mut RawWorld, inputs: *const Input, count: usize) -> Status;
    fn juke_moves(world: *mut RawWorld, out: *mut *const Move, count: *mut usize) -> Status;
    fn juke_reload(world: *mut RawWorld, source: *const c_char, length: usize, why: *mut RawDiagnostic) -> Status;
    fn juke_reload_files(
        world: *mut RawWorld,
        files: *const RawFile,
        count: usize,
        which: *mut usize,
        why: *mut RawDiagnostic,
    ) -> Status;
    fn juke_use_at(source: *const c_char, length: usize, index: usize, name: *mut c_char, room: usize) -> Status;
    fn juke_file_use_at(file: *const RawFile, index: usize, name: *mut c_char, room: usize) -> Status;
    fn juke_tuning_count(world: *const RawWorld) -> usize;
    fn juke_tuning_at(world: *const RawWorld, index: usize, out: *mut RawTuning) -> Status;
    fn juke_get_tuning(
        world: *const RawWorld,
        object: Handle,
        name: *const c_char,
        length: usize,
        value: *mut f32,
        is_override: *mut u32,
    ) -> Status;
    fn juke_set_override(
        world: *mut RawWorld,
        object: Handle,
        name: *const c_char,
        length: usize,
        value: f32,
    ) -> Status;
    fn juke_clear_override(world: *mut RawWorld, object: Handle, name: *const c_char, length: usize) -> Status;
    fn juke_next_message(world: *mut RawWorld, out: *mut RawMessage) -> u32;
    fn juke_next_ending(world: *mut RawWorld, out: *mut RawMessage) -> u32;
    fn juke_state_hash(world: *const RawWorld) -> u64;
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())]).into_owned()
}
pub(crate) fn blank() -> RawDiagnostic {
    RawDiagnostic { line: 0, column: 0, message: [0; 256], field: [0; 64], task: [0; 64], owner: [0; 64] }
}

/// Why a save was turned down. `task` is set when it only has to wait for running code to finish.
#[derive(Clone, PartialEq, Debug)]
pub struct Refusal {
    /// Nothing if the game is in one file.
    pub file: String,
    pub line: u32,
    pub message: String,
    pub task: String,
}
impl From<RawDiagnostic> for Refusal {
    fn from(d: RawDiagnostic) -> Self {
        let mut message = text(&d.message);
        // There was no more room. What is missing can be how to keep the order of the game, so nobody should take this for all of it
        if message.len() + 4 >= d.message.len() {
            message += " ... (juke check says all of it)"
        }
        Refusal { file: String::new(), line: d.line, message, task: text(&d.task) }
    }
}
impl Refusal {
    /// `line 5`, or `line 5 of enemies.jk`.
    pub fn place(&self) -> String {
        if self.file.is_empty() {
            format!("line {}", self.line)
        } else {
            format!("line {} of {}", self.line, self.file)
        }
    }
    pub(crate) fn of(files: &[File], which: usize, why: RawDiagnostic) -> Refusal {
        let file = files.get(which).filter(|_| files.len() > 1).map(|f| f.0.clone()).unwrap_or_default();
        Refusal { file, ..why.into() }
    }
}
/// The files that this one names with `use`, such as `enemies.jk`. This is for the files of a game.
pub fn uses(source: &str) -> Vec<String> {
    named(|i, name, room| unsafe { juke_use_at(source.as_ptr().cast(), source.len(), i, name, room) })
}
/// The same for every file, also for one in a library, where a path begins in another folder.
pub fn uses_in(file: &File) -> Vec<String> {
    let file = raw(std::slice::from_ref(file));
    named(|i, name, room| unsafe { juke_file_use_at(file.as_ptr(), i, name, room) })
}
fn named(at: impl Fn(usize, *mut c_char, usize) -> Status) -> Vec<String> {
    let one = |i| {
        let mut name = [0u8; 1024];
        (at(i, name.as_mut_ptr().cast(), name.len()) == OK).then(|| text(&name))
    };
    (0..).map_while(one).collect()
}
pub struct Tuning {
    pub name: String,
    pub ty: String,
    pub value: f32,
}

/// One Juke world. The raw pointer keeps it on the thread that made it.
pub struct Juke {
    pub(crate) raw: NonNull<RawWorld>,
    _one_thread: PhantomData<*mut ()>,
}
impl Juke {
    pub fn new(source: &str, hz: u32, max_tasks: u32) -> Result<Self, Refusal> {
        // SAFETY: every pointer below comes from a live Rust value and is only read or written during the call.
        assert_eq!(unsafe { juke_abi_version() }, 1, "this host was written for version 1 of juke.h");
        let (mut out, mut why) = (std::ptr::null_mut(), blank());
        let status =
            unsafe { juke_world_create(source.as_ptr().cast(), source.len(), hz, max_tasks, &mut out, &mut why) };
        if status == OK { Ok(Juke::from_raw(out)) } else { Err(why.into()) }
    }
    /// Takes over a world that the library has just made.
    pub(crate) fn from_raw(raw: *mut RawWorld) -> Juke {
        Juke { raw: NonNull::new(raw).expect("a world"), _one_thread: PhantomData }
    }
    pub fn spawn(&mut self, ty: &str, name: &str, host_id: u64) -> Option<Handle> {
        let mut h = Handle { slot: 0, generation: 0 };
        (unsafe {
            juke_spawn(
                self.raw.as_ptr(),
                ty.as_ptr().cast(),
                ty.len(),
                name.as_ptr().cast(),
                name.len(),
                host_id,
                &mut h,
            )
        } == OK)
            .then_some(h)
    }
    /// Removes an object and everything it was doing. Returns false if it was already gone.
    pub fn despawn(&mut self, h: Handle) -> bool {
        unsafe { juke_despawn(self.raw.as_ptr(), h) == OK }
    }
    pub fn live_tasks(&self) -> u32 {
        unsafe { juke_live_tasks(self.raw.as_ptr()) }
    }
    /// Advances one step and returns the movement the gameplay code asked for.
    pub fn tick(&mut self, inputs: &[Input]) -> Option<&[Move]> {
        let (mut out, mut n) = (std::ptr::null(), 0);
        unsafe {
            if juke_tick(self.raw.as_ptr(), inputs.as_ptr(), inputs.len()) != OK
                || juke_moves(self.raw.as_ptr(), &mut out, &mut n) != OK
            {
                return None;
            }
            Some(if n == 0 { &[] } else { std::slice::from_raw_parts(out, n) }) // borrowed from self, so no other call can happen while it is held
        }
    }
    pub fn reload(&mut self, source: &str) -> Result<(), Refusal> {
        let mut why = blank();
        if unsafe { juke_reload(self.raw.as_ptr(), source.as_ptr().cast(), source.len(), &mut why) } == OK {
            Ok(())
        } else {
            Err(why.into())
        }
    }
    /// The same for a game in several files.
    pub fn reload_files(&mut self, files: &[File]) -> Result<(), Refusal> {
        let (mut which, mut why, from) = (0, blank(), raw(files));
        let status = unsafe { juke_reload_files(self.raw.as_ptr(), from.as_ptr(), from.len(), &mut which, &mut why) };
        if status == OK { Ok(()) } else { Err(Refusal::of(files, which, why)) }
    }
    pub fn tuning(&self) -> Vec<Tuning> {
        (0..unsafe { juke_tuning_count(self.raw.as_ptr()) })
            .filter_map(|i| {
                let mut t = RawTuning { name: [0; 64], ty: [0; 32], default_value: 0.0 };
                (unsafe { juke_tuning_at(self.raw.as_ptr(), i, &mut t) } == OK).then(|| Tuning {
                    name: text(&t.name),
                    ty: text(&t.ty),
                    value: t.default_value,
                })
            })
            .collect()
    }
    /// The value this object uses, and whether it is the object's own.
    pub fn tuned(&self, h: Handle, name: &str) -> Option<(f32, bool)> {
        let (mut v, mut own) = (0.0, 0);
        (unsafe { juke_get_tuning(self.raw.as_ptr(), h, name.as_ptr().cast(), name.len(), &mut v, &mut own) } == OK)
            .then_some((v, own != 0))
    }
    pub fn set_own(&mut self, h: Handle, name: &str, value: Option<f32>) -> bool {
        (unsafe {
            match value {
                Some(v) => juke_set_override(self.raw.as_ptr(), h, name.as_ptr().cast(), name.len(), v),
                None => juke_clear_override(self.raw.as_ptr(), h, name.as_ptr().cast(), name.len()),
            }
        }) == OK
    }
    /// Messages from gameplay code.
    pub fn messages(&mut self) -> Vec<Told> {
        self.all(juke_next_message)
    }
    /// Tasks that something ended early, and why.
    pub fn endings(&mut self) -> Vec<Told> {
        self.all(juke_next_ending)
    }
    fn all(&mut self, next: unsafe extern "C" fn(*mut RawWorld, *mut RawMessage) -> u32) -> Vec<Told> {
        let mut out = vec![];
        let mut m = RawMessage { is_fault: 0, was_undone: 0, tick: 0, text: [0; 256] };
        while unsafe { next(self.raw.as_ptr(), &mut m) } != 0 {
            out.push(Told { fault: m.is_fault != 0, undone: m.was_undone != 0, text: text(&m.text) })
        }
        out
    }
    pub fn hash(&self) -> u64 {
        unsafe { juke_state_hash(self.raw.as_ptr()) }
    }
}
impl Drop for Juke {
    fn drop(&mut self) {
        unsafe { juke_world_destroy(self.raw.as_ptr()) }
    }
}
