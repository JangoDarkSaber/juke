//! One Lua state with the gameplay library in it. This file is the only place the host touches Lua.
use mlua::{Function, HookTriggers, Lua, Result, Table, Value, VmState};
use std::cell::Cell;

const FILE: &str = "player.lua";
/// A single call that is still running after this many instructions is stopped, as an endless loop would freeze the game.
const TOO_LONG: (u32, u32) = (100_000, 10);

/// Why a file was turned down. The line is 0 when no line is to blame.
#[derive(Clone, PartialEq, Debug)]
pub struct Refusal {
    pub line: u32,
    pub message: String,
}
pub struct Change {
    pub name: String,
    pub from: f32,
    pub to: f32,
}
pub enum Reload {
    Live(Vec<Change>),
    Waiting(String),
    Refused(Refusal),
}
#[derive(Default, Clone, Copy)]
pub struct Sensed {
    pub position: [f32; 3],
    pub on_ground: bool,
}

struct Object {
    object: Table,
    body: Table,
}
pub struct World {
    pub lua: Lua,
    library: Table,
    step: Function,
    input: Function,
    objects: Vec<Option<Object>>,
}

/// Splits "player.lua:12: something" into its line and its message. Leaves out the stack trace.
fn place(text: &str) -> Refusal {
    let first = text.lines().next().unwrap_or("");
    let first = first.strip_prefix("runtime error: ").unwrap_or(first);
    first
        .strip_prefix(FILE)
        .and_then(|rest| rest.strip_prefix(':')?.split_once(": "))
        .and_then(|(line, message)| Some(Refusal { line: line.parse().ok()?, message: message.into() }))
        .unwrap_or(Refusal { line: 0, message: first.into() })
}

impl World {
    pub fn new(source: &str, hz: u32) -> std::result::Result<Self, Refusal> {
        let mut world = Self::empty(hz).expect("the gameplay library loads");
        match world.load(source) {
            Reload::Live(_) => Ok(world),
            Reload::Waiting(message) => Err(Refusal { line: 0, message }),
            Reload::Refused(why) => Err(why),
        }
    }
    fn empty(hz: u32) -> Result<Self> {
        // SAFETY: the library needs Lua's debug functions, and game files cannot reach them.
        let lua = unsafe { Lua::unsafe_new() };
        let (seen, rounds) = (Cell::new(0), Cell::new(0));
        lua.set_global_hook(HookTriggers::new().every_nth_instruction(TOO_LONG.0), move |lua, at| {
            let calls: i64 = lua.globals().raw_get("calls")?;
            rounds.set(if seen.replace(calls) == calls { rounds.get() + 1 } else { 0 });
            if rounds.get() < TOO_LONG.1 {
                return Ok(VmState::Continue);
            }
            rounds.set(0);
            let source = at.source().short_src.unwrap_or_default().into_owned();
            let line = at.current_line().unwrap_or(0);
            Err(mlua::Error::runtime(format!("{source}:{line}: this ran too long and was stopped")))
        })?;
        let library: Table = lua.load(include_str!("gameplay.lua")).set_name("=gameplay.lua").eval()?;
        library.set("hz", hz)?;
        Ok(World { step: library.get("step")?, input: library.get("input")?, library, lua, objects: vec![] })
    }
    /// Takes in a new version of the game file. Everything changes together, or nothing does.
    pub fn load(&mut self, source: &str) -> Reload {
        let load = || -> Result<Reload> {
            let (result, detail): (String, Value) = self.library.get::<Function>("load")?.call((source, FILE))?;
            Ok(match (&result[..], detail) {
                ("live", Value::Table(changes)) => Reload::Live(
                    changes
                        .sequence_values::<Table>()
                        .map(|c| {
                            c.and_then(|c| Ok(Change { name: c.get("name")?, from: c.get("from")?, to: c.get("to")? }))
                        })
                        .collect::<Result<_>>()?,
                ),
                ("waiting", why) => Reload::Waiting(why.to_string()?),
                (_, why) => Reload::Refused(place(&why.to_string()?)),
            })
        };
        load().unwrap_or_else(|e| Reload::Refused(place(&e.to_string())))
    }
    pub fn spawn(&mut self, class: &str, name: &str) -> std::result::Result<usize, String> {
        let made = self.library.get::<Function>("spawn").and_then(|f| f.call((class, name)));
        let (Some(object), Some(body)): (Option<Table>, Option<Table>) = made.map_err(|e| e.to_string())? else {
            return Err(format!("the gameplay code does not define {class}"));
        };
        self.objects.push(Some(Object { object, body }));
        Ok(self.objects.len() - 1)
    }
    /// The Lua object itself, for a host that needs to hand it to another or read what it remembers.
    pub fn object(&self, id: usize) -> Option<&Table> {
        self.objects[id].as_ref().map(|o| &o.object)
    }
    pub fn remove(&mut self, id: usize) {
        if let Some(o) = self.objects[id].take() {
            let _ = self.library.get::<Function>("remove").and_then(|f| f.call::<()>(o.object));
        }
    }
    pub fn sense(&mut self, id: usize, now: Sensed) {
        if let Some(o) = &self.objects[id] {
            let [x, y, z] = now.position;
            let _ = o.body.raw_set("on_ground", now.on_ground);
            let _ = o.body.raw_set("x", x).and(o.body.raw_set("y", y)).and(o.body.raw_set("z", z));
        }
    }
    /// Advances one step. An error here is a fault in the library, because it catches the ones in game code.
    pub fn step(&mut self, x: f32, y: f32, jump: bool, dash: bool) -> Result<()> {
        self.step.call(self.input.call::<Table>((x, y, jump, dash))?)
    }
    /// How far the object wants to move in the step that just ran.
    pub fn moved(&self, id: usize) -> Option<[f32; 3]> {
        let body = &self.objects[id].as_ref()?.body;
        Some([body.raw_get("dx").ok()?, body.raw_get("dy").ok()?, body.raw_get("dz").ok()?])
    }
    /// The value this object uses, and whether it is the object's own.
    pub fn tuned(&self, id: usize, name: &str) -> Option<(f32, bool)> {
        let object = &self.objects[id].as_ref()?.object;
        self.library.get::<Function>("tuned").and_then(|f| f.call((object, name))).ok()
    }
    pub fn set_own(&mut self, id: usize, name: &str, value: Option<f32>) {
        if let Some(o) = &self.objects[id] {
            let _ = o.object.raw_set(name, value);
        }
    }
    /// Messages from gameplay code: (is it a fault, text). A fault's stack trace follows its first line.
    pub fn messages(&mut self) -> Vec<(bool, String)> {
        let take = || -> Result<Vec<(bool, String)>> {
            let all: Table = self.library.get::<Function>("take_messages")?.call(())?;
            all.sequence_values::<Table>().map(|m| m.and_then(|m| Ok((m.get("fault")?, m.get("text")?)))).collect()
        };
        take().unwrap_or_default()
    }
    /// What the library did by itself lately, such as stopping a task whose player left.
    pub fn history(&self) -> String {
        self.library.get::<Function>("history").and_then(|f| f.call(())).unwrap_or_default()
    }
}
/// "Line 12: something", for showing on one line.
pub fn short(message: &str) -> String {
    match place(message) {
        Refusal { line: 0, message } => message,
        Refusal { line, message } => format!("Line {line}: {message}"),
    }
}
