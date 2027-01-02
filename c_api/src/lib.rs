//! The C interface of Juke: include/juke.h. At the end, all of it under its old names as well.
use juke::{Event, Files, Input, Link, Message, Move, Options, Refusal, Speed, Tuning, Value, World, check, files};
use std::ffi::{CString, c_char};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr::null_mut;

#[repr(C)]
#[derive(Clone, Copy)]
struct VHandle {
    slot: u32,
    generation: u32,
}
impl From<VHandle> for Link {
    fn from(h: VHandle) -> Link {
        Link((h.slot as u64) << 32 | h.generation as u64)
    }
}
impl From<Link> for VHandle {
    fn from(l: Link) -> VHandle {
        VHandle { slot: (l.0 >> 32) as u32, generation: l.0 as u32 }
    }
}
#[repr(C)]
struct VFile {
    name: *const c_char,
    name_len: usize,
    src: *const c_char,
    len: usize,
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
    d: [f32; 3],
    reserved: u32,
}
#[repr(C)]
struct VMessage {
    is_fault: u32,
    was_undone: u32,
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
#[derive(Clone, Copy, Default)]
struct VOptions {
    hz: u32,
    max_tasks: u32,
    max_objects: u32,
    fast: u32,
}
#[repr(C)]
struct VEvent {
    what: u32,
    reserved: u32,
    object: VHandle,
    host_id: u64,
    text: *const c_char,
}
#[repr(C)]
struct VObject {
    object: VHandle,
    host_id: u64,
}
const _: () = assert!(
    size_of::<VDiagnostic>() == 456
        && size_of::<VInput>() == 20
        && size_of::<VMove>() == 32
        && size_of::<VMessage>() == 272
        && size_of::<VTuning>() == 100
);
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug)]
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
    events: Vec<VEvent>,
    /// What the events point to.
    texts: Vec<CString>,
    objects: Vec<VObject>,
    broken: bool,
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
unsafe fn explain(why: *mut VDiagnostic, r: &Refusal) -> Status {
    if let Some(d) = unsafe { why.as_mut() } {
        (d.line, d.column) = (r.line, r.col);
        put(&mut d.message, &r.message);
        put(&mut d.field, &r.field);
        put(&mut d.task, &r.task);
        put(&mut d.owner, &r.owner)
    }
    if r.code { Status::BadCode } else { Status::Refused }
}
/// SAFETY: the header requires `count` files to be readable, and the text of each as for `text`.
unsafe fn all_files(from: *const VFile, count: usize) -> Option<Files> {
    if from.is_null() || count == 0 {
        return None;
    }
    let one = |f: &VFile| unsafe { Some((text(f.name, f.name_len)?.into(), text(f.src, f.len)?.into())) };
    unsafe { std::slice::from_raw_parts(from, count) }.iter().map(one).collect::<Option<_>>().map(Files)
}
/// The number of the file that something is wrong with.
unsafe fn say_which(which: *mut usize, names: &[String], r: &Refusal) {
    if let Some(w) = unsafe { which.as_mut() } {
        *w = names.iter().position(|n| *n == r.file).unwrap_or(0)
    }
}
fn names(files: &Files) -> Vec<String> {
    files.0.iter().map(|f| f.0.clone()).collect()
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
    match unsafe { w.as_ref() } {
        Some(w) if !w.broken => catch_unwind(AssertUnwindSafe(|| f(&w.world))).unwrap_or(or),
        _ => or,
    }
}
/// Hands out a list that stays until the next call.
unsafe fn give<T>(list: &[T], out: *mut *const T, count: *mut usize) -> Status {
    if out.is_null() || count.is_null() {
        return Status::BadArgument;
    }
    unsafe { (*out, *count) = (list.as_ptr(), list.len()) };
    Status::Ok
}

#[unsafe(no_mangle)]
extern "C" fn juke_abi_version() -> u32 {
    1
}
#[unsafe(no_mangle)]
unsafe extern "C" fn juke_check(src: *const c_char, len: usize, why: *mut VDiagnostic) -> Status {
    safe(|| unsafe {
        let Some(s) = text(src, len) else { return Status::BadArgument };
        look_through(s.into(), null_mut(), why)
    })
}
#[unsafe(no_mangle)]
unsafe extern "C" fn juke_check_files(
    files: *const VFile,
    count: usize,
    which: *mut usize,
    why: *mut VDiagnostic,
) -> Status {
    safe(|| unsafe {
        let Some(files) = all_files(files, count) else { return Status::BadArgument };
        look_through(files, which, why)
    })
}
unsafe fn look_through(files: Files, which: *mut usize, why: *mut VDiagnostic) -> Status {
    let Err(e) = check::check(&files) else { return Status::Ok };
    let (file, line, col, message) = (e.file, e.at.line, e.at.col, e.message);
    let wrong = Refusal { code: true, file, line, col, message, ..Default::default() };
    unsafe {
        say_which(which, &names(&files), &wrong);
        explain(why, &wrong)
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn juke_use_at(src: *const c_char, len: usize, i: usize, name: *mut c_char, room: usize) -> Status {
    safe(|| unsafe {
        let Some(s) = text(src, len) else { return Status::BadArgument };
        one_of(files::uses(s), i, name, room)
    })
}
#[unsafe(no_mangle)]
unsafe extern "C" fn juke_file_use_at(file: *const VFile, i: usize, name: *mut c_char, room: usize) -> Status {
    safe(|| unsafe {
        let Some(f) = file.as_ref() else { return Status::BadArgument };
        let (Some(called), Some(s)) = (text(f.name, f.name_len), text(f.src, f.len)) else {
            return Status::BadArgument;
        };
        one_of(files::uses_in(called, s), i, name, room)
    })
}
unsafe fn one_of(names: Vec<String>, i: usize, name: *mut c_char, room: usize) -> Status {
    match names.get(i) {
        Some(n) if n.len() < room && !name.is_null() => {
            unsafe {
                std::ptr::copy_nonoverlapping(n.as_ptr().cast(), name, n.len());
                *name.add(n.len()) = 0
            }
            Status::Ok
        }
        _ => Status::BadArgument,
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn juke_open(
    src: *const c_char,
    len: usize,
    how: *const VOptions,
    out: *mut *mut VWorld,
    why: *mut VDiagnostic,
) -> Status {
    safe(|| unsafe {
        let Some(s) = text(src, len) else { return Status::BadArgument };
        open(s.into(), how, out, null_mut(), why)
    })
}
#[unsafe(no_mangle)]
unsafe extern "C" fn juke_open_files(
    files: *const VFile,
    count: usize,
    how: *const VOptions,
    out: *mut *mut VWorld,
    which: *mut usize,
    why: *mut VDiagnostic,
) -> Status {
    safe(|| unsafe {
        let Some(files) = all_files(files, count) else { return Status::BadArgument };
        open(files, how, out, which, why)
    })
}
unsafe fn open(
    files: Files,
    how: *const VOptions,
    out: *mut *mut VWorld,
    which: *mut usize,
    why: *mut VDiagnostic,
) -> Status {
    unsafe {
        let (how, usual) = (how.as_ref().copied().unwrap_or_default(), Options::default());
        let or = |n: u32, usual: u32| if n == 0 { usual } else { n };
        let (hz, max_tasks) = (or(how.hz, usual.hz), or(how.max_tasks, usual.max_tasks));
        if out.is_null() || hz > 1000 || max_tasks > 1_000_000 || how.max_objects > 1 << 24 {
            return Status::BadArgument;
        }
        let speed = if how.fast != 0 { Speed::Play } else { Speed::Edit };
        let names = names(&files);
        match World::new(
            files,
            Options { hz, max_tasks, max_objects: or(how.max_objects, usual.max_objects), speed, ..usual },
        ) {
            Ok(world) => {
                let (moves, events, texts, objects) = (vec![], vec![], vec![], vec![]);
                *out = Box::into_raw(Box::new(VWorld { world, moves, events, texts, objects, broken: false }));
                Status::Ok
            }
            Err(r) => {
                say_which(which, &names, &r);
                explain(why, &r)
            }
        }
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn juke_world_create(
    src: *const c_char,
    len: usize,
    hz: u32,
    max_tasks: u32,
    out: *mut *mut VWorld,
    why: *mut VDiagnostic,
) -> Status {
    if hz == 0 || max_tasks == 0 {
        return Status::BadArgument;
    }
    unsafe { juke_open(src, len, &VOptions { hz, max_tasks, ..Default::default() }, out, why) }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn juke_world_destroy(w: *mut VWorld) {
    if !w.is_null() {
        let _ = catch_unwind(AssertUnwindSafe(|| drop(unsafe { Box::from_raw(w) })));
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn juke_spawn(
    w: *mut VWorld,
    kind: *const c_char,
    kind_len: usize,
    name: *const c_char,
    name_len: usize,
    host_id: u64,
    out: *mut VHandle,
) -> Status {
    unsafe {
        with(w, |w| {
            let (Some(k), Some(n)) = (text(kind, kind_len), text(name, name_len)) else { return Status::BadArgument };
            if out.is_null() {
                return Status::BadArgument;
            }
            let Some(l) = w.world.spawn(k, n, host_id) else { return Status::BadArgument };
            *out = l.into();
            Status::Ok
        })
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn juke_despawn(w: *mut VWorld, h: VHandle) -> Status {
    unsafe { with(w, |w| if w.world.despawn(h.into()) { Status::Ok } else { Status::StaleHandle }) }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn juke_tick(w: *mut VWorld, inputs: *const VInput, n: usize) -> Status {
    unsafe {
        with(w, |w| {
            if inputs.is_null() && n > 0 {
                return Status::BadArgument;
            }
            let list = if n == 0 { &[] } else { std::slice::from_raw_parts(inputs, n) };
            if list.iter().any(|i| !i.move_x.is_finite() || !i.move_y.is_finite()) {
                return Status::BadArgument;
            }
            let one = |i: &VInput| {
                let on = |bit| i.flags & bit != 0;
                Input::new(i.object.into(), i.move_x, i.move_y, on(1), on(2), on(4))
            };
            w.moves.clear();
            w.events.clear();
            if !w.world.tick(&list.iter().map(one).collect::<Vec<_>>()) {
                return Status::StaleHandle;
            }
            let one = |m: &Move| VMove { object: m.object.into(), host_id: m.host_id, d: m.d, reserved: 0 };
            w.moves.extend(w.world.moves().iter().map(one));
            Status::Ok
        })
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn juke_moves(w: *mut VWorld, out: *mut *const VMove, count: *mut usize) -> Status {
    unsafe { with(w, |w| give(&w.moves, out, count)) }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn juke_events(w: *mut VWorld, out: *mut *const VEvent, count: *mut usize) -> Status {
    unsafe {
        with(w, |w| {
            w.events.clear();
            w.texts.clear();
            for e in w.world.events() {
                let (what, object, host_id, text) = match e {
                    Event::Made { object, kind } => (0, object, w.world.host_id(object).unwrap_or(0), kind),
                    Event::Gone { object, host_id } => (1, object, host_id, String::new()),
                    Event::Cue { object, host_id, name } => (2, object, host_id, name),
                };
                let text = CString::new(text).unwrap_or_default();
                w.events.push(VEvent { what, reserved: 0, object: object.into(), host_id, text: text.as_ptr() });
                w.texts.push(text)
            }
            give(&w.events, out, count)
        })
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn juke_set_host_id(w: *mut VWorld, h: VHandle, id: u64) -> Status {
    unsafe { with(w, |w| if w.world.set_host_id(h.into(), id) { Status::Ok } else { Status::StaleHandle }) }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn juke_objects(
    w: *mut VWorld,
    kind: *const c_char,
    len: usize,
    out: *mut *const VObject,
    count: *mut usize,
) -> Status {
    unsafe {
        with(w, |w| {
            let Some(kind) = text(kind, len) else { return Status::BadArgument };
            let one = |l: Link| VObject { object: l.into(), host_id: w.world.host_id(l).unwrap_or(0) };
            w.objects = w.world.all(kind).into_iter().map(one).collect();
            give(&w.objects, out, count)
        })
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn juke_numbers(
    w: *const VWorld,
    kind: *const c_char,
    kind_len: usize,
    field: *const c_char,
    field_len: usize,
    out: *mut *const f32,
    count: *mut usize,
) -> Status {
    let (Some(k), Some(f)) = (unsafe { (text(kind, kind_len), text(field, field_len)) }) else {
        return Status::BadArgument;
    };
    look(w, Status::BadArgument, |w| match w.numbers(k, f) {
        Some(list) => unsafe { give(list, out, count) },
        None => Status::BadArgument,
    })
}
#[unsafe(no_mangle)]
unsafe extern "C" fn juke_places(
    w: *const VWorld,
    kind: *const c_char,
    len: usize,
    out: *mut [*const f32; 3],
    count: *mut usize,
) -> Status {
    let (Some(k), Some(out), Some(count)) = (unsafe { (text(kind, len), out.as_mut(), count.as_mut()) }) else {
        return Status::BadArgument;
    };
    look(w, Status::BadArgument, |w| {
        let Some(at) = w.places(k) else { return Status::BadArgument };
        (*out, *count) = (at.map(|a| a.as_ptr()), at[0].len());
        Status::Ok
    })
}
#[unsafe(no_mangle)]
unsafe extern "C" fn juke_radii(
    w: *const VWorld,
    kind: *const c_char,
    len: usize,
    out: *mut *const f32,
    count: *mut usize,
) -> Status {
    let Some(k) = (unsafe { text(kind, len) }) else { return Status::BadArgument };
    look(w, Status::BadArgument, |w| match w.radii(k) {
        Some(list) => unsafe { give(list, out, count) },
        None => Status::BadArgument,
    })
}
#[unsafe(no_mangle)]
unsafe extern "C" fn juke_get(w: *const VWorld, h: VHandle, name: *const c_char, len: usize, out: *mut f32) -> Status {
    let (Some(n), Some(out)) = (unsafe { (text(name, len), out.as_mut()) }) else { return Status::BadArgument };
    look(w, Status::BadArgument, |w| {
        *out = match w.get(h.into(), n) {
            Some(Value::Num(v)) => v,
            Some(Value::Bool(v)) => v as u8 as f32,
            _ if !w.exists(h.into()) => return Status::StaleHandle,
            _ => return Status::BadArgument,
        };
        Status::Ok
    })
}
#[unsafe(no_mangle)]
unsafe extern "C" fn juke_set(w: *mut VWorld, h: VHandle, name: *const c_char, len: usize, v: f32) -> Status {
    unsafe {
        with(w, |w| {
            let Some(n) = text(name, len) else { return Status::BadArgument };
            let v = match w.world.get(h.into(), n) {
                Some(Value::Num(_)) if v.is_finite() => Value::Num(v),
                Some(Value::Bool(_)) if v == 0.0 || v == 1.0 => Value::Bool(v == 1.0),
                _ if !w.world.exists(h.into()) => return Status::StaleHandle,
                _ => return Status::BadArgument,
            };
            if w.world.set(h.into(), n, v) { Status::Ok } else { Status::BadArgument }
        })
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn juke_reload(w: *mut VWorld, src: *const c_char, len: usize, why: *mut VDiagnostic) -> Status {
    unsafe {
        with(w, |w| match text(src, len).map(|s| w.world.reload(s)) {
            None => Status::BadArgument,
            Some(Ok(())) => Status::Ok,
            Some(Err(r)) => explain(why, &r),
        })
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn juke_reload_files(
    w: *mut VWorld,
    files: *const VFile,
    count: usize,
    which: *mut usize,
    why: *mut VDiagnostic,
) -> Status {
    unsafe {
        with(w, |w| {
            let Some(files) = all_files(files, count) else { return Status::BadArgument };
            let names = names(&files);
            let Err(r) = w.world.reload(files) else { return Status::Ok };
            say_which(which, &names, &r);
            explain(why, &r)
        })
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn juke_list(
    w: *const VWorld,
    h: VHandle,
    name: *const c_char,
    len: usize,
    out: *mut *const f32,
    count: *mut usize,
) -> Status {
    let Some(n) = (unsafe { text(name, len) }) else { return Status::BadArgument };
    look(w, Status::BadArgument, |w| match w.numbers_in(h.into(), n) {
        Some(list) => unsafe { give(list, out, count) },
        None if !w.exists(h.into()) => Status::StaleHandle,
        None => Status::BadArgument,
    })
}
#[unsafe(no_mangle)]
unsafe extern "C" fn juke_set_list(
    w: *mut VWorld,
    h: VHandle,
    name: *const c_char,
    len: usize,
    from: *const f32,
    count: usize,
) -> Status {
    unsafe {
        with(w, |w| {
            let Some(n) = text(name, len) else { return Status::BadArgument };
            if from.is_null() && count > 0 || count > 1 << 24 {
                return Status::BadArgument;
            }
            let all = if count == 0 { &[] } else { std::slice::from_raw_parts(from, count) };
            match w.world.set_numbers_in(h.into(), n, all) {
                true => Status::Ok,
                false if !w.world.exists(h.into()) => Status::StaleHandle,
                false => Status::BadArgument,
            }
        })
    }
}
/// What the interface calls a tuning value: `reload`, or `Wolf.rest` if other kinds have one with the same name.
fn public_name(w: &World, t: &Tuning) -> String {
    let others = w.tunings().iter().any(|o| o.name == t.name && o.kind != t.kind);
    if others { format!("{}.{}", t.kind, t.name) } else { t.name.clone() }
}
/// The name inside of the object. Both `Wolf.rest` and `rest` are fine for a wolf.
fn own_name<'a>(w: &World, who: Link, name: &'a str) -> &'a str {
    match name.split_once('.') {
        Some((kind, rest)) if w.all(kind).contains(&who) => rest,
        _ => name,
    }
}
#[unsafe(no_mangle)]
extern "C" fn juke_tuning_count(w: *const VWorld) -> usize {
    look(w, 0, |w| w.tunings().len())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn juke_tuning_at(w: *const VWorld, i: usize, out: *mut VTuning) -> Status {
    let Some(out) = (unsafe { out.as_mut() }) else { return Status::BadArgument };
    look(w, Status::BadArgument, |w| {
        let Some(t) = w.tunings().get(i) else { return Status::BadArgument };
        put(&mut out.name, &public_name(w, t));
        put(&mut out.ty, &t.ty);
        out.default_value = t.first;
        Status::Ok
    })
}
#[unsafe(no_mangle)]
unsafe extern "C" fn juke_get_tuning(
    w: *const VWorld,
    h: VHandle,
    name: *const c_char,
    len: usize,
    value: *mut f32,
    is_own: *mut u32,
) -> Status {
    let Some(n) = (unsafe { text(name, len) }) else { return Status::BadArgument };
    look(w, Status::BadArgument, |w| {
        if !w.exists(h.into()) {
            return Status::StaleHandle;
        }
        let Some((v, own)) = w.tuning(h.into(), own_name(w, h.into(), n)) else { return Status::BadArgument };
        unsafe {
            if let Some(to) = value.as_mut() {
                *to = v
            }
            if let Some(to) = is_own.as_mut() {
                *to = own as u32
            }
        }
        Status::Ok
    })
}
unsafe fn tune(w: *mut VWorld, h: VHandle, name: *const c_char, len: usize, v: Option<f32>) -> Status {
    unsafe {
        with(w, |w| {
            let Some(n) = text(name, len) else { return Status::BadArgument };
            if !w.world.exists(h.into()) {
                return Status::StaleHandle;
            }
            let n = own_name(&w.world, h.into(), n);
            let fine = v.is_none_or(f32::is_finite) && w.world.tune(h.into(), n, v);
            if fine { Status::Ok } else { Status::BadArgument }
        })
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn juke_set_override(w: *mut VWorld, h: VHandle, name: *const c_char, len: usize, v: f32) -> Status {
    unsafe { tune(w, h, name, len, Some(v)) }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn juke_clear_override(w: *mut VWorld, h: VHandle, name: *const c_char, len: usize) -> Status {
    unsafe { tune(w, h, name, len, None) }
}
unsafe fn next(w: *mut VWorld, out: *mut VMessage, from: fn(&mut World) -> Option<Message>) -> u32 {
    let Some(out) = (unsafe { out.as_mut() }) else { return 0 };
    let tell = |w: &mut VWorld| {
        let Some(m) = from(&mut w.world) else { return Status::Refused };
        (out.is_fault, out.was_undone, out.tick) = (m.fault as u32, m.undone as u32, m.tick);
        put(&mut out.text, &m.text);
        Status::Ok
    };
    (unsafe { with(w, tell) } == Status::Ok) as u32
}
#[unsafe(no_mangle)]
unsafe extern "C" fn juke_next_message(w: *mut VWorld, out: *mut VMessage) -> u32 {
    unsafe { next(w, out, World::next_message) }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn juke_next_ending(w: *mut VWorld, out: *mut VMessage) -> u32 {
    unsafe { next(w, out, World::next_ending) }
}
#[unsafe(no_mangle)]
extern "C" fn juke_live_tasks(w: *const VWorld) -> u32 {
    look(w, 0, |w| w.live_tasks() as u32)
}
#[unsafe(no_mangle)]
extern "C" fn juke_state_hash(w: *const VWorld) -> u64 {
    look(w, 0, World::hash)
}

/// Juke was called Volley until December 2026. A host that was written for volley.h or volley_native.h, which are kept in
/// history/runtime/include, only has to be linked again. Because of these names, a program can be linked with the
/// runtime from before Juke or with this library, and not with both.
macro_rules! old_names {
    ($($old:ident = $new:ident($($a:ident: $t:ty),*) -> $r:ty;)*) => {$(
        #[unsafe(no_mangle)]
        unsafe extern "C" fn $old($($a: $t),*) -> $r {
            #[allow(unused_unsafe)] // some of them are safe
            unsafe { $new($($a),*) }
        }
    )*};
}
old_names! {
    volley_abi_version = juke_abi_version() -> u32;
    volley_check = juke_check(src: *const c_char, len: usize, why: *mut VDiagnostic) -> Status;
    volley_open = juke_open(src: *const c_char, len: usize, how: *const VOptions, out: *mut *mut VWorld, why: *mut VDiagnostic) -> Status;
    volley_world_create = juke_world_create(src: *const c_char, len: usize, hz: u32, max_tasks: u32, out: *mut *mut VWorld, why: *mut VDiagnostic) -> Status;
    volley_world_destroy = juke_world_destroy(w: *mut VWorld) -> ();
    volley_spawn = juke_spawn(w: *mut VWorld, kind: *const c_char, kind_len: usize, name: *const c_char, name_len: usize, host_id: u64, out: *mut VHandle) -> Status;
    volley_despawn = juke_despawn(w: *mut VWorld, h: VHandle) -> Status;
    volley_tick = juke_tick(w: *mut VWorld, inputs: *const VInput, n: usize) -> Status;
    volley_moves = juke_moves(w: *mut VWorld, out: *mut *const VMove, count: *mut usize) -> Status;
    volley_events = juke_events(w: *mut VWorld, out: *mut *const VEvent, count: *mut usize) -> Status;
    volley_set_host_id = juke_set_host_id(w: *mut VWorld, h: VHandle, id: u64) -> Status;
    volley_objects = juke_objects(w: *mut VWorld, kind: *const c_char, len: usize, out: *mut *const VObject, count: *mut usize) -> Status;
    volley_numbers = juke_numbers(w: *const VWorld, kind: *const c_char, kind_len: usize, field: *const c_char, field_len: usize, out: *mut *const f32, count: *mut usize) -> Status;
    volley_places = juke_places(w: *const VWorld, kind: *const c_char, len: usize, out: *mut [*const f32; 3], count: *mut usize) -> Status;
    volley_radii = juke_radii(w: *const VWorld, kind: *const c_char, len: usize, out: *mut *const f32, count: *mut usize) -> Status;
    volley_get = juke_get(w: *const VWorld, h: VHandle, name: *const c_char, len: usize, out: *mut f32) -> Status;
    volley_set = juke_set(w: *mut VWorld, h: VHandle, name: *const c_char, len: usize, v: f32) -> Status;
    volley_reload = juke_reload(w: *mut VWorld, src: *const c_char, len: usize, why: *mut VDiagnostic) -> Status;
    volley_tuning_count = juke_tuning_count(w: *const VWorld) -> usize;
    volley_tuning_at = juke_tuning_at(w: *const VWorld, i: usize, out: *mut VTuning) -> Status;
    volley_get_tuning = juke_get_tuning(w: *const VWorld, h: VHandle, name: *const c_char, len: usize, value: *mut f32, is_own: *mut u32) -> Status;
    volley_set_override = juke_set_override(w: *mut VWorld, h: VHandle, name: *const c_char, len: usize, v: f32) -> Status;
    volley_clear_override = juke_clear_override(w: *mut VWorld, h: VHandle, name: *const c_char, len: usize) -> Status;
    volley_next_message = juke_next_message(w: *mut VWorld, out: *mut VMessage) -> u32;
    volley_next_ending = juke_next_ending(w: *mut VWorld, out: *mut VMessage) -> u32;
    volley_live_tasks = juke_live_tasks(w: *const VWorld) -> u32;
    volley_state_hash = juke_state_hash(w: *const VWorld) -> u64;
}
