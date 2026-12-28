//! Comments, blank lines and spaces can change wherever they can be, and it stays the same program (compiler/identity.md). Then
//! a running game goes on as if nothing had been, and every message names the line as it is now.
use juke::{Input, Link, Options, Speed, Value, World, c, check::check, identity, ir::Program, syntax::parse};
use std::collections::BTreeSet;

const GEMS: &str = include_str!("../examples/gems/gems.jk");
const PLAYER: &str = include_str!("../examples/player.jk");
const REPLAY: &str = include_str!("replay.jk");
const PAINTER: &str = include_str!("../benchmarks/sprites/painter.jk");
/// Some that a person has written, and those in tests/identity.txt, which have everything that the language has.
fn programs() -> Vec<String> {
    let mut all: Vec<String> = [GEMS, PLAYER, REPLAY, PAINTER, HENS].map(String::from).into();
    let mut goes_on = false;
    for line in include_str!("identity.txt").lines() {
        let code = line.strip_prefix('>').map(|l| l.strip_prefix(' ').unwrap_or(l).to_string() + "\n");
        match (code, goes_on) {
            (Some(code), true) => *all.last_mut().unwrap() += &code,
            (Some(code), false) => all.push(code),
            _ => {}
        }
        goes_on = line.starts_with('>')
    }
    all
}
struct Rng(u64);
impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % n
    }
    fn pick<T: Copy>(&mut self, all: &[T]) -> T {
        all[self.below(all.len())]
    }
}

/// What can have a line of its own without saying anything, and what can stand behind a line.
const LINES: [&str; 9] = [
    "",
    "    ",
    "\t",
    "//",
    "// a note",
    "    /// about what comes next",
    "// object Fox { on update { say(\"",
    "        // } } else {",
    "// für Æsop → 5m/s",
];
const ENDS: [&str; 6] = ["", " ", "\t\t", " // a note", "//", " /// \" { ( and"];
/// The same program with something new in between, and in which line everything stands now that was in line 1, 2, 3...
struct Moved {
    src: String,
    now: Vec<u32>,
}
/// `new` says for every line what comes in front of it, and what comes behind its end.
fn moved(src: &str, mut new: impl FnMut(usize) -> (Vec<&'static str>, &'static str)) -> Moved {
    let (mut out, mut now) = (vec![], vec![0]);
    for (i, line) in src.lines().enumerate() {
        let (before, end) = new(i);
        out.extend(before.into_iter().map(String::from));
        out.push(format!("{line}{end}"));
        now.push(out.len() as u32)
    }
    Moved { src: out.join("\n") + "\n", now }
}
/// The same with something new in many places, by chance.
fn moved_anywhere(src: &str, r: &mut Rng, ends: &[&'static str]) -> Moved {
    moved(src, |_| {
        let n = [0, 0, 1, 2][r.below(4)];
        ((0..n).map(|_| r.pick(&LINES)).collect(), r.pick(ends))
    })
}
impl Moved {
    /// This text as it has to be now: every number behind this word is a line.
    fn lines_in(&self, text: &str, word: &str) -> String {
        let mut parts = text.split(word);
        let mut out = parts.next().unwrap().to_string();
        for p in parts {
            let (line, rest) = p.split_at(p.find(|c: char| !c.is_ascii_digit()).unwrap_or(p.len()));
            let now = line.parse::<usize>().map_or(line.into(), |l| self.now[l].to_string());
            out += &format!("{word}{now}{rest}")
        }
        out
    }
}
fn program(src: &str) -> Program {
    check(src).unwrap_or_else(|e| panic!("line {}: {}\n{src}", e.at.line, e.message))
}
fn written(src: &str) -> Vec<u8> {
    identity::bytes(&parse(src).unwrap_or_else(|e| panic!("line {}: {}\n{src}", e.at.line, e.message)))
}

#[test]
fn comments_and_blank_lines_change_nothing() {
    let mut r = Rng(0x9e37_79b9_7f4a_7c15);
    for src in programs() {
        let (bytes, form) = (written(&src), format!("{:?}", program(&src)));
        let look = |m: &Moved| {
            assert!(written(&m.src) == bytes, "this is another program:\n{}", m.src);
            // what the compiler makes of it is the same as well, only that every line is where it is now
            let p = program(&m.src);
            assert!(format!("{p:?}") == m.lines_in(&form, "line: "), "{}", m.src);
            p
        };
        for i in 0..src.lines().count() {
            // in front of every line, and behind every line
            look(&moved(&src, |j| (if i == j { vec![LINES[i % LINES.len()]] } else { vec![] }, "")));
            look(&moved(&src, |j| (vec![], if i == j { ENDS[i % ENDS.len()] } else { "" })));
        }
        for _ in 0..20 {
            // in many places at once. A debugger has to find the way as well
            let m = moved_anywhere(&src, &mut r, &ENDS);
            let (before, now) = (c::write(&program(&src), "game.jk"), c::write(&look(&m), "game.jk"));
            assert_eq!(before.lines().count(), now.lines().count());
            for (a, b) in before.lines().zip(now.lines()) {
                let numbers =
                    |s: &str| -> Vec<String> { s.split(|c: char| !c.is_ascii_digit()).map(String::from).collect() };
                let is_moved = |(a, b): (&String, &String)| {
                    a == b || a.parse::<usize>().is_ok_and(|a| m.now.get(a).is_some_and(|n| n.to_string() == *b))
                };
                let (x, y) = (numbers(a), numbers(b));
                assert!(x.len() == y.len() && x.iter().zip(&y).all(is_moved), "{a}\n{b}");
                let is_place = a.starts_with("#line") && a.ends_with("\"game.jk\"");
                assert!(!is_place || b == m.lines_in(a, "#line "), "{a}\n{b}")
            }
        }
        for end in ["", "\n", "\n\n\n", "\n// the end", "\n    "] {
            assert!(written(&format!("{}{end}", src.trim_end())) == bytes)
        }
    }
}

/// The same program with other spaces, and with line breaks wherever the specification allows them.
fn spread(src: &str, r: &mut Rng) -> String {
    let mut out = String::new();
    let breaks = ["\n", "\n\n", " // so\n", "\r\n", "\n        // and\n    "];
    for line in src.lines() {
        // what is in a text stays as it is, and what comes after `//` is a comment
        let (mut code, mut in_text) = (String::new(), false);
        let mut rest = line.trim_start();
        out += r.pick(&["", "  ", "\t", "            "]);
        while let Some(c) = rest.chars().next() {
            if !in_text && rest.starts_with("//") {
                break;
            }
            let sign = [" + ", " - ", " * ", " / ", " < ", " > ", " <= ", " >= ", " == ", " != "];
            let sign = sign.into_iter().find(|s| rest.starts_with(s));
            let word = [" and ", " or "].into_iter().find(|s| rest.starts_with(s));
            let may = r.below(3) == 0;
            let n = if in_text {
                code.push(c);
                in_text = c != '"';
                c.len_utf8()
            } else if let Some(s) = sign.or(word) {
                // behind a sign, and in front of a word
                let (sign, new) = (s.trim(), r.pick(&breaks));
                code += &match (may, sign.len() > 1 && word.is_some()) {
                    (true, false) => format!(" {sign}{new}"),
                    (true, true) => format!("{new}{sign} "),
                    _ => s.to_string(),
                };
                s.len() - (may && word.is_none()) as usize + (may && word.is_none()) as usize
            } else {
                match c {
                    '"' => (code.push(c), in_text = true).0,
                    '(' | '{' | ',' if may => (code.push(c), code += r.pick(&breaks)).0,
                    ')' | '}' if may => (code += r.pick(&breaks), code.push(c)).0,
                    ' ' => code += r.pick(&[" ", "  ", "\t"]),
                    _ => code.push(c),
                }
                c.len_utf8()
            };
            rest = &rest[n..]
        }
        out += &code;
        out += r.pick(&["\n", "\r\n", " \n", "\n\n"])
    }
    out
}
#[test]
fn spaces_change_nothing() {
    let mut r = Rng(0x2545_f491_4f6c_dd1d);
    let mut seen = BTreeSet::new();
    for src in programs() {
        let bytes = written(&src);
        for _ in 0..60 {
            let new = spread(&src, &mut r);
            assert!(written(&new) == bytes, "this is another program:\n{new}");
            assert_eq!(program(&new).id, identity::hash(&bytes));
            seen.insert(new);
        }
        // on Windows, and without any line that is empty or only for people
        assert!(written(&src.replace('\n', "\r\n")) == bytes);
        let short = src.lines().filter(|l| !l.trim().is_empty() && !l.trim().starts_with("//"));
        assert!(written(&short.collect::<Vec<_>>().join("\n")) == bytes)
    }
    assert!(seen.len() > 300, "{}", seen.len())
}

/// Whatever is wrong before the game runs is found in the line where it is now, and in the same place in it.
#[test]
fn mistakes_are_found_where_they_are_now() {
    let mut r = Rng(0xd1b5_4a32_d192_ed03);
    let mut said = BTreeSet::new();
    for src in programs() {
        let lines: Vec<&str> = src.lines().collect();
        for _ in 0..150 {
            let mut new: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
            let i = r.below(lines.len());
            let words: Vec<&str> = lines[r.below(lines.len())].split(' ').collect();
            match r.below(4) {
                0 => _ = new.remove(i),
                1 => new.insert(i, lines[r.below(lines.len())].into()),
                2 => new[i] = lines[i].replacen(['(', ')', '{', '}', '=', '.', ':'], "", 1),
                _ => new[i] = lines[i].replacen(r.pick(&words), r.pick(&words), 1),
            }
            let new = new.join("\n") + "\n";
            let Err(before) = check(&new) else { continue };
            // with something behind it, the end of a line is in another column. A text without an end takes that in
            for ends in [&[""][..], &["", " ", " // a note"]] {
                let m = moved_anywhere(&new, &mut r, ends);
                let now = check(&m.src).err().expect("it is still wrong");
                assert_eq!(now.message, m.lines_in(&before.message, "line "), "{}", m.src);
                // this one is about the whole file, and names its first line
                let whole = before.message == "there is no object in this file";
                assert!(now.at.line == m.now[before.at.line as usize] || whole, "{}", before.message);
                assert!(ends.len() > 1 || now.at.col == before.at.col, "{}", before.message)
            }
            said.insert(before.message);
        }
    }
    assert!(said.len() > 150, "{} different mistakes", said.len())
}

/// Hens that do something wrong if they are told to. `// here 1` says where that is.
const HENS: &str = "part Nest {
    eggs: list of number
    warm: Boost
    function fill(i: number) { eggs[i] = 1 } // here 1
    task brood(times: number) {
        warm.hold(\"hen\", 2)
        eggs.clear()
        for each i in 1 to times {
            eggs.add(i)
            wait 0.05s
        }
        eggs[times + 1] = 0 // here 2
    }
}
object Hen {
    nest: Nest
    body: Body(radius: 0.5m)
    fox: Fox?
    what = 0
    is_rude = false
    steps = 0
    on update {
        if what == 1 { nest.fill(7) }
        if what == 2 { start nest.brood(3) }
        if what == 3 {
            steps = steps +
                nest.eggs[70] // here 3
        }
        if what == 4 { for each i in 1 to 2000000 { steps += 1 } } // here 4
        if what == 5 { deeper(100) }
        if what == 6 { start doze(2000000s) }
        if what == 7 and fox { start flee(fox) }
        if what == 8 { start doze(0.1s) }
        what = 0
    }
    on touch(other: Hen) {
        if other.is_rude { nest.eggs[9] = 1 } // here 9
    }
    function deeper(n: number) { // here 5
        if n > 0 { deeper(n - 1) }
    }
    task doze(long: time) {
        wait long // here 6
        nest.eggs[88] = 1 // here 8
    }
    task flee(from: Fox) {
        needs from
        let way = vec(1, 0, 0)
        let word = \"boo\"
        let scared = true
        let n = 0
        while n < 3 {
            wait body.slide(way * 0.1m, 0.05s)
            n += 1
        }
        if scared { cue(word) }
        steps += n
        wait 0.1s
        from.seen[n] = 1 // here 7
    }
}
object Fox { seen: list of number }
";
/// The lines in which `// here 1` and so on stand.
fn here(src: &str) -> Vec<u32> {
    (1..=9).map(|n| 1 + src.lines().position(|l| l.contains(&format!("// here {n}"))).expect("here") as u32).collect()
}
struct Farm {
    w: World,
    hens: [Link; 2],
}
impl Farm {
    fn new(src: &str, how: Options) -> Farm {
        let mut w = World::new(src, how).unwrap_or_else(|e| panic!("line {}: {}", e.line, e.message));
        let hens = ["Ada", "Berta"].map(|n| w.spawn("Hen", n, 0).unwrap());
        let fox = w.spawn("Fox", "Fox", 0).unwrap();
        hens.iter().for_each(|h| assert!(w.set(*h, "fox", Value::Link(fox))));
        Farm { w, hens }
    }
    fn edit(&mut self, src: &str) {
        self.w.reload(src).unwrap_or_else(|e| panic!("line {}: {}\n{src}", e.line, e.message))
    }
    fn tell(&mut self, hen: usize, what: usize) {
        assert!(self.w.set(self.hens[hen], "what", Value::Num(what as f32)))
    }
    fn tick(&mut self) {
        assert!(self.w.tick(&[]))
    }
    /// Everything that the world outside gets to know in this tick, apart from the messages.
    fn heard(&mut self) -> String {
        let mut out = format!("{:?} {:?} {:016x}", self.w.moves(), self.w.events(), self.w.hash());
        while let Some(e) = self.w.next_ending() {
            out += &format!(" {e:?}")
        }
        out
    }
    fn said(&mut self) -> Vec<String> {
        std::iter::from_fn(|| self.w.next_message()).map(|m| m.text).collect()
    }
}

/// Mistakes that only happen while the game runs: in an event, in a function, in a part, in a task, in a loop, and in an
/// expression that goes over several lines.
#[test]
fn messages_name_the_lines_as_they_are_now() {
    let mut r = Rng(0xa076_1d64_78bd_642f);
    for speed in [Speed::Edit, Speed::Play] {
        let mut farm = Farm::new(HENS, Options { speed, ..Default::default() });
        let mut src = HENS.to_string();
        for _ in 0..4 {
            let lines = here(&src);
            for (what, line) in (1..).zip(lines) {
                farm.tell(0, what);
                // the last one is about hens that touch each other
                assert!(farm.w.set(farm.hens[0], "is_rude", Value::Bool(what == 9)));
                for (hen, x) in farm.hens.into_iter().zip([0.0, if what == 9 { 0.0 } else { 9.0 }]) {
                    assert!(farm.w.set(hen, "body.place.x", Value::Num(x)))
                }
                let mut said = vec![];
                for _ in 0..30 {
                    farm.tick();
                    said.extend(farm.said());
                    if !said.is_empty() {
                        // a step that has failed has changed nothing, so it would be told again
                        farm.tell(0, 0)
                    }
                }
                let place = format!(" stopped at line {line}: ");
                assert!(said.len() == 1 && said[0].contains(&place), "{what}{place} {said:?}\n{src}")
            }
            src = moved_anywhere(HENS, &mut r, &ENDS).src;
            farm.edit(&src)
        }
    }
}

/// Two farms on which the same happens. The text of one of them changes again and again, and nobody notices.
#[test]
fn running_tasks_go_on_as_if_nothing_had_been() {
    let mut r = Rng(0x5eed_0fa1_17e5);
    for speed in [Speed::Edit, Speed::Play] {
        let [mut quiet, mut busy] = [(); 2].map(|_| Farm::new(HENS, Options { speed, ..Default::default() }));
        let same = |i: usize| Moved { src: HENS.into(), now: (0..i as u32).collect() };
        let mut now = same(200);
        let (mut edits, mut failed) = (0, BTreeSet::new());
        for t in 0..400 {
            if t % 23 == 0 {
                let (hen, what) = (r.below(2), r.pick(&[2, 7, 8]));
                quiet.tell(hen, what);
                busy.tell(hen, what)
            }
            if t % 7 == 3 && edits < if speed == Speed::Edit { 40 } else { 12 } {
                now = if r.below(5) == 0 { same(200) } else { moved_anywhere(HENS, &mut r, &ENDS) };
                busy.edit(&now.src);
                edits += 1;
                // everybody has come along, so nothing of the older code is needed any more
                assert_eq!((busy.w.live_tasks(), busy.w.kept().versions), (quiet.w.live_tasks(), 1), "tick {t}")
            }
            assert_eq!(quiet.w.hash(), busy.w.hash(), "tick {t}, after an edit");
            quiet.tick();
            busy.tick();
            assert_eq!(now.lines_in(&quiet.heard(), " at line "), busy.heard(), "tick {t}");
            // after an edit, whatever still goes wrong is told once more. So one of them can say it more often
            let (said, want) = (busy.said(), quiet.said());
            assert!(want.iter().all(|m| said.contains(&now.lines_in(m, " at line "))), "{want:?} {said:?}");
            let known = |m: &String| here(&now.src).iter().any(|l| m.contains(&format!(" at line {l}: ")));
            assert!(said.iter().all(known), "{said:?}");
            failed.extend(want)
        }
        assert!(failed.len() == 3, "every task has come to its mistake: {failed:?}")
    }
}

/// The same with a whole game, and with edits that change every space.
#[test]
fn a_whole_game_does_not_notice() {
    let mut r = Rng(0x1234_5678_9abc_def1);
    let open = || {
        let mut w = World::new(GEMS, Options::default()).unwrap();
        let game = w.spawn("Game", "Game", 0).unwrap();
        (w, game)
    };
    let [mut quiet, mut busy] = [open(), open()];
    let mut most = 0;
    for t in 0..900 {
        if t % 100 == 50 {
            busy.0.reload(&spread(GEMS, &mut r)).unwrap();
            most = most.max(busy.0.live_tasks())
        }
        let press = r.below(20) == 0;
        for (w, game) in [&mut quiet, &mut busy] {
            let way = [(t / 90 % 3) as f32 - 1.0, (t / 60 % 3) as f32 - 1.0];
            assert!(w.tick(&[Input::new(*game, way[0], way[1], true, press, t % 70 == 0)]));
            assert!(w.next_message().is_none())
        }
        assert_eq!(quiet.0.hash(), busy.0.hash(), "tick {t}")
    }
    assert!(most > 0, "somebody was in the middle of something")
}

/// Everything that a task remembers comes along. A text is somewhere in the compiled code. When that is gone, there is other
/// code in its place, or nothing.
#[test]
fn a_task_keeps_what_it_remembers() {
    let mut r = Rng(0x0123_4567_89ab_cdef);
    let mut farm = Farm::new(HENS, Options::default());
    farm.tell(0, 7);
    farm.tick();
    for _ in 0..5 {
        farm.edit(&moved_anywhere(HENS, &mut r, &ENDS).src);
        assert_eq!((farm.w.live_tasks(), farm.w.kept().versions), (1, 1));
        assert!(farm.w.kept().loaded <= 2, "what it began in is not there any more")
    }
    // other programs, each larger than the last one
    let mut other = HENS.to_string();
    for i in 0..6 {
        let owls = (0..20 * (i + 1)).map(|n| format!("        cue(\"owl {i} {n} is awake\")\n"));
        other += &format!("object Owl{i} {{\n    on update {{\n{}    }}\n}}\n", owls.collect::<String>());
        farm.edit(&other);
        assert_eq!((farm.w.live_tasks(), farm.w.kept().versions), (1, 2))
    }
    let mut cues = vec![];
    for _ in 0..14 {
        farm.tick();
        cues.extend(farm.w.events().iter().filter_map(|e| match e {
            juke::Event::Cue { name, .. } => Some(name.to_string()),
            _ => None,
        }))
    }
    assert_eq!(cues, ["boo"]);
    assert_eq!(farm.w.get(farm.hens[0], "steps"), Some(Value::Num(3.0)))
}

/// A task goes on in the code that it began with if the program has changed. If that program comes back, with whatever
/// comments, the task is in the newest code again.
#[test]
fn only_the_same_program_is_the_same() {
    let other = HENS.replace("n += 1", "n += 2");
    assert_ne!(written(&other), written(HENS));
    let mut r = Rng(0xfeed_beef_cafe_f00d);
    let mut farm = Farm::new(HENS, Options::default());
    farm.tell(0, 7);
    farm.tick();
    farm.edit(&other);
    farm.tell(1, 7);
    farm.tick();
    let versions = |f: &Farm| f.w.kept().versions;
    assert_eq!((farm.w.live_tasks(), versions(&farm)), (2, 2));
    // the younger one comes along, and the older one stays where it is
    for _ in 0..3 {
        farm.edit(&moved_anywhere(&other, &mut r, &ENDS).src);
        assert_eq!((farm.w.live_tasks(), versions(&farm)), (2, 2))
    }
    let back = moved_anywhere(HENS, &mut r, &ENDS).src;
    farm.edit(&back);
    assert_eq!((farm.w.live_tasks(), versions(&farm)), (2, 2));
    let mut said = vec![];
    for _ in 0..40 {
        farm.tick();
        said.extend(farm.said())
    }
    // each of them has counted as the code says that it began with
    let steps = farm.hens.map(|h| farm.w.get(h, "steps"));
    assert_eq!(steps, [Some(Value::Num(3.0)), Some(Value::Num(4.0))]);
    assert_eq!((said.len(), versions(&farm)), (2, 1));
    let place = format!("flee stopped at line {}: There is no item 3 ", here(&back)[6]);
    assert!(said.iter().any(|s| s.starts_with(&place)), "{place} {said:?}")
}

/// Before there were these numbers, lines counted. So in a game that was recorded then, an edit of a comment made another
/// program, and a running task stayed in the older one. With the numbers from then, it is like that again.
#[test]
fn a_game_from_before_goes_by_the_numbers_from_then() {
    let called = Some((|src: &str| identity::hash(src.as_bytes())) as fn(&str) -> u64);
    let mut farm = Farm::new(HENS, Options { called, ..Default::default() });
    farm.tell(0, 7);
    farm.tick();
    let before = farm.w.hash();
    let new = moved(HENS, |i| (if i == 0 { vec!["// a note"] } else { vec![] }, "")).src;
    farm.edit(&new);
    let after = farm.w.hash();
    assert!(after != before && farm.w.kept().versions == 2);
    farm.edit(HENS);
    assert_eq!(farm.w.hash(), before);
    // whoever begins in the new one is called by its number at once
    let mut other = Farm::new(&new, Options { called, ..Default::default() });
    other.tell(0, 7);
    other.tick();
    assert!(![before, after].contains(&other.w.hash()))
}
