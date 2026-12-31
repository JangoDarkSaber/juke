//! A running game: the native world, and the versions of the code that it has been given.
use crate::files::{Files, Lines};
use crate::names::{Names, Past};
use crate::toolchain::{Folder, Library, Speed, compile, put_back};
use crate::{c, check, facts, ir, shortcuts};
use std::arch::asm;
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::mem::{offset_of, size_of};
use std::sync::{Arc, Mutex, Weak};

/// Someone in the level. Stays valid as a question after that one is gone.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[repr(transparent)]
pub struct Link(pub u64);
#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub struct Input {
    pub object: Link,
    pub x: f32,
    pub y: f32,
    pub flags: u32,
    reserved: u32,
}
impl Input {
    pub fn new(object: Link, x: f32, y: f32, on_ground: bool, jump: bool, dash: bool) -> Input {
        Input { object, x, y, flags: on_ground as u32 | (jump as u32) << 1 | (dash as u32) << 2, reserved: 0 }
    }
}
#[derive(Clone, Copy, PartialEq, Debug)]
#[repr(C)]
pub struct Move {
    pub object: Link,
    pub host_id: u64,
    pub d: [f32; 3],
    reserved: u32,
}
#[repr(C)]
struct RawEvent {
    what: u32,
    reserved: u32,
    object: Link,
    host_id: u64,
    text: *const c_char,
}
/// Something that the world outside has to know. It is only told once the step that did it is over and cannot fail.
#[derive(Clone, PartialEq, Debug)]
pub enum Event {
    /// Gameplay code has made an object of this kind. Its fields can be read already.
    Made { object: Link, kind: String },
    /// Gameplay code has destroyed an object. `host_id` is what the world outside called it.
    Gone { object: Link, host_id: u64 },
    /// `cue("coin")`: a sound, some sparks, or whatever the world outside makes of it.
    Cue { object: Link, host_id: u64, name: String },
}
#[repr(C)]
struct RawMessage {
    is_fault: u32,
    was_undone: u32,
    tick: u64,
    text: [c_char; 256],
}
#[derive(Clone, PartialEq, Debug)]
pub struct Message {
    pub fault: bool,
    /// Said by a step that failed later. Everything else that the step did has been put back.
    pub undone: bool,
    pub tick: u64,
    pub text: String,
}
#[repr(C)]
struct RawRefusal {
    line: i32,
    message: [c_char; 512],
    field: [c_char; 192],
    task: [c_char; 96],
    owner: [c_char; 64],
}
/// Why new code was not taken. The old code goes on.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Refusal {
    /// The code itself is wrong, or else it does not fit the game that is running.
    pub code: bool,
    /// Which file the line is in. Nothing if the game is in one file.
    pub file: String,
    pub line: u32,
    pub col: u32,
    pub message: String,
    pub field: String,
    pub task: String,
    pub owner: String,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Value {
    Num(f32),
    Bool(bool),
    Link(Link),
    /// A place, a direction or a velocity. Only lists give one back in one piece.
    Vec([f32; 3]),
}

macro_rules! runtime {
    ($($name:ident($($arg:ty),*) $(-> $ret:ty)?;)*) => {
        #[allow(non_snake_case)]
        struct Runtime { _library: Library, _folder: Folder, $($name: unsafe extern "C" fn($($arg),*) $(-> $ret)?),* }
        impl Runtime {
            fn load(library: Library, folder: Folder) -> Runtime {
                // SAFETY: these are the functions of juke_rt.c, with the types that they have there.
                unsafe { Runtime { $($name: std::mem::transmute::<*mut c_void, unsafe extern "C" fn($($arg),*) $(-> $ret)?>(library.find(stringify!($name)))),*, _library: library, _folder: folder } }
            }
        }
    };
}
type Raw = *mut c_void;
runtime! {
    vr_new(c_int, c_int, c_int, c_int) -> Raw;
    vr_free(Raw);
    vr_adopt(Raw, *const c_void, *mut RawRefusal) -> c_int;
    vr_move_over(Raw, *const c_void);
    vr_needs(Raw, *const c_void) -> c_int;
    vr_kept(Raw, *mut [c_int; 3]);
    vr_spawn(Raw, *const c_char, *const c_char, u64) -> Link;
    vr_despawn(Raw, Link) -> c_int;
    vr_tick_noting(Raw, *const Input, usize, *mut c_int) -> c_int;
    vr_moves(Raw, *mut usize) -> *const Move;
    vr_events(Raw, *mut usize) -> *const RawEvent;
    vr_message(Raw, c_int, *mut RawMessage) -> c_int;
    vr_live_tasks(Raw) -> c_int;
    vr_exists(Raw, Link) -> c_int;
    vr_now(Raw) -> i64;
    vr_field(Raw, Link, *const c_char, *mut c_int) -> *mut c_void;
    vr_list(Raw, Link, *const c_char, *mut c_int, *mut usize) -> *const c_void;
    vr_set_list(Raw, Link, *const c_char, *const f32, usize) -> c_int;
    vr_all(Raw, *const c_char, *mut Link, usize) -> usize;
    vr_numbers(Raw, *const c_char, *const c_char, *mut usize) -> *const f32;
    vr_places(Raw, *const c_char, *mut [*const f32; 3], *mut usize) -> c_int;
    vr_radii(Raw, *const c_char, *mut usize) -> *const f32;
    vr_host_id(Raw, Link) -> *mut u64;
    vr_get_tuning(Raw, Link, *const c_char, *mut f32, *mut c_int) -> c_int;
    vr_set_tuning(Raw, Link, *const c_char, *const f32) -> c_int;
    vr_hash(Raw) -> u64;
}
// SAFETY: the functions keep nothing of their own. Everything is in the world that they are given.
unsafe impl Send for Runtime {}
unsafe impl Sync for Runtime {}

macro_rules! numbers {
    ($($name:ident: $ty:ty = $n:literal, $there:literal;)*) => {
        $(const $name: $ty = $n;)*
        const NUMBERS: &[(&str, usize)] = &[$(($there, $n)),*];
    };
}
// what the runtime says that a field or a list holds, and what has happened
numbers! {
    NUM: c_int = 0, "V_NUM";
    BOOL: c_int = 1, "V_BOOL";
    LINK: c_int = 2, "V_LINK";
    NUMS: c_int = 5, "V_NUMS";
    VECS: c_int = 6, "V_VECS";
    LINKS: c_int = 7, "V_LINKS";
    MADE: u32 = 0, "V_MADE";
    GONE: u32 = 1, "V_GONE_NOW";
}
/// Everything that is written down here and in the runtime as well. The C compiler looks whether it is the same there. So a
/// mistake has a message, instead of reading somewhere else in memory.
fn the_same() -> String {
    macro_rules! places {
        ($($there:literal is $here:ty, with $($field:ident)*;)*) => { vec![$(
            (format!("sizeof({})", $there), size_of::<$here>()),
            $((format!("offsetof({}, {})", $there, stringify!($field)), offset_of!($here, $field)),)*
        )*] };
    }
    let mut all = places! {
        "VLink" is Link, with;
        "VInput" is Input, with object x y flags;
        "VMove" is Move, with object host_id d;
        "VEvent" is RawEvent, with what object host_id text;
        "VMessage" is RawMessage, with is_fault was_undone tick text;
        "VRefusal" is RawRefusal, with line message field task owner;
    };
    let limits = [("V_BUDGET", facts::MOST_TURNS as usize), ("V_MOST_SECONDS", facts::MOST_SECONDS as usize)];
    all.extend(NUMBERS.iter().chain(&limits).map(|(name, n)| (name.to_string(), *n)));
    all.iter().map(|(c, n)| format!("_Static_assert({c} == {n}, \"Juke takes {c} for {n}\");\n")).collect()
}

/// The runtime is compiled once in this process, and shared by all worlds. The last one takes the library and its folder
/// with it, so a process without a world has nothing on the disk. What the C compiler has made stays in memory, and the
/// next world only has to put it into a folder again.
fn runtime() -> Result<Arc<Runtime>, String> {
    static NOW: Mutex<(Weak<Runtime>, Vec<u8>)> = Mutex::new((Weak::new(), vec![]));
    let mut now = NOW.lock().unwrap_or_else(|e| e.into_inner());
    let (runs, compiled) = &mut *now;
    if let Some(r) = runs.upgrade() {
        return Ok(r);
    }
    let folder = Folder::new()?;
    let is_new = compiled.is_empty();
    let file = if is_new {
        compile(&folder.0, "juke_rt", &(c::RUNTIME.to_string() + &the_same()), Speed::Play)?
    } else {
        put_back(&folder.0, "juke_rt", compiled)?
    };
    let library = Library::open(&file)?;
    if is_new {
        // if it cannot be read, it is compiled again next time
        *compiled = std::fs::read(&file).unwrap_or_default()
    }
    let r = Arc::new(Runtime::load(library, folder));
    *runs = Arc::downgrade(&r);
    Ok(r)
}
/// A value that can be changed while the game runs, as it stands in the source.
#[derive(Clone, PartialEq, Debug)]
pub struct Tuning {
    pub kind: String,
    /// As `World::tune` takes it.
    pub name: String,
    pub ty: String,
    pub first: f32,
}
/// A version of the game that is compiled and loaded.
struct Code {
    files: Files,
    lines: Lines,
    names: Names,
    /// What the program is called.
    id: u64,
    tuning: Vec<Tuning>,
    game: *const c_void,
    _library: Library,
    _folder: Folder,
}
impl Code {
    /// Whether this is the same program, with other comments and spaces, or with something in another line or file. A task can only
    /// go on in it if that is certain. So after the numbers, everything that is written is compared as well.
    fn is_same_program(&self, other: &Code) -> bool {
        self.files == other.files || self.id == other.id && self.names.is_same(&other.names)
    }
}
/// How much a world keeps of all code that it has had. None of it grows with the number of edits.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Kept {
    /// The newest one, and those that a task still runs in.
    pub versions: usize,
    /// Compiled code that is loaded: the versions, and one spare.
    pub loaded: usize,
    pub kinds: usize,
    pub texts: usize,
}
/// What the host has set for calculating on this thread, until this goes out of scope and the host gets it back.
/// Meanwhile everything is rounded to the nearest number, and tiny numbers stay what they are. The runtime does the same
/// for a tick. Without it here, 0.1 would be another number in a game that is loaded while the host rounds down.
struct SetAside([u64; 2]);
impl SetAside {
    fn new() -> SetAside {
        let mut host = [0; 2];
        // SAFETY: these are the settings that Rust relies on.
        #[cfg(target_arch = "x86_64")]
        unsafe {
            asm!("stmxcsr [{}]", in(reg) &mut host, options(nostack, preserves_flags));
            asm!("ldmxcsr [{}]", in(reg) &0x1f80u32, options(nostack, preserves_flags, readonly))
        }
        #[cfg(target_arch = "aarch64")]
        unsafe {
            asm!("mrs {}, fpcr", "mrs {}, fpsr", out(reg) host[0], out(reg) host[1], options(nostack, preserves_flags));
            asm!("msr fpcr, xzr", options(nostack, preserves_flags))
        }
        SetAside(host)
    }
}
impl Drop for SetAside {
    fn drop(&mut self) {
        // SAFETY: this is what was there before.
        #[cfg(target_arch = "x86_64")]
        unsafe {
            asm!("ldmxcsr [{}]", in(reg) &self.0, options(nostack, preserves_flags, readonly))
        }
        #[cfg(target_arch = "aarch64")]
        unsafe {
            asm!("msr fpcr, {}", "msr fpsr, {}", in(reg) self.0[0], in(reg) self.0[1], options(nostack, preserves_flags))
        }
    }
}
fn build(files: Files, how: &Options) -> Result<Code, Refusal> {
    let _host = SetAside::new();
    let mut p = check::check(&files).map_err(|e| Refusal {
        code: true,
        file: e.file,
        line: e.at.line,
        col: e.at.col,
        message: e.message,
        ..Default::default()
    })?;
    if let (Some(before), [(_, src)]) = (how.called, &files.0[..]) {
        p.id = before(src)
    }
    if !how.facts {
        facts::forget(&mut p)
    }
    if how.shortcuts {
        // without optimizing, asking many at once brings nothing, and there is more to compile
        let usual = if how.speed == Speed::Edit { 0 } else { shortcuts::MANY };
        shortcuts::take_some(&mut p, how.many.unwrap_or(usual), how.guards);
    }
    let make = || {
        let folder = Folder::new()?;
        let library = Library::open(&compile(&folder.0, "game", &c::write(&p, &how.file), how.speed)?)?;
        // SAFETY: every game has this function, and it hands over a table that lives as long as the library.
        let game =
            unsafe { std::mem::transmute::<*mut c_void, extern "C" fn() -> *const c_void>(library.find("juke_game")) }(
            );
        let tuning = p.kinds.iter().flat_map(|k| {
            k.columns.iter().filter(|c| c.tuning).filter_map(|c| {
                let ir::First::Num(first) = c.first else { return None };
                Some(Tuning { kind: k.name.to_string(), name: c.name.clone(), ty: c.shown.clone(), first })
            })
        });
        Ok((tuning.collect(), game, library, folder))
    };
    let made = make().map(|(tuning, game, _library, _folder)| {
        let (id, lines, names) = (p.id, std::mem::take(&mut p.lines), std::mem::take(&mut p.names));
        Code { files, lines, names, id, tuning, game, _library, _folder }
    });
    made.map_err(|message| Refusal { code: true, message, ..Default::default() })
}
fn text(raw: &[c_char]) -> String {
    // SAFETY: the runtime ends every text with a zero byte, inside of the array.
    unsafe { CStr::from_ptr(raw.as_ptr()) }.to_string_lossy().into_owned()
}
/// A name for the runtime. Almost all are short, and those need no memory of their own.
struct CText {
    short: [u8; 64],
    long: Option<CString>,
}
impl CText {
    fn as_ptr(&self) -> *const c_char {
        self.long.as_ref().map_or(self.short.as_ptr().cast(), |l| l.as_ptr())
    }
}
fn c_text(s: &str) -> CText {
    let s = s.split('\0').next().unwrap_or_default();
    let mut short = [0; 64];
    let long = (s.len() >= short.len()).then(|| CString::new(s).expect("no zero byte"));
    if long.is_none() {
        short[..s.len()].copy_from_slice(s.as_bytes())
    }
    CText { short, long }
}

pub struct Options {
    pub hz: u32,
    pub max_tasks: u32,
    pub max_objects: u32,
    pub speed: Speed,
    /// Where the main file is, for a debugger. The others are in its folder. If this is empty, they are called as the game calls
    /// them.
    pub file: String,
    /// Whether a step that fails puts back what it changed. The reference runtime does not, so that comparisons with
    /// it have to turn this off. Games have no reason to.
    pub undo: bool,
    /// Whether the compiler takes the shortcuts in shortcuts.rs. A game goes the same way without them, only slower. This
    /// is for finding out whether a mistake is in one of them, and for measuring what they bring.
    pub shortcuts: bool,
    /// How many a loop asks at once who has a turn, as one of the shortcuts. One by one if this is 0, and at most 64. If
    /// nobody says anything, it is up to the compiler: 32 for playing, and one by one for editing.
    pub many: Option<u32>,
    /// Whether loops that ask many at once how far away they are begin with those who cannot be near enough, for certain. That
    /// needs no root. A game goes the same way without, as with the other shortcuts.
    pub guards: bool,
    /// Whether the compiler goes by what it has found out about each function (facts.rs). Without, everything that a function
    /// could do counts as something that it does. That is for finding mistakes as well. A game goes the same way, only
    /// slower, and an edit has to wait for a task more often. A loop over a list also counts its copy more often, so a step
    /// that nearly runs too long can stop earlier.
    pub facts: bool,
    /// Only for a game that was recorded before programs had the numbers in identity.md. A world's hash has the number of the
    /// program in it. This gets the text of a program, and gives back the number that it had when the game was recorded.
    /// Then the hashes are the ones from then.
    pub called: Option<fn(&str) -> u64>,
}
impl Default for Options {
    fn default() -> Options {
        let (hz, max_tasks, max_objects, file) = (60, 1024, 65536, String::new());
        let speed = Speed::Edit;
        let (undo, shortcuts, guards, facts) = (true, true, true, true);
        Options { hz, max_tasks, max_objects, speed, file, undo, shortcuts, many: None, guards, facts, called: None }
    }
}
pub struct World {
    raw: Raw,
    /// The versions that something runs in. Tasks that began in an older one finish in it, unless it is the same program.
    /// Everything new begins in the last one.
    code: Vec<Code>,
    /// One more that nothing runs in, so that it need not be compiled again: the one before, in case an edit is taken
    /// back, or one that has to wait for a task.
    spare: Option<Code>,
    /// Everybody who has ever been in the game, and by which names the host has known them. It can keep such a name for as long
    /// as it likes, so nobody else ever gets it. This is all that grows with edits: by whoever is new.
    past: Past,
    rt: Arc<Runtime>,
    how: Options,
}
// Every call passes a world that `vr_new` made and that only `drop` frees, so the calls below are sound as long as the
// texts end in a zero byte, which `c_text` sees to.
impl World {
    /// The game is one text, or several [`Files`].
    pub fn new(files: impl Into<Files>, how: Options) -> Result<World, Refusal> {
        let wrong = |message: &str| Refusal { code: true, message: message.into(), ..Default::default() };
        if !(1..=1000).contains(&how.hz) || !(1..=1_000_000).contains(&how.max_tasks) {
            return Err(wrong("a game has 1 to 1000 ticks in a second, and 1 to 1000000 tasks"));
        }
        if how.many.is_some_and(|n| n > 64) {
            return Err(wrong("a loop can ask 64 at once at most"));
        }
        if !(1..=1 << 24).contains(&how.max_objects) {
            return Err(wrong("a game has room for 1 to 16777216 objects"));
        }
        let mut code = build(files.into(), &how)?;
        let rt = runtime().map_err(|e| wrong(&e))?;
        // SAFETY: see above.
        let raw = unsafe {
            (rt.vr_new)(how.hz as c_int, how.max_tasks as c_int, how.max_objects as c_int, how.undo as c_int)
        };
        if raw.is_null() {
            return Err(wrong("cannot prepare the floating-point environment for a game"));
        }
        let (who, past) = Names::default().go_on(&code.names, &Past::default(), &|_| false)?;
        code.names.who = who;
        let mut w = World { raw, code: vec![], spare: None, past, rt, how };
        w.adopt(&code)?;
        w.code.push(code);
        Ok(w)
    }
    fn adopt(&self, code: &Code) -> Result<(), Refusal> {
        // SAFETY: a struct of numbers, for which zero is fine.
        let mut why: RawRefusal = unsafe { std::mem::zeroed() };
        // SAFETY: the table lives as long as the library, and whoever calls this keeps that if the code is taken.
        if unsafe { (self.rt.vr_adopt)(self.raw, code.game, &mut why) } == 0 {
            let (file, line) = code.lines.find(why.line as u32);
            return Err(Refusal {
                code: false,
                file: file.into(),
                line,
                col: 0,
                message: text(&why.message),
                field: text(&why.field),
                task: text(&why.task),
                owner: text(&why.owner),
            });
        }
        Ok(())
    }
    /// The same for a world that has code already. Nobody may be taken for somebody else. Gives back who everybody is from here on.
    fn exchange(&self, code: &Code) -> Result<(Vec<usize>, Past), Refusal> {
        let old = &self.code.last().expect("the newest").names;
        let after = old.go_on(&code.names, &self.past, &|kind| !self.all(kind).is_empty()).map_err(|why| {
            let (file, line) = code.lines.find(why.line);
            Refusal { file: file.into(), line, ..why }
        })?;
        self.adopt(code)?;
        Ok(after)
    }
    /// Replaces the code between two ticks. Code, state and tuning change together, or not at all.
    pub fn reload(&mut self, files: impl Into<Files>) -> Result<(), Refusal> {
        let files = files.into();
        let (mut taken, after) = if let Some(i) = self.code.iter().position(|c| c.files == files) {
            let after = self.exchange(&self.code[i])?;
            (self.code.remove(i), after)
        } else {
            let code = match self.spare.take_if(|s| s.files == files) {
                Some(spare) => spare,
                None => build(files, &self.how)?,
            };
            match self.exchange(&code) {
                Ok(after) => (code, after),
                Err(why) => {
                    self.spare = Some(code);
                    return Err(why);
                }
            }
        };
        (taken.names.who, self.past) = after;
        self.code.push(taken);
        let now = self.code.last().expect("the one that was taken");
        for old in self.code.iter().filter(|c| c.is_same_program(now)) {
            // SAFETY: both are loaded, and they are the same program, compiled in the same way.
            unsafe { (self.rt.vr_move_over)(self.raw, old.game) }
        }
        self.let_go();
        Ok(())
    }
    /// Unloads what no task runs in any more, except for one spare.
    fn let_go(&mut self) {
        let mut i = 0;
        while i + 1 < self.code.len() {
            if unsafe { (self.rt.vr_needs)(self.raw, self.code[i].game) } != 0 {
                i += 1
            } else {
                self.spare = Some(self.code.remove(i))
            }
        }
    }
    pub fn kept(&self) -> Kept {
        let mut n = [0; 3];
        unsafe { (self.rt.vr_kept)(self.raw, &mut n) };
        let [versions, kinds, texts] = n.map(|n| n as usize);
        let loaded = self.code.len() + self.spare.is_some() as usize;
        Kept { versions, loaded, kinds, texts }
    }
    pub fn spawn(&mut self, kind: &str, name: &str, host_id: u64) -> Option<Link> {
        let l = unsafe { (self.rt.vr_spawn)(self.raw, c_text(kind).as_ptr(), c_text(name).as_ptr(), host_id) };
        (l.0 != 0).then_some(l)
    }
    pub fn despawn(&mut self, who: Link) -> bool {
        unsafe { (self.rt.vr_despawn)(self.raw, who) != 0 }
    }
    /// One fixed step. False if an input is for a missing object or the system cannot prepare the tick.
    pub fn tick(&mut self, inputs: &[Input]) -> bool {
        self.tick_noting(inputs, None)
    }
    /// For the GCC tests, which need the flags before the host gets its own back.
    #[doc(hidden)]
    pub fn tick_noting(&mut self, inputs: &[Input], notes: Option<&mut i32>) -> bool {
        let notes = notes.map_or(std::ptr::null_mut(), |p| p as *mut c_int);
        let done = unsafe { (self.rt.vr_tick_noting)(self.raw, inputs.as_ptr(), inputs.len(), notes) != 0 };
        if self.code.len() > 1 {
            self.let_go()
        }
        done
    }
    pub fn moves(&self) -> &[Move] {
        let mut n = 0;
        let at = unsafe { (self.rt.vr_moves)(self.raw, &mut n) };
        // SAFETY: the list stays until the next tick, and that needs `&mut self`.
        if n == 0 { &[] } else { unsafe { std::slice::from_raw_parts(at, n) } }
    }
    /// What happened in the last tick, in this order. Objects that the world outside spawns or despawns are not in here.
    pub fn events(&self) -> Vec<Event> {
        let mut n = 0;
        let at = unsafe { (self.rt.vr_events)(self.raw, &mut n) };
        // SAFETY: the list stays until the next tick, and its texts end in a zero byte.
        let all = if n == 0 { &[] } else { unsafe { std::slice::from_raw_parts(at, n) } };
        let one = |e: &RawEvent| {
            let text = || unsafe { CStr::from_ptr(e.text) }.to_string_lossy().into_owned();
            match e.what {
                MADE => Event::Made { object: e.object, kind: text() },
                GONE => Event::Gone { object: e.object, host_id: e.host_id },
                _ => Event::Cue { object: e.object, host_id: e.host_id, name: text() },
            }
        };
        all.iter().map(one).collect()
    }
    fn next(&mut self, endings: bool) -> Option<Message> {
        // SAFETY: a struct of numbers, for which zero is fine.
        let mut m: RawMessage = unsafe { std::mem::zeroed() };
        let found = unsafe { (self.rt.vr_message)(self.raw, endings as c_int, &mut m) } != 0;
        found.then(|| Message { fault: m.is_fault != 0, undone: m.was_undone != 0, tick: m.tick, text: text(&m.text) })
    }
    /// Errors, and what the game says. These are for whoever makes the game, and no part of it: they are told at once,
    /// and stay when a step is undone.
    pub fn next_message(&mut self) -> Option<Message> {
        self.next(false)
    }
    /// Why tasks ended early, unless their own code ended them.
    pub fn next_ending(&mut self) -> Option<Message> {
        self.next(true)
    }
    pub fn live_tasks(&self) -> usize {
        unsafe { (self.rt.vr_live_tasks)(self.raw) as usize }
    }
    pub fn exists(&self, who: Link) -> bool {
        unsafe { (self.rt.vr_exists)(self.raw, who) != 0 }
    }
    pub fn now(&self) -> u64 {
        unsafe { (self.rt.vr_now)(self.raw) as u64 }
    }
    pub fn get(&self, who: Link, field: &str) -> Option<Value> {
        let mut store = 0;
        let at = unsafe { (self.rt.vr_field)(self.raw, who, c_text(field).as_ptr(), &mut store) };
        // SAFETY: the runtime says what is kept there.
        (!at.is_null()).then(|| unsafe {
            match store {
                NUM => Value::Num(*at.cast()),
                BOOL => Value::Bool(*at.cast()),
                _ => Value::Link(*at.cast()),
            }
        })
    }
    /// Changes a field between two ticks. False if there is no such field, or if it holds something else.
    pub fn set(&mut self, who: Link, field: &str, v: Value) -> bool {
        let mut store = 0;
        let at = unsafe { (self.rt.vr_field)(self.raw, who, c_text(field).as_ptr(), &mut store) };
        // SAFETY: as in `get`, and nobody else can look while we have `&mut self`.
        unsafe {
            match (v, store) {
                _ if at.is_null() => return false,
                (Value::Num(v), NUM) => *at.cast() = v,
                (Value::Bool(v), BOOL) => *at.cast() = v,
                (Value::Link(v), LINK) => *at.cast() = v,
                _ => return false,
            }
        }
        true
    }
    /// What is in a list, without those who are gone. For a list of parts, one of its fields, as in `sprites.tint`. In
    /// there, a link to someone who is gone stays, and leads to nobody.
    pub fn list(&self, who: Link, field: &str) -> Option<Vec<Value>> {
        let (mut store, mut n) = (0, 0);
        let at = unsafe { (self.rt.vr_list)(self.raw, who, c_text(field).as_ptr(), &mut store, &mut n) };
        // SAFETY: the runtime says what is kept there, and how many of them.
        let one = |i| unsafe {
            match store {
                NUM | NUMS => Value::Num(*at.cast::<f32>().add(i)),
                BOOL => Value::Bool(*at.cast::<bool>().add(i)),
                VECS => Value::Vec(*at.cast::<[f32; 3]>().add(i)),
                _ => Value::Link(*at.cast::<Link>().add(i)),
            }
        };
        let is_there = |v: &Value| if let (Value::Link(l), LINKS) = (v, store) { self.exists(*l) } else { true };
        (NUM..=LINKS).contains(&store).then(|| (0..n).map(one).filter(is_there).collect())
    }
    /// The numbers in a list, or in one field of a list of parts, without copying anything.
    pub fn numbers_in(&self, who: Link, field: &str) -> Option<&[f32]> {
        let (mut store, mut n) = (0, 0);
        let at = unsafe { (self.rt.vr_list)(self.raw, who, c_text(field).as_ptr(), &mut store, &mut n) };
        // SAFETY: as in `numbers`. An empty list has no address.
        matches!(store, NUM | NUMS)
            .then(|| if n == 0 { &[][..] } else { unsafe { std::slice::from_raw_parts(at.cast(), n) } })
    }
    /// Gives such a list these numbers, and with them its length. In a list of parts, what is new begins with the first
    /// values of its other fields.
    pub fn set_numbers_in(&mut self, who: Link, field: &str, all: &[f32]) -> bool {
        // SAFETY: the runtime reads as many as there are.
        unsafe { (self.rt.vr_set_list)(self.raw, who, c_text(field).as_ptr(), all.as_ptr(), all.len()) != 0 }
    }
    /// Everyone of a kind, the oldest first.
    pub fn all(&self, kind: &str) -> Vec<Link> {
        let kind = c_text(kind);
        let n = unsafe { (self.rt.vr_all)(self.raw, kind.as_ptr(), std::ptr::null_mut(), 0) };
        let mut all = vec![Link(0); n];
        unsafe { (self.rt.vr_all)(self.raw, kind.as_ptr(), all.as_mut_ptr(), n) };
        all
    }
    /// One number of everyone of a kind, in the same order.
    pub fn numbers(&self, kind: &str, field: &str) -> Option<&[f32]> {
        let mut n = 0;
        let at = unsafe { (self.rt.vr_numbers)(self.raw, c_text(kind).as_ptr(), c_text(field).as_ptr(), &mut n) };
        // SAFETY: they stay where they are until the world changes, and that needs `&mut self`.
        (!at.is_null()).then(|| unsafe { std::slice::from_raw_parts(at, n) })
    }
    /// Where everyone of a kind is, in the same order: all x, all y and all z. Nothing if this kind has no Body.
    pub fn places(&self, kind: &str) -> Option<[&[f32]; 3]> {
        let (mut at, mut n) = ([std::ptr::null(); 3], 0);
        let found = unsafe { (self.rt.vr_places)(self.raw, c_text(kind).as_ptr(), &mut at, &mut n) } != 0;
        // SAFETY: as in `numbers`.
        found.then(|| at.map(|at| unsafe { std::slice::from_raw_parts(at, n) }))
    }
    /// The radius of everyone of a kind, in the same order: from the middle to the edge. Nothing if this kind has no Body.
    pub fn radii(&self, kind: &str) -> Option<&[f32]> {
        let mut n = 0;
        let at = unsafe { (self.rt.vr_radii)(self.raw, c_text(kind).as_ptr(), &mut n) };
        // SAFETY: as in `numbers`.
        (!at.is_null()).then(|| unsafe { std::slice::from_raw_parts(at, n) })
    }
    /// What the world outside calls somebody. For someone whom gameplay code has made, that is 0 until it is set.
    pub fn host_id(&self, who: Link) -> Option<u64> {
        // SAFETY: nothing at all, or a number that is there until the next object comes.
        unsafe { (self.rt.vr_host_id)(self.raw, who).as_ref() }.copied()
    }
    pub fn set_host_id(&mut self, who: Link, id: u64) -> bool {
        // SAFETY: as above, and nobody else can look while we have `&mut self`.
        unsafe { (self.rt.vr_host_id)(self.raw, who).as_mut() }.map(|at| *at = id).is_some()
    }
    /// All tuning in the source that everything new begins in.
    pub fn tunings(&self) -> &[Tuning] {
        self.code.last().map_or(&[], |c| &c.tuning)
    }
    /// The value, and whether this object has one of its own.
    pub fn tuning(&self, who: Link, name: &str) -> Option<(f32, bool)> {
        let (mut v, mut own) = (0.0, 0);
        let found = unsafe { (self.rt.vr_get_tuning)(self.raw, who, c_text(name).as_ptr(), &mut v, &mut own) } != 0;
        found.then_some((v, own != 0))
    }
    /// Gives one object a value of its own, or takes it away again.
    pub fn tune(&mut self, who: Link, name: &str, v: Option<f32>) -> bool {
        let at = v.as_ref().map_or(std::ptr::null(), |v| v as *const f32);
        unsafe { (self.rt.vr_set_tuning)(self.raw, who, c_text(name).as_ptr(), at) != 0 }
    }
    /// The state in one number. Two worlds with the same number go on in the same way, given the same inputs and edits:
    /// it covers values, which tuning is an object's own, effects, the code, what each waiting task is in the middle
    /// of, and the limits. It leaves out what makes no difference, such as names and places in memory.
    pub fn hash(&self) -> u64 {
        unsafe { (self.rt.vr_hash)(self.raw) }
    }
}
impl Drop for World {
    fn drop(&mut self) {
        unsafe { (self.rt.vr_free)(self.raw) }
        // the code goes after the world that points to it
        self.code.clear();
        self.spare = None
    }
}
