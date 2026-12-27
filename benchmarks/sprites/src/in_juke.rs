//! The painter in Juke, reached through the C interface alone, like an engine would.
use crate::{Draw, GROUPS, Instance, Painter, Sprite, View, in_rust::*};
use juke_c as _; // links the library
use std::ffi::{c_char, c_void};

pub const SOURCE: &str = include_str!("../painter.jk");
/// The same with a layout for the job, as far as that can be said in Juke.
pub const FAST: &str = include_str!("../fast.jk");

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Handle {
    slot: u32,
    generation: u32,
}
#[repr(C)]
struct Options {
    hz: u32,
    max_tasks: u32,
    max_objects: u32,
    fast: u32,
}
#[repr(C)]
struct Why {
    line: u32,
    column: u32,
    message: [u8; 256],
    rest: [u8; 192],
}
#[repr(C)]
struct Message {
    is_fault: u32,
    was_undone: u32,
    tick: u64,
    text: [u8; 256],
}
// as in c_api/include/juke.h
unsafe extern "C" {
    fn juke_open(s: *const c_char, n: usize, how: *const Options, out: *mut *mut c_void, why: *mut Why) -> i32;
    fn juke_world_destroy(w: *mut c_void);
    fn juke_spawn(
        w: *mut c_void,
        kind: *const c_char,
        n: usize,
        name: *const c_char,
        m: usize,
        id: u64,
        out: *mut Handle,
    ) -> i32;
    fn juke_tick(w: *mut c_void, inputs: *const c_void, n: usize) -> i32;
    fn juke_get(w: *const c_void, h: Handle, field: *const c_char, n: usize, out: *mut f32) -> i32;
    fn juke_set(w: *mut c_void, h: Handle, field: *const c_char, n: usize, v: f32) -> i32;
    fn juke_list(
        w: *const c_void,
        h: Handle,
        field: *const c_char,
        n: usize,
        out: *mut *const f32,
        count: *mut usize,
    ) -> i32;
    fn juke_set_list(w: *mut c_void, h: Handle, field: *const c_char, n: usize, from: *const f32, count: usize) -> i32;
    fn juke_reload(w: *mut c_void, s: *const c_char, n: usize, why: *mut Why) -> i32;
    fn juke_next_message(w: *mut c_void, out: *mut Message) -> u32;
}
fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b.split(|b| *b == 0).next().unwrap_or_default()).into_owned()
}
const IN: [&str; 8] = [
    "sprites.x",
    "sprites.y",
    "sprites.half_width",
    "sprites.half_height",
    "sprites.turn",
    "sprites.cell_x",
    "sprites.cell_y",
    "sprites.tint",
];
const OUT: [&str; 8] = [
    "instances.x",
    "instances.y",
    "instances.half_width",
    "instances.half_height",
    "instances.turn",
    "instances.cell_x",
    "instances.cell_y",
    "instances.tint",
];

pub struct InJuke {
    world: *mut c_void,
    painter: Handle,
    /// Whether this one has a layout for the job, as in fast.jk.
    has_spots: bool,
    split: Split,
    more: [Vec<f32>; 2],
}
impl InJuke {
    /// `fast` is how a game is compiled for playing.
    pub fn new(source: &str, fast: bool) -> InJuke {
        let how = Options { hz: 0, max_tasks: 0, max_objects: 0, fast: fast as u32 };
        let mut why = Why { line: 0, column: 0, message: [0; 256], rest: [0; 192] };
        let (mut world, mut painter) = (std::ptr::null_mut(), Handle::default());
        // SAFETY: all of these are alive during the call.
        let ok = unsafe { juke_open(source.as_ptr().cast(), source.len(), &how, &mut world, &mut why) };
        assert!(ok == 0, "line {}: {}", why.line, text(&why.message));
        let kind = "Painter";
        // SAFETY: as above, and the world exists.
        let ok = unsafe {
            juke_spawn(world, kind.as_ptr().cast(), kind.len(), kind.as_ptr().cast(), kind.len(), 0, &mut painter)
        };
        assert_eq!(ok, 0);
        let has_spots = source.contains("part Spot");
        InJuke { world, painter, has_spots, split: Default::default(), more: Default::default() }
    }
    fn set(&mut self, field: &str, v: f32) {
        // SAFETY: the world exists, and so does the text.
        assert_eq!(unsafe { juke_set(self.world, self.painter, field.as_ptr().cast(), field.len(), v) }, 0, "{field}")
    }
    fn get(&self, field: &str) -> f32 {
        let mut v = 0.0;
        // SAFETY: as above, and so does the number.
        let ok = unsafe { juke_get(self.world, self.painter, field.as_ptr().cast(), field.len(), &mut v) };
        assert_eq!(ok, 0, "{field}");
        v
    }
    /// The numbers of a list, or of one of its fields, as they are in Juke's own memory.
    pub fn list(&self, field: &str) -> &[f32] {
        let (mut at, mut n) = (std::ptr::null(), 0);
        // SAFETY: what comes back stays where it is until the world changes, and that needs `&mut self`.
        unsafe {
            let ok = juke_list(self.world, self.painter, field.as_ptr().cast(), field.len(), &mut at, &mut n);
            assert_eq!(ok, 0, "{field}");
            std::slice::from_raw_parts(at, n)
        }
    }
    pub fn set_list(&mut self, field: &str, all: &[f32]) {
        let (f, n) = (field.as_ptr().cast(), field.len());
        // SAFETY: it is copied during the call.
        assert_eq!(unsafe { juke_set_list(self.world, self.painter, f, n, all.as_ptr(), all.len()) }, 0, "{field}")
    }
    /// Without the check for errors, one tick and nothing else.
    pub fn tick(&mut self) {
        // SAFETY: the world exists, and there is no input.
        assert_eq!(unsafe { juke_tick(self.world, std::ptr::null(), 0) }, 0);
    }
    pub fn view(&mut self, v: &View) {
        for (name, v) in
            [("view.left", v.left), ("view.right", v.right), ("view.bottom", v.bottom), ("view.top", v.top)]
        {
            self.set(name, v)
        }
    }
    /// New code for the painter, between two pictures.
    pub fn reload(&mut self, source: &str) {
        let mut why = Why { line: 0, column: 0, message: [0; 256], rest: [0; 192] };
        // SAFETY: as above.
        let ok = unsafe { juke_reload(self.world, source.as_ptr().cast(), source.len(), &mut why) };
        assert!(ok == 0, "line {}: {}", why.line, text(&why.message))
    }
    pub fn error(&mut self) -> Option<String> {
        let mut m = Message { is_fault: 0, was_undone: 0, tick: 0, text: [0; 256] };
        // SAFETY: as above.
        (unsafe { juke_next_message(self.world, &mut m) } == 1).then(|| text(&m.text))
    }
}
impl Drop for InJuke {
    fn drop(&mut self) {
        // SAFETY: opened once, and gone after this.
        unsafe { juke_world_destroy(self.world) }
    }
}
impl Painter for InJuke {
    fn load(&mut self, all: &[Sprite]) {
        // first an array for each field, and then all of them through the interface
        let (mut fields, mut more) = (std::mem::take(&mut self.split), std::mem::take(&mut self.more));
        split(all, &mut fields);
        fn put([a, b]: &mut [Vec<f32>; 2], all: &[Sprite], one: impl Fn(&Sprite) -> f32, two: impl Fn(&Sprite) -> f32) {
            a.clear();
            a.extend(all.iter().map(one));
            b.clear();
            b.extend(all.iter().map(two))
        }
        match self.has_spots {
            true => put(&mut more, all, |s| s.reach(), |s| if s.has_image() { s.group() } else { GROUPS } as f32),
            false => put(&mut more, all, |s| s.layer as f32, |s| s.image as f32),
        }
        for (name, all) in IN.iter().zip(&fields) {
            self.set_list(name, all)
        }
        if self.has_spots {
            self.set_list("spots.x", &fields[0]);
            self.set_list("spots.y", &fields[1]);
            self.set_list("spots.reach", &more[0]);
            self.set_list("spots.group", &more[1])
        } else {
            self.set_list("sprites.layer", &more[0]);
            self.set_list("sprites.image", &more[1])
        }
        (self.split, self.more) = (fields, more)
    }
    /// The painter says itself when it is done. If its step ends in an error, that is undone with everything else.
    fn draw(&mut self, _: &[Sprite], view: &View) -> bool {
        self.view(view);
        self.set("done", 0.0);
        self.tick();
        self.get("done") == 1.0
    }
    fn pack(&self, to: &mut [Instance]) -> usize {
        interleave(OUT.map(|name| self.list(name)), to)
    }
    fn draws(&self) -> Vec<Draw> {
        let [layer, image, first, count] =
            ["draws.layer", "draws.image", "draws.first", "draws.count"].map(|n| self.list(n));
        let one = |i: usize| Draw {
            layer: layer[i] as u32,
            image: image[i] as u32,
            first: first[i] as u32,
            count: count[i] as u32,
        };
        (0..layer.len()).map(one).collect()
    }
}
