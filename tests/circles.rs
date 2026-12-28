//! Functions that call themselves, over others or not. Every call of one is a turn, and at most 64 of them can be inside of
//! each other. Who counts follows from who calls whom, and from nothing else. So a step stops at the same call, in whatever
//! order somebody has written down the functions, the objects and the parts.
#[path = "model/mod.rs"]
#[allow(dead_code)]
mod model;
use juke::{Link, Options, Speed, Value, World, check::check, ir::Program};
use model::{Cell, Id, Model, pair::Pair};
use std::collections::BTreeSet;

/// Who calls whom, as in `a:bc` for "a calls b and c", and who calls itself, worked out by hand. Everything begins with a,
/// and of those that a function calls, only the first one is ever called for real.
const CALLS: [(&str, &str); 14] = [
    ("a:b b:c c:", ""),
    ("a:a", "a"),
    ("a:b b:a", "ab"),
    // the whole way round, and a shorter one
    ("a:bc b:c c:a", "abc"),
    ("a:bd b:c c:d d:a", "abcd"),
    ("a:b b:cd c:a d:c", "abcd"),
    ("a:b b:c c:da d:b", "abcd"),
    // two circles that have somebody in common
    ("a:bc b:a c:a", "abc"),
    ("a:ba b:ba", "ab"),
    // two circles, and one of them leads to the other
    ("a:b b:ac c:d d:c", "abcd"),
    // whoever only leads to a circle, is only called from one, or stands between two, is not in it
    ("a:b b:c c:b", "bc"),
    ("a:b b:c c:db d:", "bc"),
    ("a:bc b:a c:", "ab"),
    ("a:bc b:a c:d d:d", "abd"),
];
type Calls = Vec<(char, Vec<char>)>;
fn read(calls: &str) -> Calls {
    calls.split(' ').map(|f| (f.chars().next().unwrap(), f.chars().skip(2).collect())).collect()
}
/// Every order that there is of so many.
fn orders(n: usize) -> Vec<Vec<usize>> {
    let Some(last) = n.checked_sub(1) else { return vec![vec![]] };
    let at = |o: Vec<usize>, i: usize| [&o[..i], &[last], &o[i..]].concat();
    orders(last).into_iter().flat_map(|o| (0..n).map(move |i| at(o.clone(), i))).collect()
}
/// An object with these functions in this order. Its event comes first or last.
fn object(name: &str, calls: &Calls, order: &[usize], event_first: bool) -> String {
    let function = |(f, to): &(char, Vec<char>)| {
        let call = |(i, g): (usize, &char)| match i {
            0 => format!("        if k > 0 {{ {g}(k - 1) }}\n"),
            _ => format!("        if k < 0 {{ {g}(k) }}\n"),
        };
        let all: String = to.iter().enumerate().map(call).collect();
        format!("    function {f}(k: number) {{\n        seen += 1\n{all}    }}\n")
    };
    let mut all: Vec<String> = order.iter().map(|i| function(&calls[*i])).collect();
    let event = "    on update {\n        for each turn in 1 to spend { }\n        a(deep)\n        done += 1\n    }\n";
    all.insert(if event_first { 0 } else { all.len() }, event.into());
    format!("object {name} {{\n    spend = 0\n    deep = 0\n    seen = 0\n    done = 0\n{}}}\n", all.concat())
}
fn program(src: &str) -> Program {
    check(src).unwrap_or_else(|e| panic!("line {}: {}\n{src}", e.at.line, e.message))
}
/// The names of all functions that are known to call themselves.
fn known(p: &Program) -> BTreeSet<&str> {
    p.funs.iter().filter(|f| f.facts.calls_itself).map(|f| &*f.name).collect()
}

/// A game in the model and compiled, with somebody of every kind.
struct Game {
    pair: Pair,
    all: Vec<(Id, Link)>,
    /// What went wrong in the last tick.
    said: Vec<String>,
}
impl Game {
    fn new(src: &str, kinds: &[String], speed: Speed) -> Game {
        let world = World::new(src, Options { speed, ..Default::default() });
        let world = world.unwrap_or_else(|e| panic!("line {}: {}\n{src}", e.line, e.message));
        let mut pair = Pair { model: Model::new(program(src), 60), world };
        let all = kinds.iter().map(|k| (pair.model.spawn(k, k), pair.world.spawn(k, k, 0).unwrap())).collect();
        Game { pair, all, said: vec![] }
    }
    fn set(&mut self, who: usize, field: &str, v: usize) {
        let ((a, b), v) = (self.all[who], v as f32);
        let kind = self.pair.model.objects().iter().find(|o| o.id == a).unwrap().kind;
        let c = self.pair.model.column(kind, field);
        self.pair.model.obj_mut(a).cells[c] = Cell::Num(v);
        assert!(self.pair.world.set(b, field, Value::Num(v)))
    }
    /// One tick, the same in both. Gives back who has come to the end of its turn.
    fn tick(&mut self) -> Vec<bool> {
        let done = |g: &Game| g.all.iter().map(|x| g.pair.world.get(x.1, "done")).collect::<Vec<_>>();
        let before = done(self);
        self.pair.model.tick();
        assert!(self.pair.world.tick(&[]));
        self.said = self.pair.model.messages.clone();
        self.pair.compare().unwrap();
        done(self).iter().zip(before).map(|(now, before)| *now != before).collect()
    }
}

#[test]
fn everybody_in_a_circle_counts() {
    for (calls, itself) in CALLS {
        let calls = read(calls);
        for order in orders(calls.len()) {
            for event_first in [true, false] {
                let src = object("Ant", &calls, &order, event_first);
                let names: Vec<String> = itself.chars().map(|f| format!("Ant.{f}")).collect();
                assert_eq!(known(&program(&src)), names.iter().map(|n| &**n).collect(), "{src}")
            }
        }
    }
}

#[test]
fn a_step_stops_at_the_same_call_in_every_order() {
    for (calls, itself) in CALLS {
        let calls = read(calls);
        // whoever has its turn, one inside of the other, if the first call is with this `k`, and only those who count
        let counted = |k: usize| -> Vec<char> {
            let next = |f: &char| calls.iter().find(|c| c.0 == *f).unwrap().1.first().copied();
            let way = std::iter::successors(Some('a'), next).take(k + 1);
            way.filter(|f| itself.contains(*f)).collect()
        };
        let most = (0..200).rev().find(|k| counted(*k).len() <= 64).unwrap();
        let orders = orders(calls.len());
        let kinds: Vec<String> = (0..orders.len()).map(|i| format!("Ant{i}")).collect();
        let one = |i: usize| object(&kinds[i], &calls, &orders[i], i % 2 == 0);
        let src: String = (0..kinds.len()).map(one).collect();
        // with four functions there are so many kinds that it would take long to optimize them
        for speed in [Speed::Edit, Speed::Play].into_iter().take(if calls.len() < 4 { 2 } else { 1 }) {
            let mut game = Game::new(&src, &kinds, speed);
            let everybody = |game: &mut Game, field, v| (0..kinds.len()).for_each(|i| game.set(i, field, v));
            everybody(&mut game, "deep", most);
            assert_eq!(game.tick(), vec![true; kinds.len()], "{most} in\n{src}");
            assert!(game.said.is_empty());
            if most < 199 {
                everybody(&mut game, "deep", most + 1);
                assert_eq!(game.tick(), vec![false; kinds.len()], "{most} and one more in\n{src}");
                // everybody is told the same about the same function, wherever that stands
                let f = counted(most + 1)[64];
                assert_eq!(game.said.len(), kinds.len());
                for (kind, said) in kinds.iter().zip(&game.said) {
                    let line = said.strip_prefix(&format!("{kind}.update stopped at line "));
                    let line = line.and_then(|l| l.strip_suffix(": Too many nested calls")).expect(said);
                    let line = src.lines().nth(line.parse::<usize>().unwrap() - 1).unwrap();
                    assert!(line.starts_with(&format!("    function {f}(")), "{said} {line}")
                }
            }
            // each of them is a turn, and a step has a million. One after the other, because a whole tick has only four
            everybody(&mut game, "deep", 0);
            for i in 0..kinds.len() {
                let left = 1_000_000 - counted(10).len();
                game.set(i, "deep", 10);
                for (spend, passes) in [(left, true), (left + 1, false)] {
                    game.set(i, "spend", spend);
                    assert_eq!(game.tick()[i], passes, "{} with {spend} turns before in\n{src}", kinds[i])
                }
                game.set(i, "deep", 0);
                game.set(i, "spend", 0)
            }
        }
    }
}

/// A circle over a part, over links and over two kinds of objects: Fox.bite, Life.hurt, Hen.cry. If the fox only knows hens,
/// it is only the life of a hen that is in it. If it knows anybody who has a life, it can bite a fox as well.
#[test]
fn over_objects_and_parts() {
    let part =
        "part Life {\n    hen: Hen?\n    function hurt(k: number) { if k > 0 { if hen { hen.cry(k - 1) } } }\n}\n";
    let hen = "object Hen {\n    life: Life\n    fox: Fox?\n    function cry(k: number) { if k > 0 { if fox { fox.bite(k - 1) } } }\n}\n";
    let bites = [("Hen", "prey.life", "Fox.bite Hen.cry Hen.life.hurt")];
    let bites = bites.into_iter().chain([("Life", "prey", "Fox.bite Fox.life.hurt Hen.cry Hen.life.hurt")]);
    for (prey, whom, itself) in bites {
        let functions = [
            "    on update {\n        look(deep)\n        done += 1\n    }\n".to_string(),
            "    function look(k: number) { bite(k) }\n".into(),
            format!("    function bite(k: number) {{ if k > 0 {{ if prey {{ {whom}.hurt(k - 1) }} }} }}\n"),
        ];
        for (i, order) in orders(3).into_iter().enumerate() {
            let inside: String = orders(3)[i].iter().map(|i| &*functions[*i]).collect();
            let fox =
                format!("object Fox {{\n    life: Life\n    prey: {prey}?\n    deep = 0\n    done = 0\n{inside}}}\n");
            let src: String = order.iter().map(|i| [part, hen, &fox][*i]).collect();
            assert_eq!(known(&program(&src)), itself.split(' ').collect(), "{src}");
            let mut game = Game::new(&src, &["Fox".into(), "Hen".into()], Speed::Edit);
            let [(fox, bit), (hen, clucks)] = game.all[..] else { unreachable!() };
            for (who, link, field, to, link_to) in [
                (fox, bit, "prey", hen, clucks),
                (hen, clucks, "fox", fox, bit),
                (hen, clucks, "life.hen", hen, clucks),
            ] {
                let kind = game.pair.model.objects().iter().find(|o| o.id == who).unwrap().kind;
                let c = game.pair.model.column(kind, field);
                game.pair.model.obj_mut(who).cells[c] = Cell::Link(to);
                assert!(game.pair.world.set(link, field, Value::Link(link_to)), "{field}")
            }
            for (deep, passes) in [(63, true), (64, false)] {
                game.set(0, "deep", deep);
                assert_eq!(game.tick()[0], passes, "{deep} in\n{src}")
            }
        }
    }
}
