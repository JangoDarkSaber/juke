//! Random games with everything in them: loops in loops, lists, objects that make and destroy each other, touching,
//! tasks, effects and errors. Compiled code and the simple model in model/mod.rs play them side by side, and after
//! every tick everything has to be the same, bit for bit. In some ticks the turns are nearly used up when the games begin,
//! so that they stop in the middle, and both have to stop at the same turn. `GAMES=1000 cargo test -p juke --test busy` plays
//! more of them, and `FROM=500` begins at another one. Most games are played with the compiler's shortcuts, and then the
//! model and half of the compiled ones look at each of them whether it leads to the right place. The model also holds all
//! that it does against the compiler's facts. Some games get other comments and spaces while they run.
#[path = "model/mod.rs"]
#[allow(dead_code)]
mod model;
use juke::{Options, Speed, Value, World, check::check, shortcuts};
use model::pair::Pair;
use model::{Cell, Event, Model, TURNS};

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
    fn pick<T: Copy>(&mut self, all: &[T]) -> T {
        all[self.below(all.len())]
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Where {
    Update,
    Touch,
    Task,
    Function,
}
const KINDS: [&str; 3] = ["Ant", "Bee", "Cat"];
/// Writes code that is right, and otherwise makes no sense.
struct Author<'a> {
    r: &'a mut Rng,
    kind: usize,
    place: Where,
    out: Vec<String>,
    numbers: Vec<String>,
    /// Those who are certain to be there, by name, and what they are.
    here: Vec<(String, usize)>,
    /// Names that a list has lent.
    things: Vec<String>,
    next: usize,
    left: usize,
    loops: usize,
    may_wait: bool,
    waits: usize,
    /// Which functions can be called from here.
    functions: usize,
}
impl Author<'_> {
    fn new_name(&mut self, start: &str) -> String {
        self.next += 1;
        format!("{start}{}", self.next)
    }
    fn num(&mut self, deep: usize) -> String {
        if deep == 0 || self.r.one_in(4) {
            return match self.r.below(16) {
                12 => format!("xs[{}]", self.index("xs")),
                13 => format!("(spots[{}].{} / 1m)", self.index("spots"), self.r.pick(&["x", "y", "z"])),
                14 => {
                    format!("things[{}].{}", self.index("things"), self.r.pick(&["worth", "way.x", "way.z", "worth"]))
                }
                15 => "things.count".into(),
                0..2 => format!("{:?}", self.r.below(400) as f32 / 32.0),
                2 if !self.numbers.is_empty() => {
                    let i = self.r.below(self.numbers.len());
                    self.numbers[i].clone()
                }
                3 => format!("v.{}", self.r.pick(&["x", "y", "z"])),
                4 => "xs.count".into(),
                5 => "friends.count".into(),
                6 => format!("all({}).count", self.r.pick(&KINDS)),
                7 => "life.pace.amount()".into(),
                8 => "life.hp".into(),
                9 if !self.here.is_empty() => {
                    let i = self.r.below(self.here.len());
                    format!("{}.n{}", self.here[i].0, self.r.below(2))
                }
                10 => "t0".into(),
                _ => format!("n{}", self.r.below(3)),
            };
        }
        let d = deep - 1;
        match self.r.below(10) {
            9 => format!("({}).length()", self.vec(d)),
            0..5 => {
                let op = self.r.pick(&["+", "-", "*", "/", "+"]);
                format!("({} {op} {})", self.num(d), self.num(d))
            }
            5 => format!("({}({}, {}) + 0.0)", self.r.pick(&["min", "max"]), self.num(d), self.num(d)),
            6 => format!("(-{})", self.num(d)),
            7 => format!("({}).{}", self.vec(d), self.r.pick(&["x", "y", "z"])),
            _ if self.functions > 0 => format!("f{}({})", self.r.below(self.functions), self.num(d)),
            _ => format!("lerp({}, {}, 0.3)", self.num(d), self.num(d)),
        }
    }
    fn vec(&mut self, deep: usize) -> String {
        if deep == 0 || self.r.one_in(2) {
            return self.r.pick(&["v", "v", "(body.velocity / 1m/s)", "(body.place / 1m)"]).into();
        }
        let d = deep - 1;
        match self.r.below(4) {
            0 => format!("vec({}, {}, {})", self.num(d), self.num(d), self.num(d)),
            1 => format!("({} {} {})", self.vec(d), self.r.pick(&["+", "-"]), self.vec(d)),
            2 => format!("({} * {})", self.vec(d), self.num(d)),
            _ => format!("({}).normalized()", self.vec(d)),
        }
    }
    /// A place in a list. Most are there, some are not, and a few cannot be one.
    fn index(&mut self, list: &str) -> String {
        match self.r.below(400) {
            0 => format!("{list}.count"),
            1 => "0.5".into(),
            2 => "(0 - 1)".into(),
            3..5 => "n0".into(),
            5..8 => "1".into(),
            // a number that a loop counts, or that was worked out before
            8..30 if !self.numbers.is_empty() => {
                let i = self.r.below(self.numbers.len());
                format!("{}{}", self.numbers[i], self.r.pick(&["", " - 1", " * 1", " + 0"]))
            }
            30..120 => format!("({list}.count - 1)"),
            120..140 if self.functions > 0 => format!("min(max(f{}(1), 0), 0)", self.r.below(self.functions)),
            _ => "0".into(),
        }
    }
    /// An Ant, or nobody.
    fn ant(&self) -> &'static str {
        ["self", "none", "other"][self.kind]
    }
    /// The name or the place of something in the list of parts.
    fn thing(&mut self) -> String {
        if !self.things.is_empty() && self.r.one_in(2) {
            let i = self.r.below(self.things.len());
            return self.things[i].clone();
        }
        format!("things[{}]", self.index("things"))
    }
    fn new_thing(&mut self) -> String {
        let (n, v, who) = (self.num(1), self.vec(1), self.ant());
        match self.r.below(6) {
            0 => "Thing()".into(),
            1 => self.thing(),
            2 => format!("Thing(who: {who}, worth: {n})"),
            3 => format!("Thing(way: {v}, on: false)"),
            4 => format!("Thing(who: {who}, way: {v}, worth: {n})"),
            _ => format!("Thing(worth: {n})"),
        }
    }
    /// Somewhere close to the others, so that many of them touch.
    fn somewhere(&mut self) -> String {
        let mut axis = || format!("{:?}m", self.r.below(40) as f32 / 8.0);
        let near = format!("vec({}, 0m, {})", axis(), axis());
        if self.r.one_in(3) { format!("body.place + {near} * 0.3") } else { near }
    }
    fn truth(&mut self, deep: usize) -> String {
        if deep == 0 || self.r.one_in(3) {
            return match self.r.below(9) {
                0 => "flag".into(),
                1 => "clock.within(0.2s)".into(),
                2 => "pause.finished()".into(),
                3 => "life.glow.is_on()".into(),
                4 => format!("xs.has({})", self.r.below(4)),
                5 => "(other == none)".into(),
                6 if !self.here.is_empty() => {
                    let i = self.r.below(self.here.len());
                    let (name, kind) = self.here[i].clone();
                    if kind == self.friend() { format!("friends.has({name})") } else { "flag".into() }
                }
                _ => format!("({} {} {})", self.num(1), self.r.pick(&["<", ">", "<=", "=="]), self.num(1)),
            };
        }
        let d = deep - 1;
        match self.r.below(4) {
            0 => format!("({} and {})", self.truth(d), self.truth(d)),
            1 => format!("({} or {})", self.truth(d), self.truth(d)),
            2 => format!("(not {})", self.truth(d)),
            _ => format!("({} {} {})", self.num(d), self.r.pick(&["<", ">", ">=", "!="]), self.num(d)),
        }
    }
    fn time(&mut self) -> String {
        match self.r.below(40) {
            0 => "5000000s".into(), // too long, so it ends the step
            1..4 => format!("{} * 1s", self.num(1)),
            _ => format!("{:?}s", self.r.below(30) as f32 / 100.0),
        }
    }
    fn friend(&self) -> usize {
        (self.kind + 1) % 3
    }
    fn line(&mut self, s: impl Into<String>) {
        self.out.push(s.into())
    }
    /// What is inside of brackets. Names from in there are not known behind it.
    fn block(&mut self, deep: usize) {
        let (numbers, here, waits, things) = (self.numbers.len(), self.here.len(), self.waits, self.things.len());
        for _ in 0..1 + self.r.below(3) {
            self.statement(deep)
        }
        self.numbers.truncate(numbers);
        self.here.truncate(here);
        self.things.truncate(things);
        if self.waits != waits {
            self.here.clear();
            self.things.clear()
        }
        self.line("}")
    }
    fn repeat(
        &mut self,
        head: String,
        item: Option<(String, usize)>,
        number: Option<String>,
        can_wait: bool,
        deep: usize,
    ) {
        self.line(head);
        let may_wait = self.may_wait;
        self.may_wait = can_wait && may_wait && self.r.one_in(2);
        // a wait further down would come before a line further up, in the next turn
        let hidden = if self.may_wait { std::mem::take(&mut self.here) } else { vec![] };
        if self.may_wait {
            self.things.clear()
        }
        let numbers = self.numbers.len();
        self.numbers.extend(number);
        let known = self.here.len();
        self.here.extend(item);
        self.loops += 1;
        let waits = self.waits;
        self.block(deep);
        self.loops -= 1;
        self.here.truncate(known);
        self.numbers.truncate(numbers);
        if self.waits == waits && self.may_wait {
            self.here = hidden
        }
        self.may_wait = may_wait
    }
    fn statement(&mut self, deep: usize) {
        if self.left == 0 {
            return self.line("n0 += 1");
        }
        self.left -= 1;
        let friend = self.friend();
        match self.r.below(62) {
            60.. if !self.numbers.is_empty() => {
                let (i, x, n) = (self.r.below(self.numbers.len()), self.truth(1), self.r.below(3));
                self.line(format!("if {x} {{ {} = {n} }}", self.numbers[i]))
            }
            48..50 => {
                let new = self.new_thing();
                self.line(format!("if things.count < 9 {{ things.add({new}) }}"))
            }
            50 => {
                let (at, x, op) = (self.index("xs"), self.num(1), self.r.pick(&["=", "+=", "*="]));
                self.line(format!("xs[{at}] {op} {x}"))
            }
            51 => {
                let (at, x) = (self.index("spots"), self.num(1));
                let how = self.r.pick(&["spots[AT].y += X * 1m", "spots[AT] = vec(X * 1m, 0m, 1m)"]);
                self.line(how.replace("AT", &at).replace('X', &x))
            }
            52..54 => {
                let (t, x) = (self.thing(), self.num(1));
                let how = self.r.pick(&[
                    "T.worth = X",
                    "T.worth -= X",
                    "T.way.y = X",
                    "T.way = v * X",
                    "T.on = not T.on",
                    "T.who = ANT",
                    "T.gain(X)",
                    "n1 += T.gain(1)",
                    "if T.on { T.who = none }",
                ]);
                self.line(how.replace("ANT", self.ant()).replace("T.", &format!("{t}.")).replace('X', &x))
            }
            54 => {
                let (at, new) = (self.index("things"), self.new_thing());
                self.line(format!("things[{at}] = {new}"))
            }
            55 => {
                let how = self.r.pick(&[
                    "xs.resize(N)",
                    "spots.resize(N)",
                    "things.resize(N)",
                    "things.resize(N)",
                    "things.resize(n0)",
                    "things.clear()",
                    "if things.count > 5 { things.clear() }",
                ]);
                let n = self.r.below(7);
                self.line(how.replace('N', &format!("{n}")))
            }
            56 => {
                let (name, t) = (self.new_name("t"), self.thing());
                self.line(format!("let {name} = {t}"));
                self.things.push(name)
            }
            57 if deep > 0 && self.loops < 2 => {
                let e = self.new_name("t");
                self.things.push(e.clone());
                self.repeat(format!("for each {e} in things {{"), None, None, false, deep - 1);
                self.things.retain(|t| *t != e)
            }
            58 => {
                let (name, t) = (self.new_name("g"), self.thing());
                self.line(format!("let {name} = {t}.who\nif {name} {{ {name}.n0 += 1 }}"))
            }
            59 if !self.here.is_empty() => {
                let i = self.r.below(self.here.len());
                let (e, x) = (self.here[i].0.clone(), self.num(1));
                let how = self.r.pick(&[
                    "E.things.add(Thing(worth: X))",
                    "E.things[0].worth += X",
                    "E.things[0].gain(X)",
                    "things.add(E.things[0])",
                    "for each q in E.things { q.worth += X }",
                    "E.things.resize(2)",
                    "E.xs[0] = X",
                ]);
                self.line(how.replace('E', &e).replace('X', &x))
            }
            0..4 => {
                let op = self.r.pick(&["=", "=", "+=", "-=", "*="]);
                let (n, x) = (self.r.below(3), self.num(2));
                self.line(format!("n{n} {op} {x}"))
            }
            4 => {
                let x = self.vec(2);
                self.line(format!("v = {x}"))
            }
            5 => {
                let x = self.truth(2);
                self.line(format!("flag = {x}"))
            }
            6 => {
                let (name, x) = (self.new_name("x"), self.num(2));
                self.line(format!("let {name} = {x}"));
                self.numbers.push(name)
            }
            7..10 if deep > 0 => {
                let x = self.truth(2);
                self.line(format!("if {x} {{"));
                self.block(deep - 1);
                if self.r.one_in(2) {
                    self.out.pop();
                    self.line("} else {");
                    self.block(deep - 1)
                }
            }
            10..12 if deep > 0 && self.loops < 2 => {
                let i = self.new_name("i");
                let to = if self.r.one_in(2) { format!("{}", self.r.below(4)) } else { "min(xs.count, 3)".into() };
                self.repeat(format!("for each {i} in 1 to {to} {{"), None, Some(i.clone()), true, deep - 1)
            }
            12 if deep > 0 && self.loops < 2 => {
                let (i, x) = (self.new_name("w"), self.truth(1));
                self.line(format!("let {i} = 0"));
                self.repeat(format!("while {i} < 3 and ({i} == 0 or {x}) {{\n{i} += 1"), None, None, true, deep - 1)
            }
            13..16 if deep > 0 && self.loops < 2 => {
                let (e, k) = (self.new_name("e"), self.r.below(3));
                // sometimes the name stands for somebody else after the first line
                let other = match k == friend && self.r.one_in(2) {
                    true => format!("\nn0 += {e}.n1\nif other {{ {e} = other }}\n{e}.n1 += 1"),
                    false => String::new(),
                };
                self.repeat(
                    format!("for each {e} in all({}) {{{other}", KINDS[k]),
                    Some((e.clone(), k)),
                    None,
                    false,
                    deep - 1,
                )
            }
            16 if deep > 0 && self.loops < 2 => {
                let e = self.new_name("e");
                self.repeat(format!("for each {e} in friends {{"), Some((e.clone(), friend)), None, false, deep - 1)
            }
            17 if deep > 0 && self.loops < 2 => {
                let e = self.new_name("e");
                if self.r.one_in(3) {
                    // taking things out of the list that the loop goes over
                    return self.line(format!("for each {e} in xs {{\nn2 += {e}\nxs.remove({e})\n}}"));
                }
                self.repeat(format!("for each {e} in xs {{"), None, Some(e.clone()), false, deep - 1)
            }
            18 if deep > 0 && self.loops < 2 => {
                let e = self.new_name("e");
                self.line(format!("for each {e} in all(Life) {{\n{e}.hp -= 0.5\nif {e}.hp < -3 {{ {e}.hurt(-4) }}"));
                self.line("}")
            }
            19 if deep > 0 && self.loops < 2 => {
                let e = self.new_name("e");
                self.line(format!("for each {e} in spots {{\nv += {e} / 1m\n}}"))
            }
            20 if self.loops > 0 => {
                let (x, w) = (self.truth(1), self.r.pick(&["break", "continue"]));
                self.line(format!("if {x} {{ {w} }}"))
            }
            21..24 => {
                let k = self.r.below(3);
                let (e, at, n) = (self.new_name("m"), self.somewhere(), self.num(1));
                let given = self.r.pick(&["", "(n1: 5)", "(t0: 2, n0: N)", "(flag: true, n2: N)"]).replace('N', &n);
                self.line(format!("if all(Life).count < 16 {{\nlet {e} = make {}{given} at {at}", KINDS[k]));
                self.here.push((e.clone(), k));
                match self.r.below(5) {
                    0 if k == friend => self.line(format!("friends.add({e})")),
                    4 => self.line(format!("{e}.body.velocity.x = {n} * 1m/s")),
                    1 if k == friend => self.line(format!("other = {e}")),
                    2 => self.line(format!("start {e}.stroll({n})")),
                    _ => self.line(format!("{e}.n1 += {n}\n{e}.xs.add({n})")),
                }
                if self.r.one_in(8) {
                    self.line(format!("destroy {e}"))
                }
                self.here.pop();
                self.line("}")
            }
            24..26 | 45.. => {
                if self.here.is_empty() || self.r.one_in(6) {
                    self.line("if all(Life).count > 9 { destroy self }")
                } else {
                    let i = self.r.below(self.here.len());
                    let (e, x) = (self.here[i].0.clone(), self.truth(1));
                    self.line(format!("if {x} {{ destroy {e} }}"))
                }
            }
            26 if !self.here.is_empty() => {
                let i = self.r.below(self.here.len());
                let ((e, k), x) = (self.here[i].clone(), self.num(1));
                match self.r.below(6) {
                    0 => self.line(format!("{e}.life.hurt({x})")),
                    1 => self.line(format!("start {e}.stroll({x})")),
                    2 => self.line(format!("stop {e}.stroll")),
                    3 if k == friend => self.line(format!("friends.add({e})")),
                    4 => self.line(format!("{e}.body.velocity.z += {x} * 0.1m/s")),
                    _ => self.line(format!("{e}.n0 += {x}")),
                }
            }
            27 if !self.here.is_empty() => {
                let i = self.r.below(self.here.len());
                let (e, k) = self.here[i].clone();
                if k == friend {
                    let how = self.r.pick(&[
                        "friends.remove(E)",
                        "other = E",
                        "if not friends.has(E) { friends.add(E) }",
                        // from here on, this name stands for somebody else
                        "if other { E = other }",
                    ]);
                    self.line(how.replace('E', &e))
                }
            }
            28 => {
                let x = self.num(1);
                let how = self.r.pick(&["xs.add(X)", "xs.add(X)", "xs.remove(X)", "if xs.count > 9 { xs.clear() }"]);
                self.line(how.replace('X', &x))
            }
            29 => {
                let at = self.somewhere();
                let how = self.r.pick(&[
                    "spots.add(X)",
                    "spots.add(X)",
                    "spots.remove(X)",
                    "if spots.count > 5 { spots.clear() }",
                ]);
                self.line(how.replace('X', &at))
            }
            // an error, sometimes, and then all of this step has to be put back
            44 => {
                let x = self.truth(2);
                self.line(format!("if {x} {{ pause.start(5000000s) }}"))
            }
            30 => {
                // a function could change who `other` is
                let functions = std::mem::take(&mut self.functions);
                let x = self.num(1);
                self.functions = functions;
                self.line(format!("if other {{ other.n0 += {x}\nif other.flag {{ friends.remove(other) }}\n}}"))
            }
            31 => {
                let t = self.time();
                self.line(format!("pause.start({t})"))
            }
            32 => {
                let (x, t) = (self.num(1), self.time());
                self.line(format!("life.pace.add(\"{}\", {x}, {t})", self.next % 3))
            }
            33 => {
                let w = self.r.pick(&[
                    "clock.restart()",
                    "clock.clear()",
                    "say(\"hello\")",
                    "cue(\"ding\")",
                    "friends.clear()",
                ]);
                self.line(w)
            }
            34 => {
                let v = self.vec(1);
                self.line(format!("body.velocity = {v} * 1m/s"))
            }
            35 => {
                let (t, x) = (self.r.below(2), self.num(1));
                self.line(format!("start t{t}(other, {x})"))
            }
            36 => {
                let w = self.r.pick(&["stop t0", "stop t1", "stop stroll", "start life.regrow()"]);
                // t0 is also the name of a number
                self.line(w)
            }
            37 if self.place == Where::Task => {
                let w = self.r.pick(&["life.glow.hold()", "life.pace.hold(\"h\", 1.5)"]);
                self.line(w)
            }
            38 if self.place == Where::Task && self.may_wait => {
                let (v, t) = (self.vec(1), self.time());
                self.line(format!("wait body.slide(({v}).normalized() * 0.7m, {t})"));
                self.waits += 1;
                self.here.clear();
                self.things.clear()
            }
            _ if self.place == Where::Task && self.may_wait => {
                let t = self.time();
                self.line(format!("wait {t}"));
                self.waits += 1;
                self.here.clear();
                self.things.clear()
            }
            _ => {
                let x = self.num(2);
                self.line(format!("body.place.x += lerp(0, {x}, 0.01) * 1m"))
            }
        }
    }
}
fn write_game(r: &mut Rng) -> String {
    let mut out = String::from(
        "part Life {
tuning { most = 9 }
hp = most
glow: Flag
pace: Boost
function hurt(by: number) {
hp -= by
if hp < 0 and all(Life).count > 6 { destroy self }
if hp < 0 { hp = most }
}
task regrow() {
glow.hold()
while hp < most {
hp += 1
wait 0.1s
}
}
}
part Thing {
on = true
worth = 1.5
way: Direction
who: Ant?
function gain(by: number) {
worth += by
way.x = worth
if worth > 50 { worth = 0 }
return worth
}
}
",
    );

    for kind in 0..3 {
        let friend = KINDS[(kind + 1) % 3];
        out += &format!(
            "object {} {{\ntuning {{ t0 = {:?} }}\nbody: Body(radius: {:?}m)\nlife: Life(most: {})\nspend = 0\nn0 = 0\nn1 = 1\nn2 = 2.5\nv: Direction\nflag = false\nclock: Stopwatch\npause: Countdown\nother: {friend}?\nxs: list of number\nspots: list of Place\nfriends: list of {friend}\nthings: list of Thing\n",
            KINDS[kind],
            r.below(50) as f32 / 8.0,
            (1 + r.below(8)) as f32 / 10.0,
            3 + r.below(5)
        );
        let mut a = Author {
            r,
            kind,
            place: Where::Function,
            out: vec![],
            numbers: vec!["x".into()],
            here: vec![],
            things: vec![],
            next: 0,
            left: 4,
            loops: 0,
            may_wait: false,
            waits: 0,
            functions: 0,
        };
        for f in 0..2 {
            (a.functions, a.left) = (f, 4);
            a.line(format!("function f{f}(x: number) {{"));
            a.block(1);
            a.out.pop();
            let x = a.num(1);
            a.line(format!("return {x}\n}}"))
        }
        a.functions = 2;
        for t in 0..2 {
            (a.place, a.left, a.may_wait, a.here) = (Where::Task, 9, true, vec![]);
            a.line(format!("task t{t}x(who: {friend}?, x: number) {{"));
            let needs = a.r.one_in(2);
            if needs {
                a.line("needs who\nwho.life.glow.hold()")
            }
            a.block(2);
            a.out.pop();
            if needs {
                a.line("wait 0.05s\nwho.n0 += x\nwho.life.hurt(1)")
            }
            a.here.clear();
            a.block(2)
        }
        a.line("task stroll(x: number) {\nfor each i in 1 to 3 {\nwait body.slide(vec(x, 0, i).normalized() * 0.5m, 0.1s)\n}\n}");
        a.numbers.clear();
        (a.may_wait, a.here) = (false, vec![]);
        for (event, item) in
            [("update".into(), None), (format!("touch(who: {friend})"), Some(("who".to_string(), (kind + 1) % 3)))]
        {
            (a.place, a.left) = (if item.is_some() { Where::Touch } else { Where::Update }, 10);
            a.here = item.into_iter().collect();
            // so that every single turn can be seen from outside
            a.line(format!("on {event} {{\nif spend > 0 {{ for each turn in 1 to spend {{ }} }}\ncue(\"a turn\")\nif xs.count < 1 {{ xs.add(2) }}\nif spots.count < 1 {{ spots.add(body.place) }}\nif things.count < 1 {{ things.add(Thing()) }}"));
            a.block(2);
            a.out.pop();
            a.block(2)
        }
        out += &a
            .out
            .join("\n")
            .replace("start t0(", "start t0x(")
            .replace("start t1(", "start t1x(")
            .replace("stop t0", "stop t0x")
            .replace("stop t1", "stop t1x");
        out += "\n}\n"
    }
    out
}

#[test]
fn busy_games_go_the_same_way_as_in_the_simple_model() {
    let number = |name: &str, usual: u64| std::env::var(name).ok().and_then(|n| n.parse().ok()).unwrap_or(usual);
    let (from, games) = (number("FROM", 0), number("GAMES", 25));
    let (mut ticks, mut turns, mut made, mut gone, mut tasks, mut said, mut refused, mut long, mut all_long) =
        (0, 0, 0, 0, 0, 0, 0, 0, 0);
    let (mut by_row, mut looked_up, mut at_once, mut asked, mut went_over) = (0, 0, 0, 0, 0);
    for seed in from..from + games {
        let mut r = Rng((seed + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let mut near = Rng((seed + 1).wrapping_mul(0xd1b5_4a32_d192_ed03));
        let src = write_game(&mut r);
        let mut program = match check(&src) {
            Ok(p) => p,
            Err(e) => {
                refused += 1;
                if std::env::var("SHOW").is_ok() {
                    println!(
                        "game {seed}, line {}: {}\n    {}",
                        e.at.line,
                        e.message,
                        src.lines().nth(e.at.line as usize - 1).unwrap()
                    )
                }
                continue;
            }
        };
        let speed = [Speed::Play, Speed::Check, Speed::Edit, Speed::Check][seed as usize % 4];
        // sometimes only one of the two takes the shortcuts, so that every way is held against every other
        let (in_model, shortcuts) = (seed % 5 != 0, seed % 7 != 0);
        // there are only a few of each kind, so only a few are asked at once
        let many = [4, 0, 2, 3, 8, 5][seed as usize % 6];
        if in_model {
            for l in shortcuts::take(&mut program, many) {
                match l.by_row {
                    Some(Ok(n)) => by_row += n,
                    Some(Err(_)) => looked_up += 1,
                    None => {}
                }
                at_once += l.at_once.is_ok() as usize
            }
        }
        // and a few are played as if the compiler knew nothing about any function
        let facts = seed % 6 != 4;
        let world = World::new(&src, Options { speed, shortcuts, many: Some(many), facts, ..Default::default() })
            .unwrap_or_else(|e| panic!("{}", e.message));
        let mut g = Pair { model: Model::new(program, 60), world };
        g.model.careful = !facts;
        for i in 0..7 {
            let kind = KINDS[i % 3];
            g.model.spawn(kind, "S");
            g.world.spawn(kind, "S", 0).unwrap();
        }
        for t in 0..90 {
            let all = g.all();
            match r.below(12) {
                0 if all.len() > 3 => {
                    let (a, b) = r.pick(&all);
                    g.model.despawn(a);
                    assert!(g.world.despawn(b))
                }
                1 if all.len() < 14 => {
                    let kind = r.pick(&KINDS);
                    g.model.spawn(kind, "N");
                    g.world.spawn(kind, "N", 0).unwrap();
                }
                2..4 => {
                    let ((a, b), (to, to2)) = (r.pick(&all), r.pick(&all));
                    let kind = |id| g.model.objects().iter().find(|o| o.id == id).unwrap().kind;
                    if kind(to) == (kind(a) + 1) % 3 {
                        let c = g.model.column(kind(a), "other");
                        g.model.obj_mut(a).cells[c] = Cell::Link(to);
                        assert!(g.world.set(b, "other", Value::Link(to2)))
                    }
                }
                4 => {
                    let (a, b) = r.pick(&all);
                    let v = r.below(80) as f32 / 16.0;
                    let kind = g.model.objects().iter().find(|o| o.id == a).unwrap().kind;
                    let c = g.model.column(kind, "body.place.x");
                    g.model.obj_mut(a).cells[c] = Cell::Num(v);
                    assert!(g.world.set(b, "body.place.x", Value::Num(v)))
                }
                _ => {}
            }
            // some have few turns left, and sometimes three use up so many that the whole tick has few
            let all = g.all();
            let few = near.one_in(4);
            let greedy = if few && near.one_in(2) { 3 } else { 0 };
            for (i, (a, b)) in all.into_iter().enumerate() {
                let spend = match few && (i <= greedy || near.one_in(3)) {
                    true if i < greedy => TURNS as f32,
                    true => (TURNS - near.below(300) as i64) as f32,
                    false => 0.0,
                };
                let kind = g.model.objects().iter().find(|o| o.id == a).unwrap().kind;
                let c = g.model.column(kind, "spend");
                g.model.obj_mut(a).cells[c] = Cell::Num(spend);
                assert!(g.world.set(b, "spend", Value::Num(spend)))
            }
            // a game that is compiled for editing is edited: other comments and spaces, with every line where it was. It
            // stays the same program, so the tasks that are running go over into the new code, and nobody notices
            if speed == Speed::Edit && t % 11 == 5 {
                let new: String = src.lines().map(|l| format!("  {l}  // {t}\n")).collect();
                g.world.reload(&new).unwrap_or_else(|e| panic!("{}", e.message));
                assert_eq!(g.world.kept().versions, 1);
                went_over += g.world.live_tasks()
            }
            g.model.tick();
            assert!(g.world.tick(&[]));
            ticks += 1;
            turns += g.model.objects().len();
            tasks += g.model.live_tasks();
            said += g.model.messages.iter().filter(|m| m.contains(" stopped at line ")).count();
            long += g.model.messages.iter().filter(|m| m.contains("This ran too long")).count();
            all_long += g.model.messages.iter().filter(|m| m.contains("together ran too long")).count();
            made += g.model.events().iter().filter(|e| matches!(e, Event::Made(_))).count();
            gone += g.model.events().iter().filter(|e| matches!(e, Event::Gone(_))).count();
            if let Err(e) = g.compare() {
                let file = std::env::temp_dir().join("juke-busy.jk");
                let _ = std::fs::write(&file, &src);
                panic!("game {seed}, tick {t}, written to {}: {e}", file.display())
            }
        }
        asked += g.model.sifted.get();
    }
    println!(
        "{ticks} ticks, {turns} turns, {made} made, {gone} destroyed, {tasks} turns of tasks, {said} errors, {long} steps and {all_long} more ran too long, {refused} games refused. {by_row} places read by row, and {looked_up} loops look everybody up. {at_once} loops ask many at once, and {asked} were asked before their turn. {went_over} tasks went over into code with other comments"
    );
    assert!(refused * 5 <= games, "{refused} of {games} were not right");
    assert!(games < 25 || long > 100 && all_long > 100, "{long} and {all_long}");
    assert!(games < 25 || by_row > 20 && looked_up > 0, "{by_row} and {looked_up}");
    assert!(games < 25 || went_over > 5, "{went_over}");
}
