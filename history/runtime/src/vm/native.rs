//! Juke, in the root of the repository, held against this runtime. The same game is written in both forms of the
//! language, gets the same inputs and edits, and has to give the same result after every tick, down to the last bit.
//! `GAMES=1000 cargo test -p volley_runtime native --release` plays more of them.
use super::*;
use juke as native;

struct Rng(u64);
impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % n
    }
    fn one_in(&mut self, n: usize) -> bool {
        self.below(n) == 0
    }
    fn pick<'a>(&mut self, all: &[&'a str]) -> &'a str {
        all[self.below(all.len())]
    }
}
fn how_many(usual: u64) -> u64 {
    std::env::var("GAMES").ok().and_then(|n| n.parse().ok()).unwrap_or(usual)
}
/// Not a number is the same as not a number. Everything else has to match bit for bit.
fn same(a: f32, b: f32) -> bool {
    a.to_bits() == b.to_bits() || a.is_nan() && b.is_nan()
}

/// Everything that a step can change, except what the game has already said.
struct Before {
    places: Vec<Place>,
    tasks: Vec<Task>,
    replaced: BTreeSet<u64>,
    endings: usize,
}
impl World {
    fn before(&self) -> Before {
        let obj = |o: &Obj| Obj {
            ty: o.ty.clone(),
            name: o.name.clone(),
            fields: o.fields.clone(),
            started: o.started.clone(),
            ..*o
        };
        let frame = |f: &Frame| Frame {
            code: f.code.clone(),
            prog: f.prog.clone(),
            stack: f.stack.clone(),
            slots: f.slots.clone(),
            ..*f
        };
        let task = |t: &Task| Task {
            key: t.key.clone(),
            fun: t.fun.clone(),
            frame: t.frame.as_ref().map(frame),
            needs: t.needs.clone(),
            ..*t
        };
        Before {
            places: self
                .places
                .iter()
                .map(|p| Place { generation: p.generation, obj: p.obj.as_ref().map(obj) })
                .collect(),
            tasks: self.tasks.iter().map(task).collect(),
            replaced: self.replaced.clone(),
            endings: self.endings.len(),
        }
    }
    fn put_back(&mut self, b: Before) {
        (self.places, self.tasks, self.replaced) = (b.places, b.tasks, b.replaced);
        self.endings.truncate(b.endings)
    }
    /// `tick`, with the one difference that the native compiler is meant to have: a step that fails has changed
    /// nothing. Here that is done in the simplest way there is, by copying the whole world before every step.
    fn tick_that_undoes(&mut self, inputs: impl Iterator<Item = (Handle, Input, bool)>) {
        let mut by_slot = BTreeMap::new();
        for (h, i, ground) in inputs {
            let b = self.object(h).and_then(|o| self.body_of(o)).expect("body");
            by_slot.insert(h.slot, (b, i, ground));
        }
        self.moves.clear();
        self.tick_no += 1;
        for (b, _, g) in by_slot.values() {
            self.object_mut(*b).expect("body").on_ground = *g
        }
        let prog = self.prog.clone();
        for h in &prog.handlers {
            for slot in 0..self.places.len() {
                let p = &self.places[slot];
                if p.obj.as_ref().is_none_or(|o| o.ty != h.ty) {
                    continue;
                }
                let input = by_slot.get(&(slot as u32)).map(|x| x.1).unwrap_or_default();
                let me = Handle { slot: slot as u32, generation: p.generation };
                let args = vec![Val::Handle(me), Val::Input(input), Val::Num(self.dt)];
                let before = self.before();
                let mut f = frame(&prog.fns[&h.fun], prog.clone(), args);
                if let Err(e) = exec(&mut f, Some(self), &mut None, &mut { BUDGET }, 0) {
                    self.put_back(before);
                    self.fault(&h.fun, e)
                }
            }
        }
        self.in_tasks = true;
        for id in self.tasks.iter().map(|t| t.id).collect::<Vec<_>>() {
            let now = self.tick_no;
            let Some(t) = self.task_index(id).map(|i| &mut self.tasks[i]).filter(|t| !t.dead && t.wake <= now) else {
                continue;
            };
            if let Some(before) = t.stands_in_for.take() {
                self.replaced.remove(&before);
            }
            let mut f = t.frame.take().expect("frame");
            let mut state = Some((t.stepped, t.wake));
            let (name, owner) = (t.fun.name.clone(), t.owner);
            let before = self.before();
            self.running = Some(id);
            let out = exec(&mut f, Some(self), &mut state, &mut { BUDGET }, 0);
            self.running = None;
            let again = matches!(out, Ok(Out::Suspend));
            if let Err(e) = out {
                self.put_back(before);
                self.explain(owner, &name, true, &format!("an error at line {}: {}", e.at.line, e.message));
                self.fault(&name, e)
            }
            if let Some(t) = self.task_index(id).map(|i| &mut self.tasks[i]) {
                (t.stepped, t.wake) = state.unwrap();
                t.dead = !again;
                t.frame = again.then_some(f)
            }
        }
        self.in_tasks = false;
        for t in self.tasks.extract_if(.., |t| t.dead).collect::<Vec<_>>() {
            self.forget(&t, None)
        }
        self.move_bodies()
    }
}

/// The same game twice.
struct Both {
    /// Whether an error undoes its step, as native code does. Otherwise it leaves half of it, as the reference does.
    undo: bool,
    old: World,
    new: native::World,
    /// Everyone in the level, as each of the two knows them.
    all: Vec<(Handle, native::Link)>,
}
impl Both {
    fn new(old: &str, new: &str, hz: u32, undo: bool, speed: native::Speed) -> Both {
        let old = World::new(old, hz, 4096).unwrap_or_else(|e| panic!("{old}\nline {}: {}", e.at.line, e.message));
        let how = native::Options { hz, max_tasks: 4096, undo, speed, ..Default::default() };
        let new = native::World::new(new, how).unwrap_or_else(|e| panic!("{new}\nline {}: {}", e.line, e.message));
        Both { undo, old, new, all: vec![] }
    }
    fn spawn(&mut self, kind: &str, name: &str, id: u64) -> (Handle, native::Link) {
        let (a, b) = (self.old.spawn(kind, name, id).expect("kind"), self.new.spawn(kind, name, id).expect("kind"));
        self.all.push((a, b));
        (a, b)
    }
    fn despawn(&mut self, i: usize) {
        let (a, b) = self.all.remove(i);
        assert!(self.old.despawn(a) && self.new.despawn(b));
        // Here a newcomer goes last. In the reference it gets the first free place, and goes when that place comes
        // up. So there, places that came free are filled with nobody.
        for p in self.old.places.iter_mut().filter(|p| p.obj.is_none()) {
            p.generation += 1;
            p.obj = Some(Obj {
                ty: "nobody".into(),
                name: "nobody".into(),
                host_id: 0,
                on_ground: false,
                motion: None,
                fields: vec![],
                owner: None,
                started: vec![],
            })
        }
    }
    fn tick(&mut self, inputs: &[(usize, Input, bool)]) {
        let new: Vec<_> =
            inputs.iter().map(|(i, x, g)| native::Input::new(self.all[*i].1, x.x, x.y, *g, x.jump, x.dash)).collect();
        let old = inputs.iter().map(|(i, x, g)| (self.all[*i].0, *x, *g));
        if self.undo {
            self.old.tick_that_undoes(old)
        } else {
            assert!(self.old.tick(old))
        }
        assert!(self.new.tick(&new));
    }
    fn compare(&mut self, what: &str) -> Result<(), String> {
        // who moved, by age, because the two list the moves in another order
        let nth = |f: &dyn Fn(&(Handle, native::Link)) -> bool| self.all.iter().position(f).expect("in the level");
        let mut a: Vec<_> = self.old.moves.iter().map(|m| (nth(&|x| x.0 == m.object), m.host_id, m.d)).collect();
        let mut b: Vec<_> = self.new.moves().iter().map(|m| (nth(&|x| x.1 == m.object), m.host_id, m.d)).collect();
        a.sort_by_key(|m| m.0);
        b.sort_by_key(|m| m.0);
        let same_move = |x: &(usize, u64, [f32; 3]), y: &(usize, u64, [f32; 3])| {
            (x.0, x.1) == (y.0, y.1) && x.2.iter().zip(y.2).all(|(x, y)| same(*x, y))
        };
        if a.len() != b.len() || !a.iter().zip(&b).all(|(x, y)| same_move(x, y)) {
            return Err(format!("{what}: moves\n{a:?}\n{b:?}"));
        }
        let tidy = |s: String| {
            s.replace("Player.update", "update").replace("A.update", "a_update").replace("B.update", "b_update")
        };
        for (name, a, b) in [
            (
                "messages",
                self.old.messages.drain(..).collect::<Vec<_>>(),
                std::iter::from_fn(|| self.new.next_message()).collect::<Vec<_>>(),
            ),
            ("endings", self.old.endings.drain(..).collect(), std::iter::from_fn(|| self.new.next_ending()).collect()),
        ] {
            // the dash is on another line in player.jk
            let same_line = |s: String| if s.starts_with("dash ") { s.replace("line 48:", "line 38:") } else { s };
            let a: Vec<_> = a.into_iter().map(|m| (m.fault, m.tick, same_line(m.text))).collect();
            let b: Vec<_> = b.into_iter().map(|m| (m.fault, m.tick, tidy(m.text))).collect();
            if a != b {
                return Err(format!("{what}: {name}\n{a:#?}\n{b:#?}"));
            }
        }
        if self.old.live_tasks() != self.new.live_tasks() {
            return Err(format!("{what}: {} tasks, and {}", self.old.live_tasks(), self.new.live_tasks()));
        }
        Ok(())
    }
}

const PLAYER: [&str; 2] = [include_str!("../../../game/player.vol"), include_str!("../../../../examples/player.jk")];
/// Edits that somebody could make while the jump lab runs, in both forms of the language.
const EDITS: [[(&str, &str); 2]; 6] = [
    [("run_speed: Speed = 6mps", "run_speed: Speed = 9.5mps"), ("run_speed = 6m/s", "run_speed = 9.5m/s")],
    [("dash_time: Seconds = 0.15s", "dash_time: Seconds = 0.4s"), ("dash_time = 0.15s", "dash_time = 0.4s")],
    [("gravity: Acceleration = 20mps2", "gravity: Acceleration = -3mps2"), ("gravity = 20m/s^2", "gravity = -3m/s^2")],
    [("        p.last_on_ground.clear()\n", "\n"), ("            last_on_ground.clear()\n", "\n")],
    [("p.tuning.dash_distance, p.tuning.dash_time)", "2m, 0.3s)"), ("dash_distance, dash_time)", "2m, 0.3s)")],
    [("can_jump && wants_jump", "wants_jump"), ("can_jump and wants_jump", "wants_jump")],
];
const TUNING: [&str; 7] =
    ["run_speed", "jump_speed", "gravity", "dash_distance", "dash_time", "coyote_time", "jump_buffer"];

/// Players that run, jump, dash, come and go, while somebody edits the code and the numbers of single players.
/// Next to some files of this runtime there is one of Juke with the same name, and each is another language to the other.
#[test]
fn a_file_of_the_reference_is_not_taken_for_juke() {
    for (old, new) in [
        (PLAYER[0], PLAYER[1]),
        (include_str!("../../bench/guards.vol"), include_str!("../../../../benchmarks/gameplay/guards.jk")),
        (include_str!("../../bench/sparks.vol"), include_str!("../../../../benchmarks/gameplay/sparks.jk")),
    ] {
        assert!(native::check::check(new).is_ok() && native::check::check(old).is_err());
        assert!(World::new(old, 60, 8).is_ok() && World::new(new, 60, 8).is_err());
    }
}

#[test]
fn the_jump_lab_moves_the_same_bit_for_bit() {
    let mut r = Rng(0x9e37_79b9_7f4a_7c15);
    let (mut ticks, mut moves, mut edits, mut faults) = (0, 0, 0, 0);
    for game in 0..how_many(8) {
        let hz = [60, 30, 144, 50][r.below(4)];
        let mut g = Both::new(PLAYER[0], PLAYER[1], hz, game % 2 == 0, native::Speed::Edit);
        let names = ["Ada", "Bo", "Cy", "Dee"];
        for i in 0..1 + r.below(4) {
            g.spawn("Player", names[i], i as u64);
        }
        for t in 0..600 {
            match r.below(60) {
                0 if g.all.len() < 6 => {
                    let n = r.below(4);
                    g.spawn("Player", names[n], n as u64 + 10);
                }
                1 if g.all.len() > 1 => g.despawn(r.below(g.all.len())),
                2..6 => {
                    let (i, n) = (r.below(g.all.len()), TUNING[r.below(7)]);
                    let odd = [0.0, -1.0, 1e-9, 1e7, f32::MAX, f32::NAN, f32::INFINITY, f32::NEG_INFINITY];
                    let v = match r.below(4) {
                        0 => None,
                        1 if r.one_in(3) => Some(odd[r.below(8)]),
                        _ => Some(r.below(3000) as f32 / 100.0),
                    };
                    let (a, b) = g.all[i];
                    assert!(g.old.set_override(a, n, v) && g.new.tune(b, n, v));
                }
                6 if edits < 40 * (game + 1) => {
                    let mut src = PLAYER.map(String::from);
                    for e in EDITS.iter().filter(|_| r.one_in(2)) {
                        for (s, (from, to)) in src.iter_mut().zip(e) {
                            assert!(s.contains(from), "{from}");
                            *s = s.replace(from, to)
                        }
                    }
                    g.old.reload(&src[0]).unwrap_or_else(|e| panic!("{}", e.message));
                    g.new.reload(&src[1]).unwrap_or_else(|e| panic!("{}", e.message));
                    edits += 1
                }
                _ => {}
            }
            let inputs: Vec<_> = (0..g.all.len())
                .filter_map(|i| {
                    let axis = |r: &mut Rng| [0.0, 1.0, -1.0, 0.6, 0.123][r.below(5)];
                    let input = Input { x: axis(&mut r), y: axis(&mut r), jump: r.one_in(8), dash: r.one_in(12) };
                    (!r.one_in(10)).then(|| (i, input, !r.one_in(3)))
                })
                .collect();
            g.tick(&inputs);
            ticks += 1;
            moves += g.old.moves.len();
            faults += g.old.messages.len();
            g.compare(&format!("game {game}, tick {t}")).unwrap_or_else(|e| panic!("{e}"));
            for (a, b) in &g.all {
                for n in TUNING {
                    let (x, y) = (g.old.get_tuning(*a, n).unwrap(), g.new.tuning(*b, n).unwrap());
                    assert!(same(x.0, y.0) && x.1 == y.1, "{n}: {x:?} {y:?}")
                }
            }
        }
    }
    println!("{ticks} ticks, {moves} moves, {edits} live edits and {faults} errors, all the same in both");
}

/// The same piece of code in both forms. `§` stands for the object that the code belongs to, which the reference has
/// to look up again after every wait.
type Pair = (String, String);
fn pair(a: impl Into<String>, b: impl Into<String>) -> Pair {
    (a.into(), b.into())
}
fn twice(s: impl Into<String>) -> Pair {
    let s = s.into();
    (s.clone(), s)
}
macro_rules! both {
    ($($arg:expr),*; $old:literal, $new:literal) => { (format!($old, $($arg.0),*), format!($new, $($arg.1),*)) };
}

#[derive(Clone, Copy, PartialEq)]
enum Where {
    Update,
    Task,
    Function,
}
/// Writes games that nobody would write, with everything that both languages have.
struct Author<'a> {
    r: &'a mut Rng,
    kind: usize,
    place: Where,
    /// How many of the three numbers of an object exist in this version of the game.
    numbers: usize,
    locals: Vec<String>,
    next: usize,
    lines: Vec<Pair>,
    /// Functions that can be called from here. Later ones call only earlier ones, so every game ends.
    functions: usize,
    left: usize,
    /// Updates only calculate. Then the native compiler does many objects at once, and nobody may notice.
    simple: bool,
}
const KIND: [&str; 2] = ["A", "B"];
const LOW: [&str; 2] = ["a", "b"];
impl Author<'_> {
    fn is_simple(&self) -> bool {
        self.simple && self.place == Where::Update
    }
    fn literal(&mut self) -> String {
        const ODD: [&str; 6] = ["0.0", "1.0", "0.1", "1000000.0", "0.000001", "3.0"];
        if self.r.one_in(3) { self.r.pick(&ODD).into() } else { format!("{:?}", self.r.below(2000) as f32 / 64.0) }
    }
    fn number(&mut self, deep: usize, calls: bool) -> Pair {
        let k = LOW[self.kind];
        if deep == 0 || self.r.one_in(4) {
            return match self.r.below(8) {
                0 | 1 => twice(self.literal()),
                2 => pair("§tuning.t0", "t0"),
                3 if !self.locals.is_empty() => {
                    let i = self.r.below(self.locals.len());
                    twice(self.locals[i].clone())
                }
                4 => {
                    let axis = self.r.pick(&["x", "y", "z"]);
                    pair(format!("§v.{axis}"), format!("v.{axis}"))
                }
                _ => {
                    let n = self.r.below(self.numbers);
                    pair(format!("§n{n}"), format!("n{n}"))
                }
            };
        }
        let d = deep - 1;
        match self.r.below(13) {
            0..6 => {
                let op = self.r.pick(&["+", "-", "*", "/", "+", "-"]);
                let (x, y) = (self.number(d, calls), self.number(d, calls));
                (format!("({} {op} {})", x.0, y.0), format!("({} {op} {})", x.1, y.1))
            }
            6 => {
                let x = self.number(d, calls);
                both!(x; "(-{})", "(-{})")
            }
            7 => {
                // which of 0 and -0 is the smaller one is not settled in the reference, so the sign is taken off
                let f = self.r.pick(&["min", "max"]);
                let (x, y) = (self.number(d, calls), self.number(d, calls));
                (format!("({f}({}, {}) + 0.0)", x.0, y.0), format!("({f}({}, {}) + 0.0)", x.1, y.1))
            }
            8 => {
                let (x, y, z) = (self.number(d, calls), self.number(d, calls), self.number(d, calls));
                both!(x, y, z; "lerp({}, {}, {})", "lerp({}, {}, {})")
            }
            9 if !self.is_simple() => pair("§power.amount()", "power.amount()"),
            10 => {
                let v = self.vector(d);
                let axis = self.r.pick(&["x", "y", "z"]);
                (format!("({}).{axis}", v.0), format!("({}).{axis}", v.1))
            }
            _ if calls && self.functions > 0 && !self.is_simple() => {
                let f = self.r.below(self.functions);
                let x = self.number(d, calls);
                (format!("{k}_f{f}(me, {})", x.0), format!("{k}_f{f}({})", x.1))
            }
            _ => pair("(§body.gravity / 1mps2)", "(body.gravity / 1m/s^2)"),
        }
    }
    fn vector(&mut self, deep: usize) -> Pair {
        if deep == 0 || self.r.one_in(3) {
            return if self.place == Where::Update && self.r.one_in(3) {
                pair("input.direction", "input.direction")
            } else {
                pair("§v", "v")
            };
        }
        let d = deep - 1;
        match self.r.below(7) {
            0 => {
                let (x, y, z) = (self.number(d, false), self.number(d, false), self.number(d, false));
                both!(x, y, z; "Vec3({}, {}, {})", "vec({}, {}, {})")
            }
            1 | 2 => {
                let op = self.r.pick(&["+", "-"]);
                let (x, y) = (self.vector(d), self.vector(d));
                (format!("({} {op} {})", x.0, y.0), format!("({} {op} {})", x.1, y.1))
            }
            3 => {
                let (x, y) = (self.vector(d), self.number(d, false));
                let op = self.r.pick(&["*", "/"]);
                (format!("({} {op} {})", x.0, y.0), format!("({} {op} {})", x.1, y.1))
            }
            4 => {
                let x = self.vector(d);
                both!(x; "(-{})", "(-{})")
            }
            5 => {
                let x = self.vector(d);
                both!(x; "({}).normalized()", "({}).normalized()")
            }
            _ => {
                let (x, y, z) = (self.vector(d), self.vector(d), self.number(d, false));
                both!(x, y, z; "lerp({}, {}, {})", "lerp({}, {}, {})")
            }
        }
    }
    fn time(&mut self) -> Pair {
        if self.r.one_in(4) {
            let n = self.number(1, false);
            return both!(n; "({} * 1s)", "({} * 1s)");
        }
        if self.r.one_in(12) {
            return twice("5000000.0s"); // too long, so it ends the step
        }
        twice(format!("{:?}s", self.r.below(40) as f32 / 100.0))
    }
    fn truth(&mut self, deep: usize) -> Pair {
        if deep == 0 || self.r.one_in(3) {
            return match self.r.below(8) {
                0 => pair("§flag", "flag"),
                1 => pair("§clock.within(0.2s)", "clock.within(0.2s)"),
                2 => pair("§pause.finished()", "pause.finished()"),
                3 if !self.is_simple() => pair("§held.is_on()", "held.is_on()"),
                4 => pair("§body.on_ground", "body.on_ground"),
                5 if self.place == Where::Update => pair("input.jump.pressed", "input.jump.pressed"),
                6 => pair("§v.is_zero()", "v.is_zero()"),
                _ => twice(self.r.pick(&["true", "false"])),
            };
        }
        let d = deep - 1;
        match self.r.below(8) {
            0..4 => {
                let op = self.r.pick(&["<", ">", "<=", ">=", "==", "!="]);
                let (x, y) = (self.number(d, true), self.number(d, true));
                (format!("({} {op} {})", x.0, y.0), format!("({} {op} {})", x.1, y.1))
            }
            4 => {
                let (x, y) = (self.truth(d), self.truth(d));
                both!(x, y; "({} && {})", "({} and {})")
            }
            5 => {
                let (x, y) = (self.truth(d), self.truth(d));
                both!(x, y; "({} || {})", "({} or {})")
            }
            6 => {
                let x = self.truth(d);
                both!(x; "(!{})", "(not {})")
            }
            _ => {
                let (x, y) = (self.truth(d), self.truth(d));
                both!(x, y; "({} == {})", "({} == {})")
            }
        }
    }
    /// One line in each. The reference gets the object again at the start of the line.
    fn line(&mut self, x: Pair) {
        self.next += 1;
        let n = self.next;
        let old = if x.0.contains('§') {
            let leave = if self.place == Where::Function { "return 0.0" } else { "return" };
            let body = if x.0.contains("§body") {
                format!("var b{n} = m{n}.body.get() else {{ {leave} }}  ")
            } else {
                String::new()
            };
            let rest = x.0.replace("§body", &format!("b{n}")).replace('§', &format!("m{n}."));
            // two statements on one line, so that both forms count their lines alike
            format!("var m{n} = me.get() else {{ {leave} }}  {body}{rest}")
        } else {
            x.0
        };
        self.lines.push((old, x.1))
    }
    fn block(&mut self, deep: usize) {
        for _ in 0..1 + self.r.below(4) {
            self.statement(deep)
        }
    }
    fn statement(&mut self, deep: usize) {
        if self.left == 0 {
            return;
        }
        self.left -= 1;
        let (k, other) = (LOW[self.kind], LOW[1 - self.kind]);
        let task = self.place == Where::Task;
        match self.r.below(if self.is_simple() { 14 } else { 26 }) {
            0..5 => {
                let n = self.r.below(self.numbers);
                let op = self.r.pick(&["=", "=", "+=", "-=", "*=", "/="]);
                let x = self.number(3, true);
                self.line((format!("§n{n} {op} {}", x.0), format!("n{n} {op} {}", x.1)))
            }
            5 | 6 => {
                let x = self.vector(3);
                self.line(both!(x; "§v = {}", "v = {}"))
            }
            7 => {
                let (axis, x) = (self.r.pick(&["x", "y", "z"]), self.number(2, false));
                self.line((format!("§v.{axis} += {}", x.0), format!("v.{axis} += {}", x.1)))
            }
            8 => {
                let x = self.truth(2);
                self.line(both!(x; "§flag = {}", "flag = {}"))
            }
            9 | 10 => {
                let x = self.number(2, true);
                self.next += 1;
                let name = format!("x{}", self.next);
                self.line((format!("var {name} = {}", x.0), format!("let {name} = {}", x.1)));
                if self.r.one_in(2) {
                    let y = self.number(2, true);
                    self.line((format!("{name} += {}", y.0), format!("{name} += {}", y.1)))
                }
                self.locals.push(name)
            }
            11..14 if deep > 0 => {
                let x = self.truth(2);
                self.line(both!(x; "if {} {{", "if {} {{"));
                let before = self.locals.len();
                self.block(deep - 1);
                self.locals.truncate(before);
                if self.r.one_in(2) {
                    self.lines.push(twice("} else {"));
                    self.block(deep - 1);
                    self.locals.truncate(before)
                }
                self.lines.push(twice("}"))
            }
            14 => {
                let x = self.r.pick(&["restart", "clear"]);
                self.line((format!("§clock.{x}()"), format!("clock.{x}()")))
            }
            15 => {
                let x = self.time();
                self.line(both!(x; "§pause.start({})", "pause.start({})"))
            }
            16 => {
                let (n, x, t) = (self.r.pick(&["fast", "slow", "mud"]), self.number(1, false), self.time());
                let made = |x: &str, t: &str| format!("power.add(\"{n}\", {x}, {t})");
                self.line((format!("§{}", made(&x.0, &t.0)), made(&x.1, &t.1)))
            }
            17 if task => {
                let (n, x) = (self.r.pick(&["fast", "slow", "mud"]), self.number(1, false));
                self.line((format!("§power.hold(\"{n}\", {})", x.0), format!("power.hold(\"{n}\", {})", x.1)))
            }
            18 if task => self.line(pair("§held.hold()", "held.hold()")),
            19 => {
                let (t, x) = (self.r.below(2), self.number(1, true));
                let old = format!(
                    "if me.replace(\"{k}_t{t}\", {k}_t{t}(me, §other, {})).is_err() {{ log.warn(\"full\") }}",
                    x.0
                );
                self.line((old, format!("start {k}_t{t}(other, {})", x.1)));
            }
            20 if self.r.one_in(2) => {
                let t = self.r.below(2);
                self.line((format!("me.stop(\"{k}_t{t}\")"), format!("stop {k}_t{t}")))
            }
            21 => {
                let (n, x) = (self.r.below(2), self.number(1, false));
                self.line((
                    format!("{other}_poke{n}(§other, {})", x.0),
                    format!("if other {{ other.n{n} += {} }}", x.1),
                ))
            }
            22 => {
                let x = self.number(1, false);
                self.line((
                    format!("{other}_begin(§other, me, {})", x.0),
                    format!("if other {{ start other.{other}_t0(self, {}) }}", x.1),
                ))
            }
            23 if task && self.r.one_in(3) => {
                let t = self.time();
                let v = self.vector(1);
                self.line((
                    format!("await §body.slide({} * 1m, {})", v.0, t.0),
                    format!("wait body.slide({} * 1m, {})", v.1, t.1),
                ))
            }
            24 => {
                let v = self.vector(1);
                match self.r.below(4) {
                    0 => self.line(both!(v; "§body.run({} * 1mps)", "body.run({} * 1m/s)")),
                    1 => self.line(both!(v; "§body.velocity = {} * 1mps", "body.velocity = {} * 1m/s")),
                    2 => {
                        let x = self.number(1, false);
                        self.line(both!(x; "§body.gravity = {} * 1mps2", "body.gravity = {} * 1m/s^2"))
                    }
                    _ => {
                        let x = self.number(1, false);
                        self.line(both!(x; "§body.velocity.y -= {} * 1mps", "body.velocity.y -= {} * 1m/s"))
                    }
                }
            }
            _ if task => {
                let t = self.time();
                self.line(both!(t; "await sleep({})", "wait {}"))
            }
            _ if self.is_simple() => self.line(pair("§flag = !§flag", "flag = not flag")),
            _ => self.line(pair("log.warn(\"hello\")", "say(\"hello\")")),
        }
    }
}
/// A whole game. The same `seed` gives the same fields, and `body` decides what the code does.
fn write_game(r: &mut Rng, numbers: usize, simple: bool) -> Pair {
    let mut lines = vec![pair("play module test", "")];
    let mut late = vec![];
    for kind in 0..2 {
        let (k, other) = (LOW[kind], KIND[1 - kind]);
        lines.push((format!("struct {} {{", KIND[kind]), format!("object {} {{", KIND[kind])));
        let t0 = [r.below(50) as f32 / 8.0, r.below(50) as f32 / 8.0];
        late.push(format!("@tuning\nstruct {}Tuning {{\n    t0: f32 = {:?}\n}}", KIND[kind], t0[0]));
        lines.push((format!("tuning: {}Tuning", KIND[kind]), format!("tuning {{ t0 = {:?} }}", t0[0])));
        for n in 0..numbers {
            lines.push((format!("n{n}: f32 = {n}.5"), format!("n{n} = {n}.5")))
        }
        for (a, b) in [
            ("body: Handle<CharacterBody>", "body: Body"),
            ("v: Vec3", "v: Direction"),
            ("flag: bool = true", "flag = true"),
            ("clock: Stopwatch", "clock: Stopwatch"),
            ("pause: Countdown", "pause: Countdown"),
            ("power: Boost", "power: Boost"),
            ("held: Flag", "held: Flag"),
        ] {
            lines.push(pair(a, b))
        }
        lines.push((format!("other: Handle<{other}>"), format!("other: {other}?")));
        lines.push(pair("}", "input: Input"));
        let mut a = Author {
            r,
            kind,
            place: Where::Function,
            numbers,
            locals: vec![],
            next: 0,
            lines: vec![],
            functions: 0,
            left: 0,
            simple,
        };
        for f in 0..2 {
            (a.place, a.functions, a.left, a.locals) = (Where::Function, f, 5, vec!["x".into()]);
            let head = (
                format!("fn {k}_f{f}(me: Handle<{}>, x: f32) -> f32 {{", KIND[kind]),
                format!("function {k}_f{f}(x: number) {{"),
            );
            a.lines.push(head);
            a.block(1);
            let x = a.number(2, true);
            a.line(both!(x; "return {}", "return {}"));
            a.lines.push(twice("}"))
        }
        for t in 0..2 {
            (a.place, a.functions, a.left, a.locals) = (Where::Task, 2, 12, vec!["x".into()]);
            a.lines.push((
                format!("async fn {k}_t{t}(me: Handle<{}>, who: Handle<{other}>, x: f32) {{", KIND[kind]),
                format!("task {k}_t{t}(who: {other}?, x: number) {{"),
            ));
            let needs = a.r.one_in(2);
            if needs {
                a.lines.push(pair("needs(who)", "needs who"));
                a.lines.push(pair("var there = who.get() else { return }  there.held.hold()", "who.held.hold()"));
            }
            a.block(2);
            a.lines.push(pair("await sleep(0.05s)", "wait 0.05s"));
            if needs {
                a.lines.push(pair("var here = who.get() else { return }  here.n0 += x", "who.n0 += x"));
            }
            a.block(2);
            a.lines.push(twice("}"))
        }
        (a.place, a.functions, a.left, a.locals) = (Where::Update, 2, 14, vec![]);
        a.lines.push((
            format!("@on(Update) fn {k}_update(me: Handle<{}>, input: Input, dt: Seconds) {{", KIND[kind]),
            "on update {".into(),
        ));
        a.block(2);
        a.block(2);
        a.lines.push(twice("}"));
        lines.append(&mut a.lines);
        lines.push(pair("", "}"));
        for n in 0..2 {
            late.push(format!(
                "fn {k}_poke{n}(me: Handle<{}>, x: f32) {{ var m = me.get() else {{ return }}  m.n{n} += x }}",
                KIND[kind]
            ))
        }
        late.push(format!(
            "fn {k}_begin(me: Handle<{}>, who: Handle<{other}>, x: f32) {{ let m = me.get() else {{ return }}  \
             if me.replace(\"{k}_t0\", {k}_t0(me, who, x)).is_err() {{ log.warn(\"full\") }} }}",
            KIND[kind]
        ))
    }
    let join = |f: fn(&Pair) -> &String| lines.iter().map(|l| f(l).as_str()).collect::<Vec<_>>().join("\n");
    (join(|l| &l.0) + "\n" + &late.join("\n"), join(|l| &l.1))
}
impl Both {
    /// Every value of every object.
    fn compare_state(&mut self) -> Result<(), String> {
        for (a, b) in &self.all {
            let o = self.old.object(*a).expect("object");
            for (name, slot) in &o.fields {
                let get = |n: &str| self.new.get(*b, n);
                let num = |n: String, x: f32| matches!(get(&n), Some(native::Value::Num(y)) if same(x, y));
                let fine = match slot {
                    Slot::Val(Val::Num(x)) => num(name.to_string(), *x),
                    Slot::Val(Val::Vec(v)) => (0..3).all(|i| num(format!("{name}.{}", ["x", "y", "z"][i]), v[i])),
                    Slot::Val(Val::Bool(x)) => get(name) == Some(native::Value::Bool(*x)),
                    Slot::Val(Val::Handle(h)) if &**name == "body" => {
                        let m = self.old.object(*h).expect("body").motion.unwrap_or_default();
                        (0..3).all(|i| num(format!("body.velocity.{}", ["x", "y", "z"][i]), m.velocity[i]))
                            && num("body.gravity".into(), m.gravity)
                    }
                    _ => true,
                };
                if !fine {
                    let axes: Vec<_> = ["", ".x", ".y", ".z", ".gravity", ".velocity.y"]
                        .iter()
                        .filter_map(|a| get(&format!("{name}{a}")))
                        .collect();
                    return Err(format!("{name} of {}: {slot:?}, and {axes:?}", o.name));
                }
            }
        }
        Ok(())
    }
}

/// Games written by chance, played by chance, and edited while they run.
#[test]
fn games_that_nobody_would_write_play_the_same() {
    let from: u64 = std::env::var("FROM").ok().and_then(|n| n.parse().ok()).unwrap_or(0);
    let (mut ticks, mut early, mut said, mut failed, mut taken, mut refused) = (0u64, 0, 0, 0, 0, 0);
    for seed in from..from + how_many(16) {
        let mut r = Rng((seed + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let versions: Vec<_> = [3, 3, 2].iter().map(|n| write_game(&mut r, *n, false)).collect();
        let fail = |why: String, v: usize| -> ! {
            let dir = std::env::temp_dir();
            let _ = std::fs::write(dir.join("volley-old.vol"), &versions[v].0);
            let _ = std::fs::write(dir.join("juke-new.jk"), &versions[v].1);
            panic!("game {seed}, version {v}, written to {}: {why}", dir.display())
        };
        let mut g = Both::new(&versions[0].0, &versions[0].1, [60, 30][r.below(2)], seed % 2 == 0, native::Speed::Edit);
        let mut now = 0;
        for i in 0..5 {
            g.spawn(KIND[i % 2], ["P", "Q", "R", "S", "T"][i], i as u64);
        }
        for t in 0..150 {
            // everyone gets to know somebody of the other kind, who may be gone later
            if r.one_in(6) {
                let (i, j) = (r.below(g.all.len()), r.below(g.all.len()));
                let ((a, b), (to_a, to_b)) = (g.all[i], g.all[j]);
                if g.old.object(a).unwrap().ty != g.old.object(to_a).unwrap().ty {
                    g.old.set_field(a, "other", Val::Handle(to_a));
                    assert!(g.new.set(b, "other", native::Value::Link(to_b)))
                }
            }
            match r.below(30) {
                0 if g.all.len() > 2 => g.despawn(r.below(g.all.len())),
                1 if g.all.len() < 8 => {
                    let i = r.below(5);
                    g.spawn(KIND[r.below(2)], ["U", "V", "W", "X", "Y"][i], 9);
                }
                2 => {
                    let (a, b) = g.all[r.below(g.all.len())];
                    let v = (!r.one_in(4)).then(|| r.below(100) as f32 / 10.0);
                    assert!(g.old.set_override(a, "t0", v) && g.new.tune(b, "t0", v))
                }
                3 => {
                    let v = r.below(3);
                    let (a, b) = (g.old.reload(&versions[v].0), g.new.reload(&versions[v].1));
                    match (a, b) {
                        (Ok(()), Ok(())) => {
                            now = v;
                            taken += 1
                        }
                        (Err(a), Err(b)) if !a.code && !b.code => {
                            if (&a.field, &a.message) != (&b.field, &b.message) {
                                fail(format!("tick {t}: {}\n{}", a.message, b.message), v)
                            }
                            refused += 1
                        }
                        (a, b) => fail(format!("tick {t}: {a:?}\n{b:?}"), v),
                    }
                }
                _ => {}
            }
            let inputs: Vec<_> = (0..g.all.len())
                .filter_map(|i| {
                    let input = Input {
                        x: r.below(3) as f32 - 1.0,
                        y: r.below(3) as f32 - 1.0,
                        jump: r.one_in(3),
                        dash: false,
                    };
                    (!r.one_in(4)).then(|| (i, input, r.one_in(2)))
                })
                .collect();
            g.tick(&inputs);
            ticks += 1;
            early += g.old.endings.len();
            said += g.old.messages.len();
            failed += g.old.messages.iter().chain(&g.old.endings).filter(|m| m.fault).count();
            let result =
                g.compare(&format!("tick {t}")).and_then(|_| g.compare_state().map_err(|e| format!("tick {t}: {e}")));
            result.unwrap_or_else(|e| fail(e, now))
        }
    }
    println!(
        "{ticks} ticks, {said} messages, {early} early endings, {failed} errors, {taken} edits taken and {refused} refused, all the same in both"
    );
}

/// An update that only calculates is turned around by the native compiler: every line for many objects at once.
/// Nobody may be able to tell, whatever is calculated.
#[test]
fn doing_many_objects_at_once_changes_nothing() {
    let (mut values, mut at_once) = (0, 0);
    for seed in 0..how_many(16) {
        let mut r = Rng((seed + 77).wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let (old, new) = write_game(&mut r, 3, true);
        let program = native::check::check(&new).unwrap_or_else(|e| panic!("{new}\nline {}: {}", e.at.line, e.message));
        at_once += native::shortcuts::updates(&program).iter().filter(|u| u.at_once.is_ok()).count();
        let mut g = Both::new(&old, &new, 60, true, native::Speed::Play);
        for i in 0..75 {
            g.spawn(KIND[r.below(2)], "P", i);
        }
        for i in 0..g.all.len() {
            for n in ["n0", "n1", "n2"] {
                let odd = [0.0, -0.0, 1e-30, f32::MAX, f32::NAN, f32::INFINITY, -1.0];
                let v = if r.one_in(5) { odd[r.below(7)] } else { r.below(4000) as f32 / 100.0 - 20.0 };
                let (a, b) = g.all[i];
                g.old.set_field(a, n, Val::Num(v));
                assert!(g.new.set(b, n, native::Value::Num(v)))
            }
        }
        for t in 0..40 {
            if r.one_in(8) {
                g.despawn(r.below(g.all.len()));
            }
            let inputs: Vec<_> = (0..g.all.len())
                .map(|i| (i, Input { x: r.below(3) as f32 - 1.0, y: 0.5, jump: r.one_in(3), dash: false }, r.one_in(2)))
                .collect();
            g.tick(&inputs);
            values += g.all.len();
            let result = g.compare(&format!("tick {t}")).and_then(|_| g.compare_state());
            result.unwrap_or_else(|e| panic!("{new}\ngame {seed}, tick {t}: {e}"))
        }
    }
    println!("{at_once} updates did many at once, {values} turns, all the same in both");
    assert!(at_once > how_many(16) as usize)
}
