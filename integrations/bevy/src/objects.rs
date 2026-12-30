//! For games that make and destroy their own objects: the rest of c_api/include/juke.h.
use crate::{
    Juke,
    ffi::{File, Handle, RawDiagnostic, RawFile, RawWorld, Refusal, blank, raw},
};
use std::ffi::{CStr, c_char};

#[repr(C)]
struct RawOptions {
    hz: u32,
    max_tasks: u32,
    max_objects: u32,
    fast: u32,
}
#[repr(C)]
struct RawEvent {
    what: u32,
    reserved: u32,
    object: Handle,
    host_id: u64,
    text: *const c_char,
}
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Object {
    pub handle: Handle,
    pub host_id: u64,
}
unsafe extern "C" {
    fn juke_open(
        source: *const c_char,
        length: usize,
        how: *const RawOptions,
        out: *mut *mut RawWorld,
        why: *mut RawDiagnostic,
    ) -> i32;
    fn juke_open_files(
        files: *const RawFile,
        count: usize,
        how: *const RawOptions,
        out: *mut *mut RawWorld,
        which: *mut usize,
        why: *mut RawDiagnostic,
    ) -> i32;
    fn juke_events(world: *mut RawWorld, out: *mut *const RawEvent, count: *mut usize) -> i32;
    fn juke_set_host_id(world: *mut RawWorld, object: Handle, id: u64) -> i32;
    fn juke_objects(
        world: *mut RawWorld,
        kind: *const c_char,
        length: usize,
        out: *mut *const Object,
        count: *mut usize,
    ) -> i32;
    fn juke_places(
        world: *const RawWorld,
        kind: *const c_char,
        length: usize,
        out: *mut [*const f32; 3],
        count: *mut usize,
    ) -> i32;
    fn juke_radii(
        world: *const RawWorld,
        kind: *const c_char,
        length: usize,
        out: *mut *const f32,
        count: *mut usize,
    ) -> i32;
    fn juke_get(world: *const RawWorld, object: Handle, field: *const c_char, length: usize, value: *mut f32) -> i32;
    fn juke_set(world: *mut RawWorld, object: Handle, field: *const c_char, length: usize, value: f32) -> i32;
}
/// Something that gameplay code did in the last tick, and that cannot be undone any more.
#[derive(Clone, PartialEq, Debug)]
pub enum Event {
    Made { object: Handle, kind: String },
    Gone { host_id: u64 },
    Cue { host_id: u64, name: String },
}

// SAFETY: as in ffi.rs, every pointer comes from a live value, and what is handed out is copied before the next call.
impl Juke {
    /// `fast` takes longer to compile and runs faster. The game goes the same way.
    pub fn open(source: &str, hz: u32, fast: bool) -> Result<Juke, Refusal> {
        let how = RawOptions { hz, max_tasks: 0, max_objects: 0, fast: fast as u32 };
        let (mut out, mut why) = (std::ptr::null_mut(), blank());
        let status = unsafe { juke_open(source.as_ptr().cast(), source.len(), &how, &mut out, &mut why) };
        if status == 0 { Ok(Juke::from_raw(out)) } else { Err(why.into()) }
    }
    /// The same for a game in several files.
    pub fn open_files(files: &[File], hz: u32, fast: bool) -> Result<Juke, Refusal> {
        let how = RawOptions { hz, max_tasks: 0, max_objects: 0, fast: fast as u32 };
        let (mut out, mut which, mut why, from) = (std::ptr::null_mut(), 0, blank(), raw(files));
        let status = unsafe { juke_open_files(from.as_ptr(), from.len(), &how, &mut out, &mut which, &mut why) };
        if status == 0 { Ok(Juke::from_raw(out)) } else { Err(Refusal::of(files, which, why)) }
    }
    pub fn events(&mut self) -> Vec<Event> {
        let (mut at, mut n) = (std::ptr::null(), 0);
        if unsafe { juke_events(self.raw.as_ptr(), &mut at, &mut n) } != 0 || n == 0 {
            return vec![];
        }
        let one = |e: &RawEvent| {
            let text = unsafe { CStr::from_ptr(e.text) }.to_string_lossy().into_owned();
            match e.what {
                0 => Event::Made { object: e.object, kind: text },
                1 => Event::Gone { host_id: e.host_id },
                _ => Event::Cue { host_id: e.host_id, name: text },
            }
        };
        unsafe { std::slice::from_raw_parts(at, n) }.iter().map(one).collect()
    }
    /// What the host calls this object. False if it is gone already.
    pub fn set_host_id(&mut self, h: Handle, id: u64) -> bool {
        unsafe { juke_set_host_id(self.raw.as_ptr(), h, id) == 0 }
    }
    /// Everyone of a kind, the oldest first.
    pub fn objects(&mut self, kind: &str) -> Vec<Object> {
        let (mut at, mut n) = (std::ptr::null(), 0);
        let status = unsafe { juke_objects(self.raw.as_ptr(), kind.as_ptr().cast(), kind.len(), &mut at, &mut n) };
        if status != 0 || n == 0 { vec![] } else { unsafe { std::slice::from_raw_parts(at, n) }.to_vec() }
    }
    /// Where they all are, in the same order. Nothing if this kind has no Body.
    pub fn places(&self, kind: &str) -> Option<Vec<[f32; 3]>> {
        let (mut at, mut n) = ([std::ptr::null(); 3], 0);
        let status = unsafe { juke_places(self.raw.as_ptr(), kind.as_ptr().cast(), kind.len(), &mut at, &mut n) };
        (status == 0).then(|| (0..n).map(|i| at.map(|a| unsafe { *a.add(i) })).collect())
    }
    /// The radius of each, in the same order. Nothing if this kind has no Body.
    pub fn radii(&self, kind: &str) -> Option<Vec<f32>> {
        let (mut at, mut n) = (std::ptr::null(), 0);
        let status = unsafe { juke_radii(self.raw.as_ptr(), kind.as_ptr().cast(), kind.len(), &mut at, &mut n) };
        (status == 0).then(|| (0..n).map(|i| unsafe { *at.add(i) }).collect())
    }
    /// A number, or 1 and 0 for true and false.
    pub fn get(&self, h: Handle, field: &str) -> Option<f32> {
        let mut v = 0.0;
        (unsafe { juke_get(self.raw.as_ptr(), h, field.as_ptr().cast(), field.len(), &mut v) } == 0).then_some(v)
    }
    /// The same the other way round, between two ticks.
    pub fn set(&mut self, h: Handle, field: &str, v: f32) -> bool {
        unsafe { juke_set(self.raw.as_ptr(), h, field.as_ptr().cast(), field.len(), v) == 0 }
    }
}
