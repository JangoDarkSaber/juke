//! The C interface in include/volley.h. Nothing else is public, so every host, Rust ones included, goes through C.
mod compile;
mod syntax;
mod vm;
use std::{
    collections::VecDeque,
    ffi::c_char,
    panic::{AssertUnwindSafe, catch_unwind},
};
use vm::{Handle, Input, Message, Refusal, World};

#[repr(C)]
#[derive(Clone, Copy)]
struct VHandle {
    slot: u32,
    generation: u32,
}
#[repr(C)]
struct VDiagnostic {
    line: u32,
    column: u32,
    message: [u8; 256],
    field: [u8; 64],
    task: [u8; 64],
    owner: [u8; 64],
}
#[repr(C)]
#[derive(Clone, Copy)]
struct VInput {
    object: VHandle,
    move_x: f32,
    move_y: f32,
    flags: u32,
}
#[repr(C)]
struct VMove {
    object: VHandle,
    host_id: u64,
    dx: f32,
    dy: f32,
    dz: f32,
    reserved: u32,
}
#[repr(C)]
struct VMessage {
    is_fault: u32,
    reserved: u32,
    tick: u64,
    text: [u8; 256],
}
#[repr(C)]
struct VTuning {
    name: [u8; 64],
    ty: [u8; 32],
    default_value: f32,
}
#[repr(C)]
#[derive(Clone, Copy, PartialEq)]
enum Status {
    Ok,
    BadArgument,
    BadCode,
    Refused,
    StaleHandle,
    Internal,
}
struct VWorld {
    world: World,
    moves: Vec<VMove>,
    broken: bool,
}

const _: () = assert!(
    size_of::<VHandle>() == 8
        && size_of::<VDiagnostic>() == 456
        && size_of::<VInput>() == 20
        && size_of::<VMove>() == 32
        && size_of::<VMessage>() == 272
        && size_of::<VTuning>() == 100
);

impl From<VHandle> for Handle {
    fn from(h: VHandle) -> Self {
        Handle { slot: h.slot, generation: h.generation }
    }
}
impl From<Handle> for VHandle {
    fn from(h: Handle) -> Self {
        VHandle { slot: h.slot, generation: h.generation }
    }
}

fn put<const N: usize>(out: &mut [u8; N], s: &str) {
    let mut n = s.len().min(N - 1);
    while !s.is_char_boundary(n) {
        n -= 1
    }
    out.fill(0);
    out[..n].copy_from_slice(&s.as_bytes()[..n])
}
/// SAFETY: the header requires text to be readable for `len` bytes.
unsafe fn text<'a>(p: *const c_char, len: usize) -> Option<&'a str> {
    if p.is_null() {
        return None;
    }
    std::str::from_utf8(unsafe { std::slice::from_raw_parts(p.cast(), len) }).ok()
}
unsafe fn explain(why: *mut VDiagnostic, r: &Refusal) {
    if let Some(d) = unsafe { why.as_mut() } {
        d.line = r.at.line;
        d.column = r.at.col;
        put(&mut d.message, &r.message);
        put(&mut d.field, &r.field);
        put(&mut d.task, &r.task);
        put(&mut d.owner, &r.owner)
    }
}
fn code_error(e: syntax::Error) -> Refusal {
    Refusal { code: true, at: e.at, message: e.message, ..Default::default() }
}
/// No panic may cross into C.
fn safe(f: impl FnOnce() -> Status) -> Status {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or(Status::Internal)
}
/// A world that hit an internal bug refuses all further work.
unsafe fn with(w: *mut VWorld, f: impl FnOnce(&mut VWorld) -> Status) -> Status {
    let Some(w) = (unsafe { w.as_mut() }) else { return Status::BadArgument };
    if w.broken {
        return Status::Internal;
    }
    let s = safe(|| f(w));
    w.broken = s == Status::Internal;
    s
}
/// Read-only calls may share the world with each other, never with a changing call.
fn look<T>(w: *const VWorld, or: T, f: impl FnOnce(&World) -> T) -> T {
    let Some(w) = (unsafe { w.as_ref() }) else { return or };
    if w.broken {
        return or;
    }
    catch_unwind(AssertUnwindSafe(|| f(&w.world))).unwrap_or(or)
}

#[unsafe(no_mangle)]
extern "C" fn volley_abi_version() -> u32 {
    1
}
#[unsafe(no_mangle)]
unsafe extern "C" fn volley_check(src: *const c_char, len: usize, why: *mut VDiagnostic) -> Status {
    safe(|| unsafe {
        let Some(s) = text(src, len) else { return Status::BadArgument };
        match compile::compile(s) {
            Ok(_) => Status::Ok,
            Err(e) => {
                explain(why, &code_error(e));
                Status::BadCode
            }
        }
    })
}
#[unsafe(no_mangle)]
unsafe extern "C" fn volley_world_create(
    src: *const c_char,
    len: usize,
    hz: u32,
    max_tasks: u32,
    out: *mut *mut VWorld,
    why: *mut VDiagnostic,
) -> Status {
    safe(|| unsafe {
        let Some(s) = text(src, len) else { return Status::BadArgument };
        if out.is_null() || hz == 0 || hz > 100_000 {
            return Status::BadArgument;
        }
        match World::new(s, hz, max_tasks as usize) {
            Ok(world) => {
                *out = Box::into_raw(Box::new(VWorld { world, moves: vec![], broken: false }));
                Status::Ok
            }
            Err(e) => {
                explain(why, &code_error(e));
                Status::BadCode
            }
        }
    })
}
#[unsafe(no_mangle)]
unsafe extern "C" fn volley_world_destroy(w: *mut VWorld) {
    if !w.is_null() {
        let _ = catch_unwind(AssertUnwindSafe(|| drop(unsafe { Box::from_raw(w) })));
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn volley_spawn(
    w: *mut VWorld,
    ty: *const c_char,
    ty_len: usize,
    name: *const c_char,
    name_len: usize,
    host_id: u64,
    out: *mut VHandle,
) -> Status {
    unsafe {
        with(w, |w| {
            let (Some(t), Some(n)) = (text(ty, ty_len), text(name, name_len)) else { return Status::BadArgument };
            if out.is_null() {
                return Status::BadArgument;
            }
            match w.world.spawn(t, n, host_id) {
                Some(h) => {
                    *out = h.into();
                    Status::Ok
                }
                None => Status::BadArgument,
            }
        })
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn volley_despawn(w: *mut VWorld, h: VHandle) -> Status {
    unsafe { with(w, |w| if w.world.despawn(h.into()) { Status::Ok } else { Status::StaleHandle }) }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn volley_tick(w: *mut VWorld, inputs: *const VInput, n: usize) -> Status {
    unsafe {
        with(w, |w| {
            if inputs.is_null() && n > 0 {
                return Status::BadArgument;
            }
            let list = if n == 0 { &[] } else { std::slice::from_raw_parts(inputs, n) };
            if list.iter().any(|i| !i.move_x.is_finite() || !i.move_y.is_finite()) {
                return Status::BadArgument;
            }
            let ok = w.world.tick(list.iter().map(|i| {
                (
                    i.object.into(),
                    Input { x: i.move_x, y: i.move_y, jump: i.flags & 2 != 0, dash: i.flags & 4 != 0 },
                    i.flags & 1 != 0,
                )
            }));
            w.moves.clear();
            if !ok {
                return Status::StaleHandle;
            }
            w.moves.extend(w.world.moves.iter().map(|m| VMove {
                object: m.object.into(),
                host_id: m.host_id,
                dx: m.d[0],
                dy: m.d[1],
                dz: m.d[2],
                reserved: 0,
            }));
            Status::Ok
        })
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn volley_moves(w: *mut VWorld, out: *mut *const VMove, count: *mut usize) -> Status {
    unsafe {
        with(w, |w| {
            if out.is_null() || count.is_null() {
                return Status::BadArgument;
            }
            *out = w.moves.as_ptr();
            *count = w.moves.len();
            Status::Ok
        })
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn volley_reload(w: *mut VWorld, src: *const c_char, len: usize, why: *mut VDiagnostic) -> Status {
    unsafe {
        with(w, |w| {
            let Some(s) = text(src, len) else { return Status::BadArgument };
            match w.world.reload(s) {
                Ok(()) => Status::Ok,
                Err(r) => {
                    explain(why, &r);
                    if r.code { Status::BadCode } else { Status::Refused }
                }
            }
        })
    }
}
#[unsafe(no_mangle)]
extern "C" fn volley_tuning_count(w: *const VWorld) -> usize {
    look(w, 0, |w| w.tuning().count())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn volley_tuning_at(w: *const VWorld, i: usize, out: *mut VTuning) -> Status {
    let Some(out) = (unsafe { out.as_mut() }) else { return Status::BadArgument };
    look(w, Status::BadArgument, |w| match w.tuning().nth(i) {
        Some((f, v)) => {
            put(&mut out.name, &f.name);
            put(&mut out.ty, &f.ty.show());
            out.default_value = v;
            Status::Ok
        }
        None => Status::BadArgument,
    })
}
#[unsafe(no_mangle)]
unsafe extern "C" fn volley_get_tuning(
    w: *const VWorld,
    h: VHandle,
    name: *const c_char,
    len: usize,
    value: *mut f32,
    over: *mut u32,
) -> Status {
    let Some(n) = (unsafe { text(name, len) }) else { return Status::BadArgument };
    look(w, Status::BadArgument, |w| {
        if !w.exists(h.into()) {
            return Status::StaleHandle;
        }
        let Some((v, o)) = w.get_tuning(h.into(), n) else { return Status::BadArgument };
        unsafe {
            if let Some(p) = value.as_mut() {
                *p = v
            }
            if let Some(p) = over.as_mut() {
                *p = o as u32
            }
        }
        Status::Ok
    })
}
unsafe fn set(w: *mut VWorld, h: VHandle, name: *const c_char, len: usize, v: Option<f32>) -> Status {
    unsafe {
        with(w, |w| {
            let Some(n) = text(name, len) else { return Status::BadArgument };
            if !w.world.exists(h.into()) {
                return Status::StaleHandle;
            }
            if v.is_some_and(|v| !v.is_finite()) || !w.world.set_override(h.into(), n, v) {
                Status::BadArgument
            } else {
                Status::Ok
            }
        })
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn volley_set_override(
    w: *mut VWorld,
    h: VHandle,
    name: *const c_char,
    len: usize,
    v: f32,
) -> Status {
    unsafe { set(w, h, name, len, Some(v)) }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn volley_clear_override(w: *mut VWorld, h: VHandle, name: *const c_char, len: usize) -> Status {
    unsafe { set(w, h, name, len, None) }
}
/// Takes the oldest message out of one of the world's lists.
unsafe fn next(w: *mut VWorld, out: *mut VMessage, list: fn(&mut World) -> &mut VecDeque<Message>) -> u32 {
    let Some(out) = (unsafe { out.as_mut() }) else { return 0 };
    let mut got = 0;
    unsafe {
        with(w, |w| {
            if let Some(m) = list(&mut w.world).pop_front() {
                out.is_fault = m.fault as u32;
                out.reserved = 0;
                out.tick = m.tick;
                put(&mut out.text, &m.text);
                got = 1
            }
            Status::Ok
        })
    };
    got
}
#[unsafe(no_mangle)]
unsafe extern "C" fn volley_next_message(w: *mut VWorld, out: *mut VMessage) -> u32 {
    unsafe { next(w, out, |w| &mut w.messages) }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn volley_next_ending(w: *mut VWorld, out: *mut VMessage) -> u32 {
    unsafe { next(w, out, |w| &mut w.endings) }
}
#[unsafe(no_mangle)]
extern "C" fn volley_live_tasks(w: *const VWorld) -> u32 {
    look(w, 0, |w| w.live_tasks() as u32)
}
#[unsafe(no_mangle)]
extern "C" fn volley_state_hash(w: *const VWorld) -> u64 {
    look(w, 0, |w| w.hash())
}
