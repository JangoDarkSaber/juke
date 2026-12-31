//! What a file keeps to itself. Everything that code can do with something of somebody else is tried here with something private.
//! As long as every name means who it did, `private` decides which code compiles, and never what a game does. So a host, a
//! recording and a running game notice nothing.
use juke::syntax::Error;
use juke::{Files, Input, Link, Options, Refusal, Value, World, c, check::check, ir};

mod divide;
mod hidden;
use divide::*;
use hidden::*;

fn files(all: &[(&str, &str)]) -> Files {
    Files(all.iter().map(|(n, t)| (n.to_string(), t.to_string())).collect())
}
fn program(f: &Files) -> ir::Program {
    check(f).unwrap_or_else(|e| panic!("{e:?}\n{f:?}"))
}
fn wrong(f: &Files) -> String {
    let Err(Error { file, at, message }) = check(f) else { panic!("this should not compile: {f:?}") };
    format!("{file}:{}:{}: {message}", at.line, at.col)
}
/// The same files with something else in one of them.
fn with(f: &Files, file: &str, from: &str, to: &str) -> Files {
    let mut f = f.clone();
    let text = &mut f.0.iter_mut().find(|t| t.0 == file).unwrap_or_else(|| panic!("{file}")).1;
    assert!(text.contains(from), "{from} is not in {file}");
    *text = text.replace(from, to);
    f
}
fn world(f: &Files) -> World {
    World::new(f, Options::default()).unwrap_or_else(|e| panic!("{e:?}\n{f:?}"))
}
fn num(w: &World, who: Link, field: &str) -> f32 {
    match w.get(who, field) {
        Some(Value::Num(v)) => v,
        Some(Value::Bool(v)) => v as u8 as f32,
        v => panic!("{field}: {v:?}"),
    }
}
fn told(w: &mut World) -> Vec<String> {
    std::iter::from_fn(|| w.next_message()).map(|m| m.text).collect()
}
/// The same text, and everything in it is public.
fn public(text: &str) -> String {
    text.replace("private ", "")
}
/// The same text, and only this is private.
fn only(text: &str, name: &str) -> String {
    let is_it = |rest: &str| {
        let words = rest.split(|c: char| !c.is_ascii_alphanumeric() && c != '_');
        words.into_iter().find(|w| !["part", "object", "function", "task"].contains(w)) == Some(name)
    };
    let mut parts = text.split("private ");
    let first = parts.next().unwrap().to_string();
    let out = parts.fold(first, |out, rest| out + if is_it(rest) { "private " } else { "" } + rest);
    assert_eq!(out.matches("private ").count(), 1, "{name}");
    out
}
/// Takes the mark out of a text, and says where it was.
fn marked(text: &str) -> (String, String) {
    assert_eq!(text.matches('§').count(), 1, "{text}");
    let before = text.split('§').next().unwrap();
    let col = before.rsplit('\n').next().unwrap().chars().count() + 1;
    (text.replace('§', ""), format!("{}:{col}", before.matches('\n').count() + 1))
}

/// One of everything that can be private, and some more that leads there and is not.
const CROPS: &str = "part Plant {
    tuning {
        private thirst = 0.5
        size = 1
    }
    height = 0
    private water = 10
    private wet: bool
    private way: Direction
    private near: Bush?
    private health: Health
    private seeds: list of number
    private dry: Countdown
    roots: Roots
    leaves: list of Leaf
    fly: Fly?
    flies: list of Fly

    function grow() {
        height += thirst
        if leaves.count == 0 { leaves.add(Leaf(size: 2)) }
    }
    private function thirsty() { return water < 5 }
    private function pour(liters: number) { water += liters }
    private task wilt(after: time) { wait after }
    function root() { return roots }
    function nearest() { return fly }
    function feed(some: Roots, more: number) { some.depth += more }
    function breed() {
        let new = make Fly
        fly = new
        flies.add(new)
    }
    function is_here(who: Fly?) { return who == fly }
}
private part Roots {
    depth = 1
    tip: Tip
    function dig() { depth += 1 }
    task spread() { wait 1s }
}
part Tip { sharp = 1 }
private part Leaf { size = 1 }
private object Fly {
    legs = 6
    body: Body(radius: 0.1m)
    health: Health
    function buzz() { legs -= 1 }
}
part Health {
    left = 100
    function hurt(by: number) { left -= by }
}
part Bed {
    private depth = 1
    width = 1
}
object Bush {
    tuning { private pull = 1 }
    plant: Plant
    private seed = 1
}
";
/// Somebody who grows them, with one line of code. A `;` in it stands for a new line.
fn farm(line: &str) -> String {
    format!(
        "object Farm {{
    plant: Plant
    bush: Bush?
    beds: list of Bed
    n = 0
    on update {{ {} }}
    function hit(who: Health) {{ who.hurt(1) }}
    function mine() {{ return plant }}
}}
",
        line.replace(';', "\n")
    )
}

/// Whatever code does with something private: elsewhere it is refused, with the place where it stands. Without that one word, or in
/// the file itself, the same code is fine.
#[test]
fn only_its_own_file_can_use_what_is_private() {
    let lines = [
        // a field: a number, one axis of a vector, yes or no, a link
        ("water", "n = plant§.water"),
        ("water", "plant§.water = 5"),
        ("water", "plant§.water -= 1"),
        ("water", "let w = plant§.water + 1; n = w"),
        ("way", "n = plant§.way.x"),
        ("way", "plant§.way.x = 1"),
        ("way", "plant§.way = vec(1, 0, 0)"),
        ("way", "n = plant§.way.length()"),
        ("wet", "if plant§.wet { n = 1 }"),
        ("wet", "plant§.wet = not plant.height > 1"),
        ("near", "if plant§.near { n = 1 }"),
        ("near", "plant§.near = none"),
        ("near", "if bush == plant§.near { n = 1 }"),
        // a part that is a field, also if everybody knows that part
        ("health", "n = plant§.health.left"),
        ("health", "plant§.health.left = 5"),
        ("health", "plant§.health.hurt(1)"),
        ("health", "hit(plant§.health)"),
        ("health", "let h = plant§.health; h.hurt(1)"),
        // a list, and what comes from Juke
        ("seeds", "n = plant§.seeds.count"),
        ("seeds", "n = plant§.seeds[0]"),
        ("seeds", "plant§.seeds[0] = 1"),
        ("seeds", "plant§.seeds.add(1)"),
        ("seeds", "plant§.seeds.clear()"),
        ("seeds", "if plant§.seeds.has(1) { n = 1 }"),
        ("seeds", "for each s in plant§.seeds { n += s }"),
        ("dry", "if plant§.dry.finished() { n = 1 }"),
        ("dry", "plant§.dry.start(1s)"),
        // tuning, functions and tasks
        ("thirst", "n = plant§.thirst"),
        ("thirsty", "if plant§.thirsty() { n = 1 }"),
        ("pour", "plant§.pour(1)"),
        ("wilt", "start plant§.wilt(1s)"),
        ("wilt", "stop plant§.wilt"),
        // however the code has come there: through a local, a call, a loop, somebody else
        ("water", "let p = plant; n = p§.water"),
        ("water", "let p = plant; let q = p; q§.water = 1"),
        ("pour", "let p = mine(); p§.pour(1)"),
        ("water", "for each p in all(Plant) { p§.water = 0 }"),
        ("wilt", "for each p in all(Plant) { stop p§.wilt }"),
        ("water", "if bush { n = bush.plant§.water }"),
        ("pour", "if bush { let p = bush.plant; p§.pour(1) }"),
        ("seed", "if bush { n = bush§.seed }"),
        ("seed", "for each b in all(Bush) { let c = b; c§.seed = 2 }"),
        // values that are named, for somebody new and for a part in a list
        ("seed", "make Bush(seed: §2)"),
        ("seed", "let b = make Bush(seed: §2); b.plant.height = 1"),
        ("pull", "make Bush(pull: §2)"),
        ("depth", "beds.add(Bed(depth: §2))"),
        ("depth", "beds.add(Bed(width: 3, depth: §2))"),
        ("depth", "n = beds[0]§.depth"),
        ("depth", "beds[0]§.depth = 1"),
        ("depth", "let b = beds[0]; b§.depth += 1"),
        ("depth", "for each b in beds { b§.depth = 1 }"),
        // a private part in a field that is public, whichever way the code has come to it
        ("Roots", "n = plant.roots§.depth"),
        ("Roots", "plant.roots§.depth = 1"),
        ("Roots", "plant.roots§.dig()"),
        ("Roots", "start plant.roots§.spread()"),
        ("Roots", "stop plant.roots§.spread"),
        ("Roots", "n = plant.roots§.tip.sharp"),
        ("Roots", "let t = plant.roots§.tip; t.sharp = 2"),
        ("Roots", "let r = plant.roots; n = r§.depth"),
        ("Roots", "let r = plant.root(); n = r§.depth"),
        ("Roots", "let r = plant.root(); let s = r; s§.dig()"),
        ("Roots", "if bush { let r = bush.plant.root(); start r§.spread() }"),
        // a private object that a link leads to
        ("Fly", "if plant.fly { n = plant.fly§.legs }"),
        ("Fly", "if plant.fly { plant.fly§.legs = 5 }"),
        ("Fly", "if plant.fly { plant.fly§.buzz() }"),
        ("Fly", "if plant.fly { n = plant.fly§.health.left }"),
        ("Fly", "if plant.fly { destroy plant§.fly }"),
        ("Fly", "let f = plant.nearest(); if f { n = f§.legs }"),
        ("Fly", "let f = plant.nearest(); if f { f§.body.place.x = 1m }"),
        ("Fly", "let f = plant.nearest(); if f { destroy §f }"),
        ("Fly", "for each f in plant.flies { n += f§.legs }"),
        ("Fly", "for each f in plant.flies { destroy §f }"),
        // private parts in a list. They belong to it, so whoever changes it makes them, copies them or throws them away
        ("Leaf", "for each l in plant.leaves { n += l§.size }"),
        ("Leaf", "for each l in plant.leaves { l§.size = 1 }"),
        ("Leaf", "n = plant.leaves[0]§.size"),
        ("Leaf", "plant.leaves[0]§.size = 2"),
        ("Leaf", "let l = plant.leaves[0]; l§.size = 2"),
        ("Leaf", "plant.leaves.clear§()"),
        ("Leaf", "plant.leaves.resize§(4)"),
        ("Leaf", "plant.leaves.add§(plant.leaves[0])"),
        ("Leaf", "plant.leaves§[0] = plant.leaves[1]"),
        // their names
        ("Roots", "for each r in all(§Roots) { n += 1 }"),
        ("Roots", "n = all(§Roots).count"),
        ("Fly", "make §Fly"),
        ("Fly", "let f = make §Fly(legs: 4); n = 1"),
        ("Leaf", "plant.leaves.add(§Leaf(size: 2))"),
        ("Leaf", "plant.leaves.add(§Leaf())"),
        ("Leaf", "plant.leaves[0] = §Leaf(size: 2)"),
    ];
    let more = |line: &str| format!("use crops\n{}{line}", farm(""));
    let lines = lines.map(|(name, line)| (name, format!("use crops\n{}", farm(line))));
    // and where the names of parts and objects stand that are not in a line of code
    let others = [
        ("thirst", "object Pot { plant: Plant(thirst: §2) }\n"),
        ("thirst", "part Pot { plant: Plant(size: 2, thirst: §2) }\n"),
        ("Roots", "object Pot { roots: §Roots }\n"),
        ("Roots", "part Pot { roots: §Roots? }\n"),
        ("Fly", "object Pot { flies: §list of Fly }\n"),
        ("Leaf", "object Pot { leaves: §list of Leaf }\n"),
        ("Roots", "object Pot { function dig(it: §Roots) { } }\n"),
        ("Fly", "object Pot { task keep(it: §Fly?) { wait 1s } }\n"),
        ("Fly", "object Pot { body: Body(radius: 1m); on touch(it: §Fly) { } }\n"),
    ];
    let all = lines.into_iter().chain(others.map(|(name, line)| (name, more(&line.replace(';', "\n")))));
    let mut n = 0;
    for (name, main) in all {
        let (main, at) = marked(&main);
        let want = format!("main.jk:{at}: {name} is private in crops.jk, so only that file can use it");
        let game = |crops: &str| files(&[("main.jk", &main), ("crops.jk", crops)]);
        assert_eq!(wrong(&game(CROPS)), want, "{main}");
        assert_eq!(wrong(&game(&only(CROPS, name))), want, "{main}");
        program(&game(&public(CROPS)));
        let own = main.replace("use crops\n", "");
        program(&files(&[("main.jk", "use crops\n"), ("crops.jk", &(CROPS.to_string() + &own))]));
        // a third file is no better off than the main file, and neither is the main file if another one has something private
        let third = files(&[("main.jk", "use farm\n"), ("farm.jk", &main), ("crops.jk", CROPS)]);
        assert_eq!(wrong(&third), want.replace("main.jk", "farm.jk"), "{main}");
        let turned = format!("use farm\n{CROPS}");
        let turned = files(&[("crops.jk", &turned), ("farm.jk", &main)]);
        assert_eq!(wrong(&turned), want.replace("main.jk", "farm.jk"), "{main}");
        n += 1
    }
    assert!(n > 90, "{n}")
}

/// Code that comes to something of a private type can keep it, ask whether somebody is there, compare it and hand it back. So a
/// file can let others hold what only it can use.
#[test]
fn what_is_private_can_be_kept_and_handed_back() {
    let main = "use crops
object Farm {
    plant: Plant
    same = 0
    seen = 0
    leaves = 0
    ended = 0
    on update {
        let r = plant.root()
        plant.feed(plant.roots, 2)
        plant.feed(r, 3)
        if r == plant.roots { same += 1 }
        plant.grow()
        leaves = plant.leaves.count
        for each l in plant.leaves { seen += 1 }
        if not plant.fly { plant.breed() }
        let f = plant.nearest()
        if f and plant.is_here(f) and plant.is_here(plant.fly) and not plant.is_here(none) { same += 10 }
        for each g in plant.flies { if g == plant.fly { same += 100 } }
        if f and plant.flies.has(f) {
            plant.flies.remove(f)
            plant.flies.add(f)
            plant.fly = f
            same += plant.flies.count * 1000
        }
        if seen == 1 { start watch() }
    }
    task watch() {
        let f = plant.nearest()
        needs f
        while true {
            wait 1s
            ended += 1
        }
    }
}
";
    let f = files(&[("main.jk", main), ("crops.jk", CROPS)]);
    let mut w = world(&f);
    let farm = w.spawn("Farm", "farm", 0).unwrap();
    assert!((0..3).all(|_| w.tick(&[])));
    assert_eq!(told(&mut w), Vec::<String>::new());
    // the first tick makes the fly, and from then on everything finds it
    let want = [("plant.roots.depth", 16.0), ("same", 3333.0), ("leaves", 1.0), ("seen", 3.0)];
    assert_eq!(want.map(|(field, _)| (field, num(&w, farm, field))), want);
    // whoever holds it learns that it is gone, although nobody there may destroy it
    assert_eq!(w.live_tasks(), 1);
    let fly = w.all("Fly")[0];
    assert!(w.despawn(fly) && w.tick(&[]));
    assert_eq!(w.next_ending().map(|e| e.text), Some("watch on farm stopped: Fly 1 is gone".into()));

    // the same in one file, where nothing is private, is the same game
    let one = files(&[("main.jk", &(public(CROPS) + &main.replace("use crops\n", "")))]);
    assert_eq!(program(&one).id, program(&f).id);

    // A function of another file can give it back as well, and nobody writes down of what type that is. It is as private as before
    // for everybody but the file that it comes from
    let farm = "use crops\nuse digger\nobject Farm {
    plant: Plant
    function some() { return plant.roots }
    function twice() {
        let r = some()
        return r
    }
}
";
    let digger = "use main\nobject Digger {
    farm: Farm?
    n = 0
    on update {
        if farm {
            let r = farm.twice()
            n += r§.depth
        }
    }
}
";
    let (digger, at) = marked(digger);
    let elsewhere = files(&[("main.jk", farm), ("digger.jk", &digger), ("crops.jk", CROPS)]);
    assert_eq!(
        wrong(&elsewhere),
        format!("digger.jk:{at}: Roots is private in crops.jk, so only that file can use it")
    );
    let there = files(&[("main.jk", &farm.replace("use digger\n", "")), ("crops.jk", &format!("{}{CROPS}", digger))]);
    let mut w = world(&there);
    let [farm, digger] = ["Farm", "Digger"].map(|k| w.spawn(k, k, 0).unwrap());
    assert!(w.set(digger, "farm", Value::Link(farm)) && w.tick(&[]));
    assert_eq!(num(&w, digger, "n"), 1.0)
}

/// Others find a public part by what it is, and not by the name of a field. So a private field or a private object does not hide
/// it. A private part is found by nobody else.
#[test]
fn a_public_part_is_found_wherever_it_is() {
    let storm = "use crops
object Storm {
    body: Body(radius: 5m)
    left = 0
    met: Health?
    on update {
        for each h in all(Health) { h.hurt(1) }
        left = all(Health).count
        if met and met.left < 50 { destroy met }
    }
    on touch(who: Health) {
        met = who
        who.hurt(60)
    }
}
";
    let f = files(&[("main.jk", storm), ("crops.jk", CROPS)]);
    let mut w = world(&f);
    let [storm, bush, fly] = ["Storm", "Bush", "Fly"].map(|k| w.spawn(k, k, 0).unwrap());
    assert!(w.tick(&[]));
    // the bush has it in a private field of its plant, and the whole fly is private
    assert_eq!((num(&w, bush, "plant.health.left"), num(&w, fly, "health.left")), (99.0, 39.0));
    assert_eq!((num(&w, storm, "left"), w.get(storm, "met")), (2.0, Some(Value::Link(fly))));
    // whoever may use the part may do with it whatever can be done with a part. That can be the end of a private object
    assert!(w.tick(&[]) && w.tick(&[]));
    assert_eq!((w.exists(fly), w.exists(bush), num(&w, storm, "left")), (false, true, 1.0));
    assert_eq!(told(&mut w), Vec::<String>::new());
    // it is the same program as if everything were public
    let open = files(&[("main.jk", &f.0[0].1), ("crops.jk", &public(CROPS))]);
    assert_eq!((program(&open).id, c::write(&program(&open), "")), (program(&f).id, c::write(&program(&f), "")));

    // so a file still promises which public parts its things have. One more of them can be one too many for others
    let pumpkin = |crops: &str| {
        let main = "use crops
object Pumpkin {
    health: Health
    plant: Plant
    on update { for each h in all(Health) { h.hurt(1) } }
}
";
        files(&[("main.jk", main), ("crops.jk", crops)])
    };
    let two = "main.jk:5:17: Pumpkin has more than one Health, so it is not clear which one is meant";
    assert_eq!(wrong(&pumpkin(CROPS)), two);
    assert_eq!(wrong(&pumpkin(&public(CROPS))), two);
    // with a part that nobody else knows, this cannot happen. A part of the same name in another file is another one
    let bark = CROPS.replace("private health: Health", "health: Bark") + "private part Bark { left = 7 }\n";
    program(&pumpkin(&bark));
    let own = "use crops
object Pumpkin {
    roots: Roots
    plant: Plant
    all = 0
    on update { for each r in all(Roots) { r.length += 1 } }
}
part Roots { length = 1 }
";
    let mut w = world(&files(&[("main.jk", own), ("crops.jk", CROPS)]));
    let (pumpkin, _) = (w.spawn("Pumpkin", "", 0).unwrap(), w.spawn("Bush", "", 0).unwrap());
    assert!(w.tick(&[]));
    assert_eq!((num(&w, pumpkin, "roots.length"), num(&w, pumpkin, "plant.roots.depth")), (2.0, 1.0));

    // whoever hands over the whole object is told to hand over the part, but only if the way there is open
    let hits = |line: &str| {
        let main = format!("use crops\nuse pots\n{}", farm(line));
        let pots = "use crops
object Open { private n = 1
    health: Health }
object Shut { private health: Health }
object Deep { plant: Plant }
private object Gone { health: Health }
object Pot { gone: Gone? }
";
        wrong(&files(&[("main.jk", &main), ("crops.jk", CROPS), ("pots.jk", pots)]))
    };
    let is = |line: &str, a: &str, why: &str| {
        let (_, at) = marked(&format!("use crops\nuse pots\n{}", farm(line)));
        let want = format!("main.jk:{at}: hit needs a Health, but this is {a}{why}");
        assert_eq!(hits(&line.replace('§', "")), want)
    };
    is("for each o in all(Open) { hit(§o) }", "an Open", ". Hand over its health");
    let why = ", and health is private in pots.jk, so only that file can use it";
    is("for each s in all(Shut) { hit(§s) }", "a Shut", why);
    is("for each d in all(Deep) { hit(§d) }", "a Deep", &why.replace("pots", "crops"));
    let why = ", and Gone is private in pots.jk, so only that file can use it";
    is("for each p in all(Pot) { if p.gone { hit(p§.gone) } }", "a Gone", why);
    is("for each p in all(Pot) { let g = p.gone; if g { hit(§g) } }", "a Gone", why)
}

/// It only means something in front of a name, where nothing else could stand. So a game from before that calls something
/// `private` is still the same game. This one calls everything so that can be, and the number is from the compiler that did not
/// know the word yet.
#[test]
fn private_is_still_a_name_like_any_other() {
    let main = "use private with private as Own, public as private

object Till {
    tuning { private = 2 }
    sum = 0
    on update { if private > 1 { sum += private * 2 } }
}
object Drawer {
    private = 1
    own: Own(size: 3)
    seen = 0
    on update {
        private += own.private
        private *= 2
        start own.hide(1)
        stop own.hide
        seen = own.look(private) + own.private
        self.private -= 1
    }
}
object Box {
    private: number
    body: Body(radius: 1m)
    other: private?
    many: list of private
    on update {
        private = 1
        for each private2 in all(private) { private2.private = private }
        many.add(make private(private: 4))
    }
}
object Bag {
    n = 0
    beads: list of Bead
    on update {
        n = private(2) + 1
        beads.add(Bead(private: 2))
        beads[0].private += 1
    }
    function private(some: number) { return some }
}
object Basket {
    n = 0
    on update {
        let private = 1
        private += 1
        n = private
        start wait_for(self)
    }
    on touch(private: Box) { private.private = 0 }
    body: Body(radius: 1m)
    task wait_for(private: Basket) {
        needs private
        wait 1s
        private.n = 1
    }
    function count() {
        for each private in 1 to 3 { n += private }
        for each private in all(Basket) { private.n = 0 }
    }
}
object Pail {
    on update { start private() }
    task private() { wait 1s }
}
part Bead { private = 1 }
";
    let other = "part private {
    tuning { size = 1 }
    private = 1
    function look(some: number) { return some + private }
    task hide(for_long: number) { wait 1s * for_long }
}
object public {
    private: number
}
";
    let f = files(&[("main.jk", main), ("private.jk", other)]);
    assert_eq!(program(&f).id, 0x8d18_060e_1215_1e76);
    let mut w = world(&f);
    let all = ["Till", "Drawer", "Box", "Bag", "Basket", "Pail"].map(|k| w.spawn(k, k, 0).unwrap());
    assert!(w.tick(&[]));
    assert_eq!(told(&mut w), Vec::<String>::new());
    // the basket has touched the box
    let want = [("sum", 4.0), ("private", 3.0), ("private", 0.0), ("n", 3.0), ("n", 2.0)];
    assert_eq!(std::array::from_fn(|i| (want[i].0, num(&w, all[i], want[i].0))), want);
    assert_eq!(
        (num(&w, w.all("private")[0], "private"), w.numbers_in(all[3], "beads.private")),
        (4.0, Some(&[3.0][..]))
    );

    // it can stand in front of itself, and in front of every other name
    let both = "private object private {
    tuning { private private = 1
        private rest = 1s }
    private on = 1
    private use = 2
    private with: number
    private function function2() { return 1 }
    private task wait_for() { wait rest }
}
object Other {
    private private: private?
    private function f() { }
}
private part Last { private private: list of private }
";
    let one = files(&[("main.jk", both)]);
    let without = files(&[("main.jk", &both.replace("private private", "private").replace("private rest", "rest"))]);
    let without = ["object", "on", "use", "with", "function", "task", "part"]
        .iter()
        .fold(without, |f, word| with(&f, "main.jk", &format!("private {word}"), word));
    assert!(!without.0[0].1.contains("private private") && !without.0[0].1.contains("private f"));
    assert_eq!(program(&one).id, program(&without).id);
    assert_eq!(c::write(&program(&one), ""), c::write(&program(&without), ""))
}

/// Where it cannot stand, a message says what to do about it.
#[test]
fn it_stands_in_front_of_a_name() {
    for (text, why) in [
        ("private §use crops\n", "private belongs in front of an object or a part, but this is use"),
        ("private §n = 1\n", "private belongs in front of an object or a part, but this is n"),
        (
            "private§\nobject A { }\n",
            "private belongs in front of an object or a part, but this is the end of the line",
        ),
        ("private §private object A { }\n", "private belongs in front of an object or a part, but this is private"),
        ("object A { private §on update { } }\n", "nobody calls an event by its name, so it cannot be private"),
        (
            "object A { private §tuning { a = 1 } }\n",
            "private belongs in front of each value in tuning that is to be private",
        ),
        ("object A { private§ }\n", "expected =, but found }"),
        ("object A { private§\n    n = 1 }\n", "expected =, but found the end of the line"),
        ("object A { private private §n = 1 }\n", "expected =, but found n"),
        ("object A { on update { private §let n = 1 } }\n", "this line should end here, but there is more: let"),
        ("object A { function f(private §n: number) { } }\n", "expected :, but found n"),
        // everything is public without a word
        ("§public object A { }\n", "a file holds objects and parts, but this is public"),
        ("object A { public §n = 1 }\n", "expected =, but found n"),
    ] {
        // the place of a bracket is that of the bracket, whatever is in front of it
        let (text, at) = marked(&text.replace("private§ }", "private §}"));
        assert_eq!(wrong(&files(&[("main.jk", &text)])), format!("main.jk:{at}: {why}"), "{text}")
    }
}

/// What is private in one file is as good as not there for every other one. It cannot make a name unclear, and whoever writes it
/// learns why it is not known.
#[test]
fn a_private_name_is_never_in_the_way() {
    let part = |left: u32| format!("part Glow {{ left = {left} }}\n");
    let hidden = |left: u32| format!("private {}", part(left));
    let lamp = |uses: &str| format!("{uses}object Lamp {{ glow: Glow }}\n");
    let game = |all: &[(&str, String)]| Files(all.iter().map(|(n, t)| (n.to_string(), t.clone())).collect());
    let left = |f: &Files| {
        let mut w = world(f);
        let lamp = w.spawn("Lamp", "", 0).unwrap();
        num(&w, lamp, "glow.left")
    };
    let user = |n: u32| format!("object User{n} {{ glow: Glow }}\n");
    // two files have the name, and one of them keeps it to itself: the other one is meant, whatever comes first
    for uses in ["use a\nuse b\n", "use b\nuse a\n"] {
        let f = |a: String, b: String| game(&[("main.jk", lamp(uses)), ("a.jk", a + &user(1)), ("b.jk", b + &user(2))]);
        assert_eq!((left(&f(part(1), hidden(2))), left(&f(hidden(1), part(2)))), (1.0, 2.0));
        let unclear = wrong(&f(part(1), part(2)));
        assert!(
            unclear.starts_with("main.jk:3:21: Glow is in a.jk and in b.jk.") || uses.starts_with("use b"),
            "{unclear}"
        );
        // if both do, the first one is named
        let first = &uses[4..5];
        let why = format!("main.jk:3:21: Glow is private in {first}.jk, so only that file can use it");
        assert_eq!(wrong(&f(hidden(1), hidden(2))), why)
    }
    let uses = "use a\nuse b\nuse c\n";
    let three = |a, b, c| game(&[("main.jk", lamp(uses)), ("a.jk", a), ("b.jk", b), ("c.jk", c)]);
    let why =
        "main.jk:4:21: Glow is in b.jk and in c.jk. Give one of them another name, as in \"use c with Glow as CGlow\"";
    assert_eq!(wrong(&three(hidden(1), part(2), part(3))), why);
    // what the file says itself comes first, as always
    assert_eq!(left(&game(&[("main.jk", lamp("use a\n") + &part(5)), ("a.jk", hidden(1))])), 5.0);
    assert_eq!(left(&game(&[("main.jk", lamp("use a\n") + &hidden(5)), ("a.jk", part(1))])), 5.0);

    // a name that this file does not know: advice only names files where it can be had
    let far = |uses: &str, a: String, b: String| {
        let c = "use a\nuse b\nobject C { }\n".to_string();
        wrong(&game(&[("main.jk", lamp(uses)), ("c.jk", c), ("a.jk", a), ("b.jk", b)]))
    };
    let private = |file: &str, line: u32| {
        format!("main.jk:{line}:21: Glow is private in {file}.jk, so only that file can use it")
    };
    let how = "main.jk:2:21: Glow is in b.jk. Write \"use b\" at the top of this file to use it here";
    assert_eq!(far("use c\n", hidden(1), part(2)), how);
    assert_eq!(far("use c\nuse a\n", hidden(1), part(2)), how.replace(":2:", ":3:"));
    assert_eq!(far("use c\n", hidden(1), hidden(2)), private("a", 2));
    assert_eq!(far("use c\nuse b\n", hidden(1), hidden(2)), private("b", 3));
    // the main file can have private things too, also if it has no name
    for name in ["main.jk", ""] {
        let wolf = "object Wolf { glow: Glow }\n".to_string();
        let f = game(&[(name, "use wolf\n".to_string() + &hidden(1)), ("wolf.jk", wolf)]);
        let file = if name.is_empty() { "the main file" } else { name };
        assert_eq!(wrong(&f), format!("wolf.jk:1:21: Glow is private in {file}, so only that file can use it"))
    }

    // `Coin()` is a new part for whoever knows that part, and a call for everybody else
    let shop = "use a\nobject Shop {\n    n = 0\n    on update { n = Coin() }\n    function Coin() { return 4 }\n}\n";
    let coins = "part Coin { worth = 1 }\nobject Bag { coins: list of Coin }\n";
    let shop = |coins: &str| files(&[("main.jk", shop), ("a.jk", coins)]);
    assert_eq!(wrong(&shop(coins)), "main.jk:4:25: n needs a plain number, but this is a Coin");
    let mut w = world(&shop(&format!("private {coins}")));
    let a_shop = w.spawn("Shop", "", 0).unwrap();
    assert!(w.tick(&[]));
    assert_eq!(num(&w, a_shop, "n"), 4.0);

    // nobody else can give it another name
    let other = |alias: &str, a: &str| wrong(&files(&[("main.jk", alias), ("a.jk", a)]));
    let why = "main.jk:1:12: Glow is private in a.jk, so only that file can use it";
    assert_eq!(other("use a with Glow as Shine\nobject Lamp { }\n", &hidden(1)), why);
    let deep = |a: &str| {
        let b = "use a with Glow as Shine\nobject B { }\n";
        wrong(&files(&[("main.jk", "use b\nobject Lamp { }\n"), ("b.jk", b), ("a.jk", a)]))
    };
    assert_eq!(deep(&hidden(1)), why.replace("main", "b"));
    let host = ". The main file can say what the host calls it";
    assert_eq!(deep("private object Glow { }\n"), why.replace("main", "b") + host)
}

/// The host has to tell objects apart, so the main file can say what it calls a private one. That name is for the host alone: no
/// code can use it, not in the main file either.
#[test]
fn a_name_for_the_host_opens_nothing() {
    let main = "use fires
use magic with Spark as MagicSpark

object Game {
    wand: Wand
    sparks = 0
    on update {
        if sparks == 0 {
            wand.cast()
            make Spark
        }
        sparks = all(Spark).count
        CODE
    }
    MORE
}
";
    let fires = "object Spark { left = 1 }\n";
    let magic = "private object Spark { left = 3 }
part Wand {
    spark: Spark?
    function cast() { spark = make Spark }
}
";
    let game = |code: &str, more: &str, magic: &str| {
        files(&[
            ("main.jk", &main.replace("CODE", code).replace("MORE", more)),
            ("fires.jk", fires),
            ("magic.jk", magic),
        ])
    };
    let f = game("", "", magic);
    let mut w = world(&f);
    let a_game = w.spawn("Game", "", 0).unwrap();
    assert!(w.tick(&[]) && w.tick(&[]));
    // the host finds both, and the code of the main file only the one that is public
    let left = |w: &World, kind| w.all(kind).iter().map(|s| num(w, *s, "left")).collect::<Vec<_>>();
    assert_eq!((left(&w, "Spark"), left(&w, "MagicSpark"), num(&w, a_game, "sparks")), (vec![1.0], vec![3.0], 1.0));
    assert!(
        w.spawn("MagicSpark", "", 0).is_some()
            && w.get(a_game, "wand.spark") == Some(Value::Link(w.all("MagicSpark")[0]))
    );

    let public_magic = public(magic);
    for (code, more) in [
        ("make §MagicSpark", ""),
        ("for each s in all(§MagicSpark) { }", ""),
        ("sparks = all(§MagicSpark).count", ""),
        ("", "last: §MagicSpark?"),
        ("", "all_of_them: §list of MagicSpark"),
        ("", "function take(it: §MagicSpark) { }"),
        ("", "body: Body(radius: 1m)\n    on touch(it: §MagicSpark) { }"),
    ] {
        let whole = main.replace("CODE", code).replace("MORE", more);
        let (_, at) = marked(&whole);
        let f = |magic: &str| game(&code.replace('§', ""), &more.replace('§', ""), magic);
        let why = "MagicSpark is only a name for the host. Spark is private in magic.jk, so only that file can use it";
        assert_eq!(wrong(&f(magic)), format!("main.jk:{at}: {why}"));
        program(&f(&public_magic));
    }
    let through = game("if wand.spark { wand.spark.left = 0 }", "", magic);
    assert_eq!(wrong(&through), "main.jk:13:35: Spark is private in magic.jk, so only that file can use it");
    // in the number of the program is what the host calls it, and not whether it is private
    assert_eq!(program(&f).id, program(&game("", "", &public_magic)).id);
    assert_ne!(program(&f).id, program(&with(&f, "main.jk", "MagicSpark", "WandSpark")).id);

    // Without that line, both would be called Spark. The advice is to change the name that no code needs, whichever comes first
    for uses in ["use fires\nuse magic\n", "use magic\nuse fires\n"] {
        let f = with(&f, "main.jk", "use fires\nuse magic with Spark as MagicSpark\n", uses);
        let line = if uses.starts_with("use fires") { 2 } else { 1 };
        let both = if line == 2 { ["fires", "magic"] } else { ["magic", "fires"] }.map(|f| format!("Spark in {f}.jk"));
        let how = "Give one of them another name in this file, as in \"use magic with Spark as MagicSpark\"";
        let why = format!("for the host, {} and {} would both be called Spark. {how}", both[0], both[1]);
        assert_eq!(wrong(&f), format!("main.jk:{line}:1: {why}"));
        program(&with(&f, "main.jk", "use magic\n", "use magic with Spark as MagicSpark\n"));
    }
    // if both are private, or that one has another name already, it is the later one as always
    let secret = with(&with(&f, "fires.jk", "object", "private object"), "main.jk", " with Spark as MagicSpark", "");
    let secret = with(&with(&secret, "main.jk", "make Spark", ""), "main.jk", "all(Spark).count", "1");
    assert!(wrong(&secret).ends_with("as in \"use magic with Spark as MagicSpark\""));
    // A file that hides nothing can be told apart in the same way. Then its name is a name for code as well
    let turned =
        with(&f, "main.jk", "use fires\nuse magic with Spark as MagicSpark", "use fires with Spark as Fire\nuse magic");
    program(&with(&with(&turned, "main.jk", "make Spark", "make Fire"), "main.jk", "all(Spark)", "all(Fire)"));
    assert_eq!(wrong(&turned), "main.jk:10:18: Spark in fires.jk is called Fire in this file");

    // the name has to be free in this file, as if code could use it. Otherwise it would come to mean somebody else as soon as the
    // object is public
    let taken = |alias: &str, more: &str| {
        let f = with(&f, "main.jk", "MagicSpark", alias);
        wrong(&Files(f.0.into_iter().map(|(n, t)| if n == "main.jk" { (n, t + more) } else { (n, t) }).collect()))
    };
    let why =
        |why: &str| format!("main.jk:2:25: {why}, so Spark in magic.jk needs another name here, such as MagicSpark");
    assert_eq!(taken("Lamp", "part Lamp { }\n"), why("there is a part Lamp in this file"));
    assert_eq!(taken("Lamp", "object Lamp { }\n"), why("there is an object Lamp in this file"));
    assert_eq!(taken("Place", ""), why("Place is something that Juke brings with it"));
    let twice = with(&f, "main.jk", "use fires\n", "use fires with Spark as MagicSpark\n");
    assert_eq!(wrong(&twice), why("MagicSpark is Spark in fires.jk in this file"));
    let lamps = |code: &str| {
        let f = with(&game(code, "", magic), "main.jk", "MagicSpark\n", "Lamp\nuse lamps\n");
        Files(f.0.into_iter().chain([("lamps.jk".to_string(), "part Lamp { n = 1 }\n".to_string())]).collect())
    };
    program(&lamps(""));
    let why =
        "main.jk:14:22: Lamp is only a name for the host. Spark is private in magic.jk, so only that file can use it";
    assert_eq!(wrong(&lamps("for each l in all(Lamp) { }").clone()), why.replace("14:22", "14:27"))
}

/// Does what the message proposes. That is a whole line of the main file in quotes, or another name at the place that it is about.
fn do_what_it_says(f: &Files) -> Files {
    let Err(Error { at, message, .. }) = check(f) else { panic!("this should not compile: {f:?}") };
    let mut lines: Vec<String> = f.0[0].1.lines().map(Into::into).collect();
    if let Some((_, line)) = message.split_once("as in \"") {
        let line = line.trim_end_matches('"');
        let file = |l: &str| l.split(" with ").next().unwrap().to_string();
        match lines.iter_mut().find(|l| file(l) == file(line)) {
            Some(l) => *l = line.to_string(),
            // at the end, because the files that only others name come after everything in the main file
            None => lines.push(line.to_string()),
        }
    } else {
        let (_, name) = message.rsplit_once("such as ").unwrap_or_else(|| panic!("{message}"));
        let (line, col) = (&mut lines[at.line as usize - 1], at.col as usize - 1);
        let end = line[col..].find([' ', ',']).map_or(line.len(), |n| col + n);
        line.replace_range(col..end, name)
    }
    let mut f = f.clone();
    f.0[0].1 = lines.join("\n") + "\n";
    f
}

/// If a private object and a public one would have the same name for the host, the message proposes another name for the private
/// one. The code of the main file cannot use that one anyway, but it can use the public one, also under a name that this file has
/// given it. So whoever does what the message says has not changed whom a name means. It does not matter which file comes first.
#[test]
fn what_is_private_makes_way_for_a_name_that_code_uses() {
    // this says `Spark` in every way that there is, and always means the public one
    let main = "object Main {
    mine: Spark?
    others: list of Spark
    body: Body(radius: 1m)
    there = 0
    sum = 0
    touched = 0
    on update {
        if not mine { begin() }
        there = all(Spark).count
        for each s in all(Spark) { sum += s.heat }
    }
    on touch(who: Spark) { touched += 1 }
    function begin() {
        let s = make Spark(heat: 3)
        mine = s
        others.add(s)
        start watch(s)
    }
    function warm(it: Spark) { it.heat += 1 }
    task watch(it: Spark) {
        while true {
            needs it
            warm(it)
            wait 10ms
        }
    }
}
";
    let flame = "object Flame { heat = 7
    body: Body(radius: 1m) }
";
    let magic = "private object Spark { glow = 1
    body: Body(radius: 1m) }
object Wand {
    last: Spark?
    on update { if not last { last = make Spark } }
}
";
    let of_two = "as in \"use magic with Spark as MagicSpark\"";
    // what the main file says about two files, the name that its code uses, and how the message ends
    let games = [
        (["use fire with Flame as Spark", "use magic"], "Spark", of_two),
        (["use sparks", "use magic"], "Spark", of_two),
        // only another file uses magic.jk
        (["use fire with Flame as Spark", "use wands"], "Spark", of_two),
        // something else in there has another name already
        (
            ["use fire with Flame as Spark", "use magic with Wand as Staff"],
            "Spark",
            "as in \"use magic with Wand as Staff, Spark as MagicSpark\"",
        ),
        // the main file has given both the same name
        (
            ["use fire with Flame as Glow", "use magic with Spark as Glow"],
            "Glow",
            ": Glow is Flame in fire.jk in this file, so Spark in magic.jk needs another name here, such as MagicSpark",
        ),
    ];
    for (uses, name, how) in games {
        for order in [[0, 1], [1, 0]] {
            let game = |uses: [&str; 2], magic: &str| {
                files(&[
                    ("main.jk", &(order.map(|i| uses[i]).join("\n") + "\n" + &main.replace("Spark", name))),
                    ("fire.jk", flame),
                    ("sparks.jk", &flame.replace("Flame", "Spark")),
                    ("magic.jk", magic),
                    ("wands.jk", "use magic\n"),
                ])
            };
            let clash = game(uses, magic);
            let why = wrong(&clash);
            assert!(why.ends_with(how), "{uses:?}, {order:?}: {why}");
            let fixed = do_what_it_says(&clash);

            // The same game, if that object had had this name from the beginning and never been in the way. Nobody can doubt whom
            // a name means in there
            let calm = [uses[0], &uses[1].replace(" with Spark as Glow", "")];
            assert_eq!(program(&fixed).id, program(&game(calm, &magic.replace("Spark", "MagicSpark"))).id, "{fixed:?}");

            // Somebody writes the private object while the game runs. That edit is refused, and goes in with what the message
            // proposes. Whoever is in the level keeps their name, the task goes on, and the code of the main file finds the same
            // ones as in the game that nobody edits
            let wand = if how.contains("Staff") { "Staff" } else { "Wand" };
            let mut game = Both::new(&game(calm, "object Wand { }\n"), &["Main", wand]);
            game.go_on(5);
            assert!(why.ends_with(&game.refuses(&clash).message));
            game.go_on(5);
            game.w.reload(&fixed).unwrap_or_else(|e| panic!("{e:?}\n{fixed:?}"));
            for _ in 0..5 {
                assert!(game.w.tick(&[]) && game.twin.tick(&[]));
                let look = |w: &World| {
                    let sums = ["there", "sum", "touched"].map(|f| num(w, w.all("Main")[0], f));
                    (w.all(name), num(w, w.all(name)[0], "heat"), sums, w.live_tasks())
                };
                assert_eq!(look(&game.w), look(&game.twin), "{uses:?}, {order:?}")
            }
            assert_eq!([name, "MagicSpark"].map(|k| game.w.all(k).len()), [1, 1])
        }
    }
    // the other way round, that code would not compile any more
    let turned = files(&[
        ("main.jk", &format!("use fire with Flame as FireFlame\nuse magic\n{main}")),
        ("fire.jk", flame),
        ("magic.jk", magic),
    ]);
    assert_eq!(wrong(&turned), "main.jk:4:11: Spark is private in magic.jk, so only that file can use it");

    // If both are private, the code of the main file can use neither. Then it is the one that has got its name here, or the later
    // one if both have. And what is in the main file has to keep its name, also if it is private
    let flame = "as in \"use fire with Flame as FireFlame\"";
    let glow =
        "Glow is Flame in fire.jk in this file, so Spark in magic.jk needs another name here, such as MagicSpark";
    let own = "there is an object Spark in this file, so Flame in fire.jk needs another name here, such as FireFlame";
    for (main, fire, magic, how) in [
        ("use fire with Flame as Spark\nuse magic", "private object Flame { }", "private object Spark { }", flame),
        ("use magic\nuse fire with Flame as Spark", "private object Flame { }", "private object Spark { }", flame),
        (
            "use fire with Flame as Glow\nuse magic with Spark as Glow",
            "private object Flame { }",
            "private object Spark { }",
            glow,
        ),
        ("use magic\nprivate object Spark { }", "", "object Spark { }", of_two),
        ("private object Spark { }\nuse magic", "", "object Spark { }", of_two),
        ("private object Spark { }\nuse magic", "", "private object Spark { }", of_two),
        ("use fire with Flame as Spark\nprivate object Spark { }", "object Flame { }", "", own),
    ] {
        let f = files(&[("main.jk", &format!("{main}\nobject Main {{ }}\n")), ("fire.jk", fire), ("magic.jk", magic)]);
        let why = wrong(&f);
        assert!(why.ends_with(how), "{main}: {why}");
        program(&do_what_it_says(&f));
    }
}

/// Real games, divided at random, with names hidden at random. Whether another file uses one of them is known from somewhere else.
/// If so, the game is refused, and the message names it and the place. If not, it is the same game to the last letter of its C.
#[test]
fn a_game_is_the_same_whatever_it_hides() {
    let mut rng = Rng(0x2545_f491_4f6c_dd1d);
    for (src, uses, many) in [
        (include_str!("../examples/gems/gems.jk"), include_str!("hidden/gems.txt"), 101),
        (include_str!("replay.jk"), include_str!("hidden/replay.txt"), 42),
    ] {
        let uses = Uses::read(uses);
        let (mut same, mut refused, mut most) = (0, 0, 0);
        for i in 0..120 {
            let open = divided(src, &mut rng);
            let all = names(&open);
            assert_eq!(all.len(), many);
            // Every other time only what nobody else uses, and as much as possible of it every fourth time. Otherwise one or two
            // names, so that each of them is what a game is refused for once in a while
            let mut chosen: Vec<String> = match i % 4 {
                0 => all.iter().filter(|n| !uses.elsewhere(&open, n)).cloned().collect(),
                2 => all.iter().filter(|n| rng.below(2) == 0 && !uses.elsewhere(&open, n)).cloned().collect(),
                _ => (0..1 + rng.below(2)).map(|_| all[rng.below(many)].clone()).collect(),
            };
            chosen.dedup();
            let f = hide(&open, &chosen);
            assert_eq!(f.0.iter().map(|t| t.1.matches("private ").count()).sum::<usize>(), chosen.len());
            let used: Vec<_> = chosen.iter().filter(|n| uses.elsewhere(&open, n)).collect();
            match check(&f) {
                Ok(p) => {
                    assert!(used.is_empty(), "another file uses {used:?}: {f:?}");
                    let was = program(&open);
                    assert_eq!((p.id, c::write(&p, "")), (was.id, c::write(&was, "")), "{chosen:?}: {f:?}");
                    (same, most) = (same + 1, most.max(chosen.len()))
                }
                Err(e) => {
                    let is_it = |n: &&String| {
                        let last = n.rsplit('.').next().unwrap();
                        let why = format!("{last} is private in {}, so only that file can use it", home(&open, n));
                        e.message == why && e.file != home(&open, n)
                    };
                    assert!(used.iter().any(is_it), "{chosen:?}: {e:?}\n{f:?}");
                    refused += 1
                }
            }
        }
        println!("{same} times the same game with up to {most} names hidden, and {refused} times refused");
        assert!(same > 60 && refused > 15 && most > many / 3)
    }
}

/// A game that runs, and the same once more, which nobody edits.
struct Both {
    w: World,
    twin: World,
    /// Who gets the input.
    first: Link,
}
impl Both {
    fn new(f: &Files, kinds: &[&str]) -> Both {
        Both::of([f, f], kinds)
    }
    /// The same game, written in two ways.
    fn of(both: [&Files; 2], kinds: &[&str]) -> Both {
        let [(w, first), (twin, _)] = both.map(|f| {
            let mut w = world(f);
            let first = kinds.iter().map(|k| w.spawn(k, k, 0).unwrap()).collect::<Vec<_>>()[0];
            (w, first)
        });
        Both { w, twin, first }
    }
    /// Nobody can tell which of the two has been edited.
    fn go_on(&mut self, ticks: u64) {
        for _ in 0..ticks {
            let t = self.w.now();
            let [a, b] = [&mut self.w, &mut self.twin].map(|w| {
                let x = [1.0, 0.0, -1.0][t as usize / 40 % 3];
                assert!(w.tick(&[Input::new(self.first, x, -x, true, t % 90 == 0, t % 25 == 0)]));
                let ended = std::iter::from_fn(|| w.next_ending()).map(|m| m.text).collect::<Vec<_>>();
                (w.hash(), w.live_tasks(), w.events(), told(w), ended)
            });
            assert_eq!(a, b, "tick {t}")
        }
    }
    /// This is the same program: it goes in, and what runs goes on in the new code.
    fn goes_on_in(&mut self, f: &Files) {
        self.w.reload(f).unwrap_or_else(|e| panic!("{e:?}\n{f:?}"));
        assert_eq!(self.w.kept().versions, 1, "something still runs in the old code: {f:?}");
        assert_eq!(self.w.hash(), self.twin.hash())
    }
    /// This edit is turned down, and nothing at all has happened.
    fn refuses(&mut self, f: &Files) -> Refusal {
        let look = |w: &World| (w.hash(), w.live_tasks(), w.kept().versions, w.kept().kinds, w.kept().texts);
        let before = look(&self.w);
        let why = self.w.reload(f).expect_err("this should not go in");
        assert_eq!(look(&self.w), before, "{why:?}");
        why
    }
}

/// The word can come and go while a game runs. The program is called the same, so nothing starts again, nobody loses a value,
/// and a player notices nothing.
#[test]
fn hiding_and_showing_goes_unnoticed_in_a_running_game() {
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    let uses = Uses::read(include_str!("hidden/gems.txt"));
    // a game in which some objects and parts can be hidden as a whole
    let (open, free) = loop {
        let open = divided(include_str!("../examples/gems/gems.jk"), &mut rng);
        let free: Vec<String> = names(&open).into_iter().filter(|n| !uses.elsewhere(&open, n)).collect();
        if free.iter().filter(|n| !n.contains('.')).count() > 3 {
            break (open, free);
        }
    };
    let mut game = Both::new(&open, &["Game"]);
    let (mut busy, mut hidden) = (0, 0);
    for i in 0..24 {
        game.go_on(28);
        let chosen: Vec<String> = match i % 8 {
            0 => vec![],
            1 => free.clone(),
            _ => free.iter().filter(|_| rng.below(2) == 0).cloned().collect(),
        };
        game.goes_on_in(&hide(&open, &chosen));
        busy += (game.w.live_tasks() > 0) as u32;
        hidden += chosen.len()
    }
    game.go_on(60);
    let score = num(&game.w, game.first, "score");
    println!("{hidden} names hidden, {busy} of 24 edits while a task was running, and a score of {score}");
    assert!(free.len() > 40 && hidden > 400 && busy > 18 && score > 0.0);
}

/// An edit that hides what another file still uses does not go in, wherever that file uses it. The game goes on as if nobody had
/// tried, and nothing is in the way of the next edit.
#[test]
fn hiding_what_others_use_is_refused_and_changes_nothing() {
    let main = "use crops
object Farm {
    plant: Plant
    n = 0
    on update {
        plant.grow()
        if n == 0 {
            plant.breed()
            start tend()
        }
        n += 1
    }
    task tend() {
        while true {
            wait 0.1s
            plant.feed(plant.root(), 1)
            for each h in all(Health) { h.hurt(1) }
        }
    }
}
";
    let f = files(&[("main.jk", main), ("crops.jk", CROPS)]);
    let mut game = Both::new(&f, &["Farm", "Bush"]);
    game.go_on(20);
    assert_eq!((game.w.live_tasks(), num(&game.w, game.first, "plant.roots.depth")), (1, 4.0));
    for (what, line, code) in [
        ("part §Plant", 3, "Plant"),
        ("    function §grow()", 6, "plant§.grow()"),
        ("    function §breed()", 8, "plant§.breed()"),
        ("    function §feed(", 16, "plant§.feed("),
        ("    function §root()", 16, "plant§.root()"),
        ("part §Health", 17, "Health"),
        ("    function §hurt(", 17, "h§.hurt(1)"),
    ] {
        let (what, name) = what.split_once('§').unwrap();
        let name = name.trim_end_matches(['(', ')']);
        let from = format!("{what}{name}");
        let to = format!("{}private {}{name}", &what[..what.len() - what.trim_start().len()], what.trim_start());
        let hidden = with(&f, "crops.jk", &from, &to);
        let text = main.lines().nth(line - 1).unwrap();
        let col = text.find(&code.replace('§', "")).unwrap() + code.find('§').unwrap_or(0) + 1;
        let want = format!("{name} is private in crops.jk, so only that file can use it");
        // again and again, and nothing adds up
        for _ in 0..3 {
            let why = game.refuses(&hidden);
            let is = (&why.file[..], why.line as usize, why.col as usize, &why.message[..], why.code);
            assert_eq!(is, ("main.jk", line, col, &want[..], true));
            game.go_on(3)
        }
        // the same program without the word that was too much, and with other words
        game.goes_on_in(&with(&f, "crops.jk", "    height = 0\n", "    private height = 0\n"));
        game.go_on(3);
        game.goes_on_in(&f)
    }
    // It can go in together with whatever no longer uses it. That is another program, and everybody keeps what they have
    let less =
        with(&with(&f, "main.jk", "        plant.grow()\n", ""), "crops.jk", "function grow", "private function grow");
    let before = num(&game.w, game.first, "plant.height");
    game.w.reload(&less).unwrap();
    assert!((0..5).all(|_| game.w.tick(&[])));
    assert_eq!((num(&game.w, game.first, "plant.height"), game.w.live_tasks()), (before, 1));
    // a task that began before still runs in its own code, which was fine then
    let gone = with(
        &with(&less, "main.jk", "for each h in all(Health) { h.hurt(1) }", ""),
        "crops.jk",
        "part Health",
        "private part Health",
    );
    game.w.reload(&gone).unwrap();
    let left = |w: &World| num(w, w.all("Bush")[0], "plant.health.left");
    let before = left(&game.w);
    assert!((0..12).all(|_| game.w.tick(&[])));
    assert!(left(&game.w) < before && game.w.live_tasks() == 1, "{} {before}", left(&game.w));
    assert_eq!(told(&mut game.w), Vec::<String>::new())
}

/// Whether something is private says nothing about who it is. So it can move to another file and be public there, because this one
/// still needs it, and all of that in one save.
#[test]
fn whoever_moves_can_hide_or_show_in_the_same_save() {
    let roots = "part Roots { depth = 1 }\n";
    let plant = "part Plant {
    private roots: Roots
    function grow() { roots.depth += 1 }
}
";
    let farm = "object Farm {
    plant: Plant
    on update { start tend() }
    task tend() {
        plant.grow()
        wait 1s
    }
}
";
    let main = |uses: &str| format!("{uses}{farm}");
    let one = files(&[("main.jk", &main("use crops\n")), ("crops.jk", &format!("private {roots}{plant}"))]);
    let two = |roots: &str| {
        files(&[
            ("main.jk", &main("use roots\nuse crops\n")),
            ("roots.jk", roots),
            ("crops.jk", &format!("use roots\n{plant}")),
        ])
    };
    let mut game = Both::new(&one, &["Farm"]);
    game.go_on(10);
    for f in [&two(roots), &one, &two(roots), &two(&roots.replace("part", "// moved\npart")), &one] {
        game.goes_on_in(f);
        game.go_on(5)
    }
    assert_eq!(num(&game.w, game.first, "plant.roots.depth"), 36.0);
    // it cannot stay private there, because it is needed here
    let why = game.refuses(&two(&format!("private {roots}"))).message;
    assert_eq!(why, "Roots is private in roots.jk, so only that file can use it");
    // and if something else changes at the same time, nobody can be certain that this is still the same one
    let why = game.refuses(&two(&roots.replace("depth = 1", "depth = 2"))).message;
    let how = "Save the move by itself first, and the change after that";
    assert_eq!(why, format!("Roots in crops.jk has become Roots in roots.jk, and is not the same any more. {how}"));
    game.go_on(5)
}

/// Two files have a part and an object of the same name, and one of them hides its own. So a third file can only mean the other
/// one. If the two change places in that, the same text means somebody else, although the two look the same. That is another
/// program, exactly as if the third file had said which one it means. And a running game treats it like that as well.
#[test]
fn if_two_files_change_places_in_hiding_a_name_means_the_other_one() {
    let one = "HIDDEN part Glow { left = 5 }
HIDDEN object Spark { n = 0
    body: Body(radius: 1m)
    glow: Glow }
";
    let user = |f: &str| format!("object In{f} {{ glow: Glow\n    spark: Spark? }}\n");
    let file = |hides: bool, f: &str| {
        (format!("{f}.jk"), one.replace("HIDDEN ", if hides { "private " } else { "" }) + &user(f))
    };
    // The main file only says what the host calls the second Spark, so that this never changes. A third file has these in it. Each
    // game is there twice: `Glow` and `Spark` are those from a.jk, or those from b.jk. And the same said with words: nobody hides
    // anything, and the others have other names
    let main = ("main.jk".to_string(), "use a\nuse b with Spark as BSpark\nuse c\nobject Main { }\n".to_string());
    let games = |all: &[&str]| {
        let things = |(i, code): (usize, &&str)| {
            format!("object Third{i} {{\n    n = 0\n    {}\n}}\n", code.replace("; ", "\n    "))
        };
        let things: String = all.iter().enumerate().map(things).collect();
        let game = |uses: String, a: bool, b: bool| {
            let c = format!("{uses}{things}part Lamp {{ glow: Glow }}\n");
            Files(vec![main.clone(), file(a, "a"), file(b, "b"), ("c.jk".into(), c)])
        };
        let hides = [(false, true), (true, false)].map(|(a, b)| game("use a\nuse b\n".into(), a, b));
        let other = " with Glow as OtherGlow, Spark as OtherSpark\n";
        let said =
            [format!("use a\nuse b{other}"), format!("use a{other}use b\n")].map(|uses| game(uses, false, false));
        (hides, said)
    };
    let fields = [
        ("glow: Glow", "glow"),
        ("glow: Glow?", "glow"),
        ("glows: list of Glow", "glows"),
        ("spark: Spark?", "spark"),
        ("sparks: list of Spark", "sparks"),
        ("lamp: Lamp", "lamp.glow"),
    ];
    let code = [
        "on update { n = all(Glow).count }",
        "on update { for each g in all(Glow) { g.left -= 1 } }",
        "on update { n = all(Spark).count }",
        "on update { for each s in all(Spark) { s.n += 1 } }",
        "on update { if n < 2 { n += 1; make Spark(n: 3) } }",
        "function f(g: Glow) { g.left = 0 }",
        "function f(s: Spark?) { if s { s.n = 0 } }",
        "task t(s: Spark) { needs s; wait 1s }",
        "body: Body(radius: 1m); on touch(s: Spark) { s.n += 1 }",
        "body: Body(radius: 1m); on touch(g: Glow) { g.left += 1 }",
    ];
    for one in fields.iter().map(|f| f.0).chain(code) {
        let (hides, said) = games(&[one]);
        for (f, said) in hides.iter().zip(&said) {
            let (is, want) = (program(f), program(said));
            assert_eq!((is.id, c::write(&is, "")), (want.id, c::write(&want, "")), "{one}")
        }
        assert_ne!(program(&hides[0]).id, program(&hides[1]).id, "{one}")
    }

    // A game that runs, and the same with words. Whatever becomes of the one becomes of the other. A field cannot come to lead to
    // somebody else
    for (i, (one, field)) in fields.into_iter().enumerate() {
        let (hides, said) = games(&[one]);
        let (now, next) = (i % 2, 1 - i % 2);
        let mut game = Both::of([&hides[now], &said[now]], &["Third0", "Ina", "Inb", "Spark", "BSpark"]);
        game.go_on(3);
        let (sort, files) = (if one.contains("park") { "Spark" } else { "Glow" }, ["a.jk", "b.jk"]);
        let change = format!("{sort} in {} to {sort} in {}", files[now], files[next]);
        for next in [&hides[next], &said[next]] {
            let why = game.refuses(next);
            let want = format!("Third0.{field} changed from {change}, which needs a migration");
            assert_eq!((why.message, why.code), (want, false), "{one}");
            game.go_on(4)
        }
    }
    // code can, and here is all of it at once, there and back
    let (hides, said) = games(&code);
    let kinds: Vec<String> = (0..code.len()).map(|i| format!("Third{i}")).collect();
    let kinds: Vec<&str> = kinds.iter().map(|k| &k[..]).chain(["Ina", "Inb", "Spark", "BSpark"]).collect();
    let mut game = Both::of([&hides[0], &said[0]], &kinds);
    for next in [1, 0, 1] {
        game.go_on(3);
        game.w.reload(&hides[next]).unwrap();
        game.twin.reload(&said[next]).unwrap();
        game.go_on(12)
    }

    // What that means in a game: everybody who is meant loses one in each tick, and another 100 in each turn of the task
    let count = "object Third {
    n = 0
    on update {
        for each g in all(Glow) { g.left -= 1 }
        if n == 0 {
            n = 1
            make Spark
            start go_on()
        }
    }
    task go_on() {
        while true {
            for each g in all(Glow) { g.left -= 100 }
            wait 1ms
        }
    }
}
";
    let main = "use a\nuse b with Spark as BSpark\nuse c\nobject Main { }\n".to_string();
    let game = |a: bool, b: bool| {
        let c = "use a\nuse b\n".to_string() + count;
        Files(vec![("main.jk".into(), main.clone()), file(a, "a"), file(b, "b"), ("c.jk".into(), c)])
    };
    let mut w = world(&game(false, true));
    ["Third", "Ina", "Inb", "Spark", "BSpark"].iter().for_each(|k| _ = w.spawn(k, k, 0).unwrap());
    let look = |w: &World| {
        let left = ["Ina", "Inb"].map(|k| num(w, w.all(k)[0], "glow.left"));
        (left, ["Spark", "BSpark"].map(|k| w.all(k).len()))
    };
    assert!(w.tick(&[]));
    assert_eq!(look(&w), ([-96.0, 5.0], [2, 1]));
    w.reload(&game(true, false)).unwrap();
    assert!(w.tick(&[]) && w.tick(&[]));
    // Every turn that begins now means the others. The task ends in the code that it began with, where the name means what it did
    assert_eq!(look(&w), ([-296.0, 3.0], [2, 1]));
    // the next task is in the new code
    let third = w.all("Third")[0];
    assert!(w.set(third, "n", Value::Num(0.0)) && w.tick(&[]));
    assert_eq!(look(&w), ([-296.0, -98.0], [2, 2]));
    assert_eq!(told(&mut w), Vec::<String>::new())
}

/// What code can do with something of an object or a part, by the place of that one among all.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Sort {
    Number,
    Tuning,
    Link(usize),
    Part(usize),
    Parts(usize),
    Links(usize),
    /// A function that gives back a link, a number or nothing, and a task.
    Gives(usize),
    Counts,
    Does,
    Task,
}
/// An object or a part in a random game.
struct Thing {
    file: usize,
    is_object: bool,
    /// Whether it is for lists, so that it can only have numbers, links and functions.
    is_plain: bool,
    has: Vec<Sort>,
}
/// Code in a file uses an object or a part as a whole, or something in one.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Use {
    file: usize,
    of: usize,
    what: Option<usize>,
}
/// A game of three files, and everything that one of them uses, written down while the code is made. So nobody has to ask the
/// compiler for it.
struct Made {
    all: Vec<Thing>,
    /// Code of a thing, behind everything else in it.
    code: Vec<String>,
    /// Names that a file gives to others.
    aliases: Vec<(usize, usize)>,
    uses: Vec<Use>,
}
const FILES: usize = 3;
impl Made {
    fn new(r: &mut Rng) -> Made {
        let mut all: Vec<Thing> = vec![];
        for i in 0..9 {
            // three parts for lists, three others, and three objects
            let (is_plain, is_object) = (i < 3, i >= 6);
            let numbers = |r: &mut Rng| vec![Sort::Number; 1 + r.below(2)];
            let mut has = numbers(r);
            has.extend((0..r.below(3)).map(|_| Sort::Link(6 + r.below(3))));
            if has.iter().any(|s| matches!(s, Sort::Link(_))) && !is_plain {
                let Some(Sort::Link(to)) = has.last().copied() else { unreachable!() };
                has.push(Sort::Gives(to))
            }
            if r.below(2) == 0 {
                has.push(Sort::Counts)
            }
            if !is_plain {
                has.extend([Sort::Tuning, Sort::Does, Sort::Task].into_iter().filter(|_| r.below(2) == 0));
                has.extend((0..r.below(3)).map(|_| Sort::Parts(r.below(3))));
                has.extend((0..r.below(2)).map(|_| Sort::Links(6 + r.below(3))))
            }
            all.push(Thing { file: r.below(FILES), is_object, is_plain, has })
        }
        // every part that is a field is one in one place, so that it is always clear which one is meant
        for i in 3..6 {
            let to = i + 1 + r.below(8 - i);
            all[to].has.push(Sort::Part(i))
        }
        let mut made = Made { all, code: vec![String::new(); 9], aliases: vec![], uses: vec![] };
        for f in 0..FILES {
            let others: Vec<usize> = (0..9).filter(|i| made.all[*i].file != f).collect();
            made.aliases.extend(others.into_iter().filter(|_| r.below(4) == 0).map(|i| (f, i)))
        }
        for i in 0..9 {
            // what stands in the fields is used as well
            for sort in made.all[i].has.clone() {
                if let Sort::Link(k) | Sort::Links(k) | Sort::Part(k) | Sort::Parts(k) = sort {
                    made.uses(made.all[i].file, k, None)
                }
            }
            for _ in 0..if made.all[i].is_plain { 0 } else { 2 + r.below(4) } {
                let walk = made.walk(i, r);
                let n = made.code[i].matches("function go").count();
                made.code[i] += &format!("    function go{n}() {{\n        let sum = 0\n{walk}    }}\n")
            }
        }
        made
    }
    fn uses(&mut self, file: usize, of: usize, what: Option<usize>) {
        self.uses.push(Use { file, of, what })
    }
    /// What this file calls a thing.
    fn name(&self, file: usize, i: usize) -> String {
        if self.aliases.contains(&(file, i)) { format!("Other{i}") } else { format!("T{i}") }
    }
    /// Code that begins somewhere and goes from one thing to the next, straight on or by way of a local.
    fn walk(&mut self, at: usize, r: &mut Rng) -> String {
        let file = self.all[at].file;
        let (mut code, mut open, mut locals) = (String::new(), 0, 0);
        let mut put = |line: String, opens: bool| {
            code += &format!("        {line}\n");
            open += opens as usize
        };
        let (mut now, mut path) = match r.below(3) {
            0 => {
                let k = 3 + r.below(6);
                self.uses(file, k, None);
                put(format!("for each v in all({}) {{", self.name(file, k)), true);
                (k, "v".to_string())
            }
            1 => {
                let k = 6 + r.below(3);
                self.uses(file, k, None);
                // some of its values are given
                let numbers = self.all[k].has.iter().enumerate().filter(|h| matches!(h.1, Sort::Number | Sort::Tuning));
                let given: Vec<usize> = numbers.map(|h| h.0).filter(|_| r.below(3) == 0).collect();
                given.iter().for_each(|m| self.uses(file, k, Some(*m)));
                let given: Vec<String> = given.iter().map(|m| format!("m{k}_{m}: 2")).collect();
                put(format!("let v = make {}({})", self.name(file, k), given.join(", ")), false);
                (k, "v".to_string())
            }
            _ => (at, "self".to_string()),
        };
        for _ in 0..5 {
            // the whole one is destroyed, or only looked at
            let is_local = path != "self" && !path.contains(['.', '[']);
            if is_local && !self.all[now].is_plain && r.below(8) == 0 {
                if r.below(2) == 0 {
                    self.uses(file, now, None);
                    put(format!("destroy {path}"), false)
                } else {
                    put(format!("if {path} == {path} {{ sum += 1 }}"), false)
                }
                break;
            }
            let m = r.below(self.all[now].has.len());
            let sort = self.all[now].has[m];
            self.uses(file, now, Some(m));
            let to = format!("{path}.m{now}_{m}");
            locals += 1;
            let v = format!("v{locals}");
            let next = match sort {
                Sort::Number => {
                    put([format!("sum += {to}"), format!("{to} = 1"), format!("{to} += 2")][r.below(3)].clone(), false);
                    break;
                }
                Sort::Tuning => {
                    put(format!("sum += {to}"), false);
                    break;
                }
                Sort::Counts => {
                    put([format!("sum += {to}()"), format!("{to}()")][r.below(2)].clone(), false);
                    break;
                }
                Sort::Does => {
                    put(format!("{to}(1)"), false);
                    break;
                }
                Sort::Task => {
                    put([format!("start {to}()"), format!("stop {to}")][r.below(2)].clone(), false);
                    break;
                }
                Sort::Link(k) | Sort::Gives(k) => {
                    let call = if matches!(sort, Sort::Gives(_)) { "()" } else { "" };
                    put(format!("let {v} = {to}{call}"), false);
                    put(format!("if {v} {{"), true);
                    (k, v)
                }
                Sort::Part(k) if r.below(2) == 0 => (k, to),
                Sort::Part(k) => {
                    put(format!("let {v} = {to}"), false);
                    (k, v)
                }
                Sort::Links(k) => match r.below(4) {
                    0 => {
                        put([format!("sum += {to}.count"), format!("{to}.clear()")][r.below(2)].clone(), false);
                        break;
                    }
                    _ => {
                        put(format!("for each {v} in {to} {{"), true);
                        (k, v)
                    }
                },
                Sort::Parts(k) => match r.below(6) {
                    0 => {
                        put(format!("sum += {to}.count"), false);
                        break;
                    }
                    // parts belong to their list, so this makes them or throws them away
                    1 => {
                        self.uses(file, k, None);
                        put([format!("{to}.resize(2)"), format!("{to}.clear()")][r.below(2)].clone(), false);
                        break;
                    }
                    2 => {
                        self.uses(file, k, None);
                        self.uses(file, k, Some(0));
                        put(format!("{to}.add({}(m{k}_0: 1))", self.name(file, k)), false);
                        break;
                    }
                    3 => {
                        put(format!("let {v} = {to}[0]"), false);
                        (k, v)
                    }
                    4 => (k, format!("{to}[0]")),
                    _ => {
                        put(format!("for each {v} in {to} {{"), true);
                        (k, v)
                    }
                },
            };
            (now, path) = next
        }
        // the last step has to be in the code as well
        if path.contains(['.', '[']) {
            put(format!("let last = {path}"), false)
        }
        code + &"        }\n".repeat(open)
    }
    /// The text of the game, with these things and what is in them private.
    fn files(&self, hidden: &[(usize, Option<usize>)]) -> Files {
        let word = |i: usize, m: Option<usize>| if hidden.contains(&(i, m)) { "private " } else { "" };
        let thing = |i: usize| {
            let t = &self.all[i];
            let name = |k: usize| self.name(t.file, k);
            let sort = if t.is_object { "object" } else { "part" };
            let mut out = format!("{}{sort} T{i} {{\n", word(i, None));
            for (m, sort) in t.has.iter().enumerate() {
                let (word, own) = (word(i, Some(m)), format!("m{i}_{m}"));
                let link = |k: usize| t.has.iter().position(|s| *s == Sort::Link(k)).unwrap();
                out += "    ";
                out += &match *sort {
                    Sort::Number => format!("{word}{own} = {m}"),
                    Sort::Tuning => format!("tuning {{ {word}{own} = 1 }}"),
                    Sort::Link(k) => format!("{word}{own}: {}?", name(k)),
                    Sort::Part(k) => format!("{word}{own}: {}", name(k)),
                    Sort::Parts(k) | Sort::Links(k) => format!("{word}{own}: list of {}", name(k)),
                    Sort::Gives(k) => format!("{word}function {own}() {{ return m{i}_{} }}", link(k)),
                    Sort::Counts => format!("{word}function {own}() {{ return m{i}_0 }}"),
                    Sort::Does => format!("{word}function {own}(by: number) {{ m{i}_0 += by }}"),
                    Sort::Task => format!("{word}task {own}() {{ wait 1s }}"),
                };
                out += "\n"
            }
            out + &self.code[i] + "}\n"
        };
        let text = |f: usize| {
            let uses = (0..FILES).filter(|g| *g != f).map(|g| {
                let names = self.aliases.iter().filter(|a| a.0 == f && self.all[a.1].file == g);
                let names: Vec<String> = names.map(|(_, i)| format!("T{i} as Other{i}")).collect();
                let with = if names.is_empty() { String::new() } else { format!(" with {}", names.join(", ")) };
                format!("use f{g}{with}\n")
            });
            let all = (0..9).filter(|i| self.all[*i].file == f).map(thing);
            // a file with nothing in it is not one
            uses.chain(all).chain([format!("part Rest{f} {{ }}\n")]).collect::<String>()
        };
        Files((0..FILES).map(|f| (format!("f{f}.jk"), text(f))).collect())
    }
    /// Why each use of something private is refused, and in which file that is.
    fn refused(&self, hidden: &[(usize, Option<usize>)]) -> Vec<(usize, String)> {
        let is_hidden = |i: usize, m: Option<usize>| hidden.contains(&(i, m));
        let why = |i: usize, name: String| {
            format!("{name} is private in f{}.jk, so only that file can use it", self.all[i].file)
        };
        let one = |u: &Use| {
            let whole = is_hidden(u.of, None);
            let what = u.what.filter(|m| !whole && is_hidden(u.of, Some(*m)));
            (self.all[u.of].file != u.file && (whole || what.is_some()))
                .then(|| (u.file, why(u.of, what.map_or(format!("T{}", u.of), |m| format!("m{}_{m}", u.of)))))
        };
        // The main file can say what the host calls an object. Nobody else can call something private anything
        let alias = |(f, i): &(usize, usize)| {
            (is_hidden(*i, None) && !(*f == 0 && self.all[*i].is_object)).then(|| (*f, why(*i, format!("T{i}"))))
        };
        self.uses.iter().filter_map(one).chain(self.aliases.iter().filter_map(alias)).collect()
    }
}
/// Code that nobody would write goes from one thing to the next in every way there is. For each name of the game, only that one
/// is private once, and then many of them are at random. It is known what each file uses, so it is also known whether the game
/// has to be refused, in which file, and because of whom.
#[test]
fn whatever_way_code_takes_it_never_gets_to_something_private() {
    let mut r = Rng(0x2545_f491_4f6c_dd1d);
    let (mut same, mut refused, mut uses) = (0, 0, 0);
    let games = std::env::var("GAMES").ok().and_then(|n| n.parse().ok()).unwrap_or(50);
    for _ in 0..games {
        let made = Made::new(&mut r);
        let open = program(&made.files(&[]));
        let was = c::write(&open, "");
        let every: Vec<(usize, Option<usize>)> = (0..9)
            .flat_map(|i| std::iter::once(None).chain((0..made.all[i].has.len()).map(Some)).map(move |m| (i, m)))
            .collect();
        let mut all: Vec<Vec<_>> = every.iter().map(|e| vec![*e]).collect();
        all.extend((0..12).map(|i| every.iter().filter(|_| r.below(3 + 5 * i) == 0).copied().collect()));
        for hidden in all {
            let (f, want) = (made.files(&hidden), made.refused(&hidden));
            match check(&f) {
                Ok(p) => {
                    assert!(want.is_empty(), "{hidden:?} should be refused because of {want:?}: {f:?}");
                    assert_eq!((p.id, c::write(&p, "")), (open.id, was.clone()), "{hidden:?}: {f:?}");
                    same += 1
                }
                Err(e) => {
                    let is_it =
                        |(file, why): &(usize, String)| e.file == format!("f{file}.jk") && e.message.contains(why);
                    assert!(want.iter().any(is_it), "{hidden:?}: {e:?}, and not one of {want:?}: {f:?}");
                    refused += 1
                }
            }
        }
        uses += made.uses.iter().filter(|u| made.all[u.of].file != u.file).count()
    }
    println!(
        "{games} games with {uses} uses of something in another file: {same} times the same, {refused} times refused"
    );
    assert!(games < 50 || same > 1500 && refused > 800)
}
