//! What a program is called (compiler/identity.md): the same program has the same number everywhere and for ever, and another
//! program has another one. tests/identity.txt has programs with their bytes and their numbers, and these never change.
use juke::identity::{self, VERSION};
use juke::syntax::{At, Ex, Expr, Field, Fun, FunKind, Name, Over, St, Stmt, Thing, Type, parse, worth};
use juke::{Link, Options, Speed, Value, World, c, check, facts, ir, shortcuts};
use std::collections::{BTreeMap, BTreeSet};
use std::process::Command;

const GEMS: &str = include_str!("../examples/gems/gems.jk");
const PLAYER: &str = include_str!("../examples/player.jk");
const REPLAY: &str = include_str!("replay.jk");
const PAINTER: &str = include_str!("../benchmarks/sprites/painter.jk");

fn tree(src: &str) -> Vec<Thing> {
    parse(src).unwrap_or_else(|e| panic!("line {}: {}\n{src}", e.at.line, e.message))
}
fn bytes(src: &str) -> Vec<u8> {
    identity::bytes(&tree(src))
}
fn id(src: &str) -> u64 {
    identity::id(&tree(src))
}
fn program(src: &str) -> ir::Program {
    check::check(src).unwrap_or_else(|e| panic!("line {}: {}\n{src}", e.at.line, e.message))
}

/// The programs in tests/identity.txt, with their bytes and their numbers.
fn known() -> Vec<(String, Vec<u8>, u64)> {
    let mut out = vec![];
    let (mut src, mut all) = (String::new(), vec![]);
    for line in include_str!("identity.txt").lines().filter(|l| !l.starts_with('#') && !l.is_empty()) {
        if let Some(code) = line.strip_prefix('>') {
            src += code.strip_prefix(' ').unwrap_or(code);
            src += "\n"
        } else if let Some(id) = line.strip_prefix("= ") {
            out.push((std::mem::take(&mut src), std::mem::take(&mut all), u64::from_str_radix(id, 16).unwrap()))
        } else {
            // what comes after two spaces is for people
            let hex = line.split("  ").next().unwrap().split(' ');
            all.extend(hex.map(|b| u8::from_str_radix(b, 16).unwrap_or_else(|_| panic!("{line}"))))
        }
    }
    out
}
#[test]
fn the_bytes_and_the_numbers_never_change() {
    let known = known();
    assert!(known.len() >= 4);
    for (src, want, number) in &known {
        let got = bytes(src);
        let at = got.iter().zip(want).position(|(a, b)| a != b).unwrap_or(got.len().min(want.len()));
        assert!(got == *want, "byte {at} is another one: {:02x?}\n{src}", &got[at..got.len().min(at + 16)]);
        assert_eq!(identity::hash(&got), *number, "{src}");
        // the compiler calls the program so, and so does the C that it writes
        let p = program(src);
        assert_eq!(p.id, *number, "{src}");
        assert!(c::write(&p, "game.jk").contains(&format!(", {number:#x}u, kinds")), "{src}")
    }
    // this is what everybody gets who does the same somewhere else
    assert_eq!(identity::hash(b""), 0xcbf2_9ce4_8422_2325);
    assert_eq!(identity::hash(b"a"), 0xaf63_dc4c_8601_ec8c);
    assert_eq!(identity::hash(b"foobar"), 0x8594_4171_f739_67e8)
}

/// Reads the bytes back, as compiler/identity.md describes them. It knows nothing of identity.rs.
struct Reader<'a> {
    rest: &'a [u8],
    /// The lines are behind everything else, so there are none before everything has been read once.
    lines: Vec<u32>,
    next: usize,
    /// Which statements and the like there were.
    seen: BTreeSet<String>,
}
impl Reader<'_> {
    fn byte(&mut self) -> u8 {
        let (one, rest) = self.rest.split_first().expect("more bytes");
        self.rest = rest;
        *one
    }
    fn whole(&mut self) -> u32 {
        [1, 256, 65536, 16777216].map(|by| self.byte() as u32 * by).iter().sum()
    }
    fn text(&mut self) -> Name {
        let n = self.whole() as usize;
        let (text, rest) = self.rest.split_at(n);
        self.rest = rest;
        std::str::from_utf8(text).unwrap().into()
    }
    fn list<T>(&mut self, one: impl Fn(&mut Self) -> T) -> Vec<T> {
        (0..self.whole()).map(|_| one(self)).collect()
    }
    fn yes(&mut self) -> bool {
        match self.byte() {
            0 => false,
            1 => true,
            b => panic!("{b} is neither yes nor no"),
        }
    }
    fn maybe<T>(&mut self, one: impl Fn(&mut Self) -> T) -> Option<T> {
        self.yes().then(|| one(self))
    }
    fn at(&mut self) -> At {
        self.next += 1;
        At { line: self.lines.get(self.next - 1).copied().unwrap_or(0), col: 0 }
    }
    /// One of several, and which of them.
    fn which(&mut self, of: &str) -> u8 {
        let n = self.byte();
        self.seen.insert(format!("{of} {n}"));
        n
    }
    fn thing(&mut self) -> Thing {
        let at = self.at();
        let is_part = match self.which("thing") {
            1 => false,
            2 => true,
            n => panic!("thing {n}"),
        };
        let name = self.text();
        let [tuning, fields] = [(); 2].map(|_| self.list(Self::field));
        Thing { name, is_part, tuning, fields, funs: self.list(Self::fun), at }
    }
    fn field(&mut self) -> Field {
        let at = self.at();
        let (name, ty, value) = (self.text(), self.maybe(Self::ty), self.maybe(Self::expr));
        Field { name, ty, value, given: self.list(Self::given), at }
    }
    fn given(&mut self) -> (Name, Expr) {
        (self.text(), self.expr())
    }
    fn ty(&mut self) -> Type {
        let at = self.at();
        Type { name: self.text(), maybe: self.yes(), list: self.yes(), at }
    }
    fn fun(&mut self) -> Fun {
        let at = self.at();
        let kind = match self.which("function") {
            1 => FunKind::On,
            2 => FunKind::Task,
            3 => FunKind::Function,
            n => panic!("function {n}"),
        };
        let name = self.text();
        let params = self.list(|r| (r.text(), r.ty()));
        Fun { kind, name, params, body: self.list(Self::stmt), at }
    }
    fn sign(&mut self) -> &'static str {
        self.text().to_string().leak()
    }
    fn stmt(&mut self) -> Stmt {
        let at = self.at();
        let kind = match self.which("statement") {
            1 => St::Let(self.text(), self.expr()),
            2 => St::Set(self.expr(), self.sign(), self.expr()),
            3 => St::If(self.expr(), self.list(Self::stmt), self.list(Self::stmt)),
            4 => St::Return(self.maybe(Self::expr)),
            5 => St::Wait(self.expr()),
            6 => St::Start(self.expr()),
            7 => St::Stop(self.expr()),
            8 => St::Needs(self.expr()),
            9 => St::While(self.expr(), self.list(Self::stmt)),
            10 => {
                let name = self.text();
                let over = match self.which("for each") {
                    1 => Over::Count(self.expr(), self.expr()),
                    2 => Over::All(self.ty()),
                    3 => Over::List(self.expr()),
                    n => panic!("for each {n}"),
                };
                St::Each(name, over, self.list(Self::stmt))
            }
            11 => St::Break,
            12 => St::Continue,
            13 => St::Destroy(self.expr()),
            14 => St::Do(self.expr()),
            n => panic!("statement {n}"),
        };
        Stmt { at, kind }
    }
    fn expr(&mut self) -> Expr {
        let at = self.at();
        let kind = match self.which("expression") {
            1 => {
                let v = f32::from_bits(self.whole());
                let unit = match [self.byte() as i8, self.byte() as i8] {
                    [0, 0] => "",
                    [1, 0] => "m",
                    [0, 1] => "s",
                    [1, -1] => "m/s",
                    [1, -2] => "m/s^2",
                    powers => panic!("{powers:?}"),
                };
                Ex::Num(v as f64, unit)
            }
            2 => Ex::Text(self.text()),
            3 => Ex::Name(self.text()),
            4 => Ex::Dot(Box::new(self.expr()), self.text()),
            5 => Ex::Call(Box::new(self.expr()), self.list(Self::expr)),
            6 => Ex::Neg(Box::new(self.expr())),
            7 => Ex::Not(Box::new(self.expr())),
            8 => Ex::Bin(self.sign(), Box::new(self.expr()), Box::new(self.expr())),
            9 => Ex::Make(self.text(), self.list(Self::given), self.maybe(Self::expr).map(Box::new)),
            10 => Ex::At(Box::new(self.expr()), Box::new(self.expr())),
            11 => Ex::New(self.text(), self.list(Self::given)),
            n => panic!("expression {n}"),
        };
        Expr { at, kind }
    }
}
fn read(bytes: &[u8]) -> (Vec<Thing>, BTreeSet<String>) {
    let start = |lines| {
        let mut r = Reader { rest: bytes, lines, next: 0, seen: BTreeSet::new() };
        assert_eq!([(); 4].map(|_| r.byte()), *b"juke");
        assert_eq!(r.whole(), VERSION);
        r
    };
    let mut r = start(vec![]);
    r.list(Reader::thing);
    let lines = (0..r.next).map(|_| r.whole()).collect();
    assert!(r.rest.is_empty(), "nothing comes after the lines");
    let mut r = start(lines);
    (r.list(Reader::thing), r.seen)
}
/// A tree as Rust prints it, without the two things that the bytes leave out: columns, and how a number is spelled.
fn printed(tree: &[Thing]) -> String {
    let text = format!("{tree:?}");
    let mut parts = text.split("col: ");
    let mut out = parts.next().unwrap().to_string();
    parts.for_each(|p| out += p.trim_start_matches(|c: char| c.is_ascii_digit()));
    let mut parts = out.split("Num(");
    let mut out = parts.next().unwrap().to_string();
    for p in parts {
        let (number, rest) = p.split_once(')').unwrap();
        let (v, unit) = number.split_once(", ").unwrap();
        out += &format!("{:?}{rest}", worth(v.parse().unwrap(), unit.trim_matches('"')))
    }
    out
}
/// Everything that a tree says is in the bytes, or it would be missing when they are read back. So two programs that differ
/// in anything that counts have different bytes. Whoever adds something to the tree and leaves it out ends up here.
#[test]
fn everything_can_be_read_back() {
    let mut all = BTreeSet::new();
    let known = known();
    for src in known.iter().map(|k| &*k.0).chain([GEMS, PLAYER, REPLAY, PAINTER]) {
        let tree = tree(src);
        let bytes = identity::bytes(&tree);
        let (back, seen) = read(&bytes);
        assert_eq!(printed(&back), printed(&tree));
        assert_eq!(identity::bytes(&back), bytes);
        all.extend(seen)
    }
    // and there is everything in these programs
    let want = [("expression", 11), ("for each", 3), ("function", 3), ("statement", 14), ("thing", 2)];
    let want: BTreeSet<String> = want.iter().flat_map(|(of, n)| (1..=*n).map(move |i| format!("{of} {i}"))).collect();
    assert_eq!(all, want)
}

/// Whatever stands next to each other cannot run into each other. A `;` stands for a new line here.
#[test]
fn it_is_certain_where_everything_ends() {
    for (a, b) in [
        // the same letters, divided in another way
        ("object ab { c = 1 }", "object a { bc = 1 }"),
        ("object A { on update { f(ab, c) } }", "object A { on update { f(a, bc) } }"),
        ("object A { on update { let a = B(ab: 1, c: 2) } }", "object A { on update { let a = B(a: 1, bc: 2) } }"),
        ("object A { on update { say(\"ab\", \"c\") } }", "object A { on update { say(\"a\", \"bc\") } }"),
        ("object A { on update { x.ab.c = 1 } }", "object A { on update { x.a.bc = 1 } }"),
        // the same statements, in other places
        (
            "object A { on update { if x { a(); b() } else { c() } } }",
            "object A { on update { if x { a() } else { b(); c() } } }",
        ),
        ("object A { on update { while x { a() }; b() } }", "object A { on update { while x { a(); b() } } }"),
        ("object A { on a() { }; on b() { } }", "object A { on a() { } }; object B { on b() { } }"),
        // the same values, in other brackets
        ("object A { on update { a(b(1, 2), 3) } }", "object A { on update { a(b(1), 2, 3) } }"),
        ("object A { on update { a((1 - 2) - 3) } }", "object A { on update { a(1 - (2 - 3)) } }"),
        // nothing, and something that looks like it
        ("object A { on update { return } }", "object A { on update { return none } }"),
        ("object A { a: B }", "object A { a: B? }"),
        ("object A { a: list of B }", "object A { a: B }"),
        ("object A { a: B }", "object A { a: B = 0 }"),
        ("object A { tuning { a = 1 } }", "object A { a = 1 }"),
    ] {
        let [a, b] = [a, b].map(|s| tree(&s.replace(';', "\n")));
        assert_ne!(identity::bytes(&a), identity::bytes(&b));
        assert_ne!(identity::id(&a), identity::id(&b))
    }
}

const HEN: &str = "part Health {
    tuning { max = 100 }
    left = 100
    function hurt(by: number) {
        left = max(left - by, 0)
    }
}
object Fox {
    body: Body
}
object Hen {
    tuning { pace = 2m/s
        rest = 250ms }
    life: Health(max: 60)
    foe: Fox?
    eggs = 0
    body: Body
    on update {
        let gap = rest * 2
        let spare = 3m
        if foe and gap > 1s { life.hurt(1.0 + eggs * 2) }
        eggs += 1
    }
    on touch(fox: Fox) { say(\"help\") }
    function best() { return eggs }
    function meet(who: Fox?) { eggs -= 1 }
}
";
/// What makes another program of it, and what does not.
#[test]
fn what_counts_and_what_does_not() {
    let changed = |from: &str, to: &str| {
        assert!(HEN.contains(from), "{from}");
        let new = HEN.replace(from, to);
        program(&new);
        new
    };
    for (from, to) in [
        // how it looks
        ("eggs = 0\n", "eggs = 0 // so far\n"),
        ("eggs += 1", "eggs+=1"),
        ("    let gap", "\t\tlet   gap"),
        ("(by: number)", "( by : number , )"),
        ("life.hurt(1.0 + eggs * 2)", "life.hurt((1.0 + (eggs * 2)))"),
        ("tuning { max = 100 }", "tuning { max = (100) }"),
        // how a number is spelled
        ("eggs += 1", "eggs += 1.000"),
        ("rest = 250ms", "rest = 0.25s"),
    ] {
        assert_eq!(id(&changed(from, to)), id(HEN), "{to}")
    }
    let windows = HEN.replace('\n', "\r\n");
    assert_eq!(id(&windows), id(HEN));
    assert_eq!(program(&windows).id, id(HEN));
    let mut seen = BTreeMap::from([(id(HEN), "nothing changed")]);
    for (from, to) in [
        // names, whoever knows them
        ("Health", "Vigor"),
        ("eggs", "count"),
        ("gap", "gap2"),
        ("(by: number) {\n        left = max(left - by", "(some: number) {\n        left = max(left - some"),
        ("function best()", "function worst()"),
        // values, types, texts and signs
        ("eggs = 0", "eggs = 1"),
        ("eggs = 0", "eggs = -0"),
        ("rest = 250ms", "rest = 251ms"),
        ("(max: 60)", "(max: 61)"),
        ("foe: Fox?", "foe: Hen?"),
        ("who: Fox?", "who: Fox"),
        ("spare = 3m", "spare = 3s"),
        ("spare = 3m", "spare = 3m/s"),
        ("say(\"help\")", "say(\"help!\")"),
        ("say(\"help\")", "cue(\"help\")"),
        ("eggs += 1", "eggs -= 1"),
        ("gap > 1s", "gap >= 1s"),
        ("foe and gap", "foe or gap"),
        // the same result, said in another way
        ("eggs += 1", "eggs = eggs + 1"),
        // orders that make no difference to this game
        ("foe: Fox?\n    eggs = 0", "eggs = 0\n    foe: Fox?"),
        ("tuning { pace = 2m/s\n        rest = 250ms }", "tuning { rest = 250ms\n        pace = 2m/s }"),
        // something that nobody uses
        ("function best()", "function least() { return 0 }\n    function best()"),
        // the line
        ("eggs = 0\n", "eggs = 0\n\n"),
        ("object Hen {\n", "object Hen {\n    // a hen\n"),
    ] {
        let new = changed(from, to);
        if let Some(other) = seen.insert(id(&new), to) {
            panic!("{to:?} and {other:?} are called the same")
        }
    }
    // two objects have changed places
    let (health, rest) = HEN.split_once("object Fox").unwrap();
    let (fox, hen) = rest.split_once("object Hen").unwrap();
    let new = format!("{health}object Hen{hen}object Fox{fox}");
    program(&new);
    assert!(!seen.contains_key(&id(&new)));
    // whether only the lines have changed can be seen from the bytes: they come last
    let (a, b) = (bytes(HEN), bytes(&changed("eggs = 0\n", "eggs = 0\n\n")));
    let lines = read(&a).0.iter().map(|t| printed(std::slice::from_ref(t)).matches("line: ").count()).sum::<usize>();
    let (end, all) = (a.len() - 4 * lines, a.len());
    assert!(a[..end] == b[..end] && a[end..] != b[end..] && b.len() == all)
}

struct Rng(u64);
impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % n
    }
}
/// The words, numbers, texts and signs of a program, and what is between them.
fn words(src: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let (mut text, mut comment, mut last) = (false, false, ' ');
    for c in src.chars() {
        let is = |c: char| c.is_ascii_alphanumeric() || c == '_';
        let is_sign = c == '=' && "=!<>+-*/".contains(last);
        let goes_on = text || comment && c != '\n' || is(c) && is(last) || c == '/' && last == '/' || is_sign;
        if c == '"' && !comment {
            text = !text
        }
        comment = goes_on && !text && (comment || c == '/' && last == '/');
        if goes_on {
            out.last_mut().unwrap().push(c)
        } else {
            out.push(c.into())
        }
        last = c
    }
    assert_eq!(out.concat(), src);
    out
}
/// Before there were these numbers, a program was called by what the compiler prints about its own form: every value, every
/// line, and every fact that it has found out. Whatever made a difference to that makes one now, or something would have
/// got lost that decides how a game goes, where a step stops, or what a message says.
///
/// Programs are changed in one place, by chance, and whoever still compiles is looked at.
#[test]
fn nothing_that_counted_before_is_lost() {
    let as_before = |p: &ir::Program| {
        // every field has a name in here, so that a new one is not forgotten
        let ir::Program { kinds, funs, texts, rows, vectors, names_parts, at_once: _, id: _ } = p;
        format!("{:?}", (kinds, funs, texts, rows, vectors, names_parts))
    };
    let mut r = Rng(0x2545_f491_4f6c_dd1d);
    let (mut programs, mut forms) = (0, BTreeSet::new());
    let mut called: BTreeMap<u64, String> = BTreeMap::new();
    let mut look = |src: &str| {
        let Ok(p) = check::check(src) else { return };
        programs += 1;
        let form = as_before(&p);
        forms.insert(identity::hash(form.as_bytes()));
        let other = called.entry(p.id).or_insert_with(|| form.clone());
        assert!(*other == form, "this is called the same as a program with another form:\n{src}")
    };
    let known = known();
    for src in [HEN, GEMS, PLAYER, REPLAY, PAINTER].into_iter().chain(known.iter().map(|k| &*k.0)) {
        look(src);
        let words = words(src);
        let real: Vec<usize> = (0..words.len()).filter(|i| !words[*i].trim().is_empty()).collect();
        let lines: Vec<&str> = src.lines().collect();
        for _ in 0..1500 {
            let mut new = words.clone();
            for _ in 0..1 + r.below(2) {
                let a = real[r.below(real.len())];
                let word = &words[a];
                let signs: [&[&str]; 4] = [
                    &["+", "-", "*", "/"],
                    &["<", ">", "<=", ">=", "==", "!="],
                    &["and", "or"],
                    &["=", "+=", "-=", "*=", "/="],
                ];
                new[a] = if let Some(all) = signs.iter().find(|all| all.contains(&&**word)) {
                    all[r.below(all.len())].into()
                } else if word.starts_with(|c: char| c.is_ascii_digit()) {
                    format!("{}{}", r.below(9), word.trim_start_matches(|c: char| c.is_ascii_digit()))
                } else if r.below(3) == 0 {
                    // any other word of the same program, in the place of this one, or none at all
                    ["", &*words[real[r.below(real.len())]]][r.below(2)].into()
                } else {
                    // another line
                    word.clone() + ["", "\n", "\n\n"][r.below(3)]
                }
            }
            look(&new.concat());
            // a line goes, comes twice, or stands somewhere else
            let mut new = lines.clone();
            let line = new.remove(r.below(lines.len()));
            for _ in 0..r.below(3) {
                new.insert(r.below(lines.len()), line)
            }
            look(&new.join("\n"))
        }
    }
    println!("{programs} programs, {} forms, {} numbers", forms.len(), called.len());
    assert!(forms.len() > 2000 && called.len() >= forms.len())
}

#[test]
fn every_float_has_one_way_to_be_written_down() {
    for (v, want) in [
        (1.0, [0x00, 0x00, 0x80, 0x3f]),
        (0.1, [0xcd, 0xcc, 0xcc, 0x3d]),
        (0.0, [0, 0, 0, 0]),
        (-0.0, [0, 0, 0, 0x80]),
        (f32::INFINITY, [0x00, 0x00, 0x80, 0x7f]),
        (f32::NEG_INFINITY, [0x00, 0x00, 0x80, 0xff]),
        (f32::from_bits(1), [1, 0, 0, 0]),
        (f32::MAX, [0xff, 0xff, 0x7f, 0x7f]),
    ] {
        assert_eq!(identity::number(v), want, "{v}")
    }
    // every way to say that something is not a number means the same
    for bits in [0x7fc0_0000, 0xffc0_0000, 0x7f80_0001, 0xff80_0001, 0x7fff_ffff, 0xffff_ffff, 0x7fa5_a5a5] {
        assert!(f32::from_bits(bits).is_nan());
        assert_eq!(identity::number(f32::from_bits(bits)), [0, 0, 0xc0, 0x7f], "{bits:x}")
    }
    // a number that is too large for a float is infinite, wherever it is written
    let large = |zeros| format!("object A {{ n = 0\non update {{ n = 1{} }} }}", "0".repeat(zeros));
    assert_eq!(id(&large(39)), id(&large(60)));
    assert_ne!(id(&large(38)), id(&large(39)));
    // two ways to write down a time that are the same float, and two that are not
    assert_eq!(worth(100.0, "ms"), worth(0.1, "s"));
    assert_ne!(id("object A { t = 100ms }"), id("object A { t = 100.00001ms }"));
}

/// How wide a machine's own numbers are, and in which order it keeps their bytes, is nowhere in it. The compiler does have
/// one number that depends on that: `ANY`, which stands for a kind as a whole. It used to be in the text that a program was
/// called by, so a machine with 32 bits would have called the same program something else.
#[test]
fn no_machine_can_be_seen_in_it() {
    let src = "object Wolf { near = 0\non update { for each w in all(Wolf) { near += 1 } } }";
    let mut p = program(src);
    let printed = |p: &ir::Program| format!("{:?}", p.funs);
    let as_32_bits = |c: &ir::Columns| {
        c.iter().map(|(k, c)| (*k, if *c == ir::ANY { u32::MAX as usize } else { *c })).collect::<ir::Columns>()
    };
    let (here, number) = (printed(&p), p.id);
    assert!(here.contains(&usize::MAX.to_string()), "it is among the facts");
    for f in &mut p.funs {
        (f.facts.uses, f.facts.reaches) = (as_32_bits(&f.facts.uses), as_32_bits(&f.facts.reaches))
    }
    if usize::BITS > 32 {
        assert_ne!(printed(&p), here, "so this text is another one there")
    }
    assert_eq!((p.id, identity::id(&tree(src))), (number, number), "and the number is not");
    // in the compiled code, it is -1
    let task =
        "object Wolf { on update { start look() }\ntask look() { for each w in all(Wolf) { w.near += 1 } }\nnear = 0 }";
    assert!(c::write(&program(task), "").contains("0, -1, "), "a task that uses a kind as a whole");

    // every count is four bytes, the lowest first. What does not fit is refused, and never cut off
    for (n, want) in [(0, [0; 4]), (1, [1, 0, 0, 0]), (0x0102_0304, [4, 3, 2, 1]), (u32::MAX as usize, [255; 4])] {
        assert_eq!(identity::count(n), want)
    }
    if usize::BITS > 32 {
        for n in [u32::MAX as usize + 1, usize::MAX] {
            assert!(std::panic::catch_unwind(|| identity::count(n)).is_err(), "{n}")
        }
    }
    // the bytes begin with this, wherever they are made
    assert_eq!(bytes("")[..], [b'j', b'u', b'k', b'e', VERSION as u8, 0, 0, 0, 0, 0, 0, 0])
}

/// The number is about the program, and not about what the compiler makes of it.
#[test]
fn whatever_the_compiler_does_it_is_the_same_program() {
    // everybody has the turn of the last one at once
    for src in [HEN, GEMS, PLAYER, REPLAY, PAINTER, "object Spark { x = 0\non update { x += 1 } }"] {
        let number = id(src);
        let in_c = |p: &ir::Program| c::write(p, "game.jk").contains(&format!(", {number:#x}u, kinds"));
        for (many, guards) in [(0, false), (4, true), (shortcuts::MANY, true), (64, false)] {
            let mut p = program(src);
            shortcuts::take_some(&mut p, many, guards);
            assert!(p.id == number && in_c(&p))
        }
        let mut p = program(src);
        facts::forget(&mut p);
        assert!(p.id == number && in_c(&p));
        // even if the form is another one altogether
        for f in &mut p.funs {
            f.locals.iter_mut().for_each(|l| l.0 = "renamed".into());
            f.line += 7;
            f.shown = "something".into()
        }
        p.vectors.clear();
        assert!(p.id == number && in_c(&p));
        // the name of the file is not in it
        assert!(c::write(&program(src), "somewhere/else.jk").contains(&format!(", {number:#x}u, kinds")));
    }
    // and a world has the same hash, however its code was compiled
    let hash = |how: Options| {
        let mut w = World::new(HEN, how).unwrap_or_else(|e| panic!("{}", e.message));
        let hen = w.spawn("Hen", "Berta", 0).unwrap();
        assert!((0..5).all(|_| w.tick(&[])));
        assert_eq!(w.get(hen, "eggs"), Some(Value::Num(5.0)));
        w.hash()
    };
    let first = hash(Options::default());
    let file = "another.jk".to_string();
    for how in [
        Options { speed: Speed::Play, ..Default::default() },
        Options { speed: Speed::Check, ..Default::default() },
        Options { shortcuts: false, ..Default::default() },
        Options { facts: false, ..Default::default() },
        Options { file, ..Default::default() },
    ] {
        assert_eq!(hash(how), first)
    }
}

/// Other programs that run at the same time or later, in another folder, with the file under another name.
#[test]
fn another_process_calls_it_the_same() {
    let folder = std::env::temp_dir().join(format!("identity-{}", std::process::id()));
    std::fs::create_dir_all(folder.join("deeper")).unwrap();
    for (src, name) in [(GEMS, "deeper/gems.jk"), (HEN, "hen and fox.jk"), (REPLAY, "a.txt")] {
        std::fs::write(folder.join(name), src).unwrap();
        let ask = |from: &std::path::Path, file: &str| {
            let out = Command::new(env!("CARGO_BIN_EXE_juke")).args(["c", file]).current_dir(from).output().unwrap();
            let c = String::from_utf8(out.stdout).unwrap();
            let game = c.lines().find(|l| l.contains("VGame game = ")).unwrap().to_string();
            u64::from_str_radix(game.split_once("0x").unwrap().1.split_once('u').unwrap().0, 16).unwrap()
        };
        let whole = folder.join(name);
        assert_eq!(ask(&folder, name), id(src));
        assert_eq!(ask(&std::env::temp_dir(), whole.to_str().unwrap()), id(src))
    }
    std::fs::remove_dir_all(folder).unwrap()
}

/// Every version of a game keeps its number for as long as a task runs in it.
#[test]
fn tasks_and_edits_go_by_it() {
    let game = |step: &str| {
        format!(
            "object Hen {{\n    eggs = 0\n    order = 0\n    on update {{\n        if order == 1 {{ start lay() }}\n        order = 0\n    }}\n    task lay() {{\n        wait 0.1s\n        eggs += {step}\n    }}\n}}\n"
        )
    };
    let open = |src: &str| {
        let mut w = World::new(src, Options::default()).unwrap_or_else(|e| panic!("{}", e.message));
        let hen = w.spawn("Hen", "Berta", 0).unwrap();
        (w, hen)
    };
    let run = |w: &mut World, n: u32| assert!((0..n).all(|_| w.tick(&[])));
    let begin = |(w, hen): &mut (World, Link)| {
        assert!(w.set(*hen, "order", Value::Num(1.0)));
        run(w, 1);
        assert_eq!(w.live_tasks(), 1)
    };
    let edit = |w: &mut World, src: &str| w.reload(src).unwrap_or_else(|e| panic!("{}", e.message));
    let (one, two) = (game("1"), game("2"));
    let said_better = one.replace("eggs += 1", "eggs += 1.0 // one more");
    assert!(id(&one) == id(&said_better) && id(&one) != id(&two));

    // a comment behind a line is the same program, also for a task that is in the middle of it
    let (mut a, mut b) = (open(&one), open(&said_better));
    begin(&mut a);
    begin(&mut b);
    assert_eq!(a.0.hash(), b.0.hash());
    edit(&mut a.0, &said_better);
    assert_eq!((a.0.kept().versions, b.0.kept().versions), (2, 1), "the task goes on in the older code");
    for _ in 0..12 {
        assert_eq!(a.0.hash(), b.0.hash());
        run(&mut a.0, 1);
        run(&mut b.0, 1)
    }
    assert_eq!((a.0.live_tasks(), a.0.kept().versions), (0, 1));

    // another program is not, until the last task has left it
    let (mut a, mut b) = (open(&one), open(&two));
    begin(&mut a);
    begin(&mut b);
    let before = a.0.hash();
    edit(&mut a.0, &two);
    assert!(a.0.hash() != before && a.0.hash() != b.0.hash(), "the newest code is the same, and the task's is not");
    // there and back is as if nothing had been
    edit(&mut a.0, &one);
    assert_eq!(a.0.hash(), before);
    edit(&mut a.0, &two);
    run(&mut a.0, 12);
    run(&mut b.0, 12);
    assert_eq!((a.0.live_tasks(), b.0.live_tasks()), (0, 0));
    assert_eq!((a.0.get(a.1, "eggs"), b.0.get(b.1, "eggs")), (Some(Value::Num(1.0)), Some(Value::Num(2.0))));
    assert!(a.0.set(a.1, "eggs", Value::Num(2.0)));
    assert_eq!(a.0.hash(), b.0.hash(), "and nothing is left of the older code");
}

/// Some of what the compiler finds out decides where a step stops: which calls count, and which loops go through a copy of
/// their list. All of it follows from the text, so it is not in the number. But then the rules have to stay as they are.
///
/// **If one of these numbers is meant to change, the same program does something else from then on.** Then `VERSION` in
/// compiler/identity.rs has to go up, and every recording has to be made again.
#[test]
fn what_this_version_counts() {
    // whether a step comes to its end with this `n`, and not with one more
    let is_most = |code: &str, most: u32| {
        let fields = "n = 0\nx = 0\nxs: list of number\nbits: list of Bit";
        let mut w = World::new(&format!("part Bit {{ v = 0 }}\nobject A {{\n{fields}\n{code}\n}}"), Options::default())
            .unwrap_or_else(|e| panic!("line {}: {}", e.line, e.message));
        let a = w.spawn("A", "a", 0).unwrap();
        assert!(w.set_numbers_in(a, "xs", &[1.0; 800]) && w.set_numbers_in(a, "bits.v", &[1.0; 800]));
        let mut passes = |n: u32| {
            assert!(w.set(a, "n", Value::Num(n as f32)) && w.tick(&[]));
            w.next_message().is_none()
        };
        passes(most) && !passes(most + 1)
    };
    // a calls b and c, and both of them get back to a: b over c, and c by itself
    let circle = |order: [&str; 3]| {
        let of = |f: &str| match f {
            "a" => "function a(i: number) {\n    if i < 0 { c(i) }\n    if i > 0 { b(i - 1) }\n}",
            "b" => "function b(i: number) { if i > 0 { c(i - 1) } }",
            _ => "function c(i: number) { if i > 0 { a(i - 1) } }",
        };
        format!("{}\non update {{ a(n) }}", order.map(of).join("\n"))
    };
    let calls = "on update { f(n) }\nfunction f(i: number) { if i > 0 {";
    let turns = |each: &str| format!("ys: list of number\non update {{ for each i in 1 to n {{ {each} }} }}");
    for (what, code, want) in [
        ("a function that calls itself", format!("{calls} f(i - 1) }} }}"), 63),
        ("two that call each other", format!("{calls} g(i - 1) }} }}\nfunction g(i: number) {{ f(i) }}"), 31),
        ("a circle", circle(["a", "b", "c"]), 95),
        ("the same circle, written down in another order", circle(["b", "c", "a"]), 63),
        ("a loop that counts", turns("x += 1"), 1_000_000),
        ("a loop for as long as something holds", "on update { x = n\nwhile x > 0 { x -= 1 } }".into(), 1_000_000),
        ("everybody of a kind", turns("for each a in all(A) { x += 1 }"), 500_000),
        ("parts in a list", turns("for each b in bits { x += b.v }"), 1248),
        ("a list that stays as it is", turns("for each v in xs { x += v }"), 1248),
        ("a list next to one that changes", turns("for each v in xs { if v < 0 { ys.add(1) } }"), 1248),
        ("a list that changes", turns("for each v in xs { if v < 0 { xs.add(1) } }"), 1109),
        (
            "a list that a function changes",
            turns("for each v in xs { if v < 0 { f() } }") + "\nfunction f() { xs.add(1) }",
            1109,
        ),
        ("whether something is in a list", turns("if xs.has(2) { x += 1 }"), 9901),
    ] {
        assert!(is_most(&code, want), "{what}: a step stops at another place now. Then `VERSION` has to go up")
    }
}
