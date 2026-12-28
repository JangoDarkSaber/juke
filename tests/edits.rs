//! Random edits of a game that is running, one after the other. Whatever was there before has to keep its value, and whatever
//! is new has to begin as the code says, for every object and in every list. What that is, is worked out here in the simplest
//! way that there is. `GAMES=100` plays more of them.
use juke::{Event, Link, Options, Speed, Value, World};
use std::collections::{BTreeMap, BTreeSet};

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
    fn number(&mut self) -> f32 {
        self.below(4000) as f32 / 8.0 - 250.0
    }
}
/// The fields of an object or a part, with what the code says that they begin with. The first letter of a name says what is
/// in there, so an edit never turns a number into something else.
type Fields = Vec<(String, f32)>;
type Values = BTreeMap<String, Value>;
fn begins(field: &(String, f32)) -> Value {
    match &field.0[..1] {
        "b" => Value::Bool(field.1 != 0.0),
        "l" => Value::Link(Link(0)),
        _ => Value::Num(field.1),
    }
}
fn written(fields: &Fields) -> String {
    let one = |f: &(String, f32)| match begins(f) {
        Value::Bool(b) => format!("    {} = {b}\n", f.0),
        Value::Link(_) => format!("    {}: Box?\n", f.0),
        _ => format!("    {} = {}\n", f.0, f.1),
    };
    fields.iter().map(one).collect()
}
/// A version of the game.
#[derive(Clone)]
struct Version {
    state: Fields,
    tuning: Fields,
    part: Fields,
    /// What an object can call out, and what it is then under the spell of. Only the code knows them, and it can forget one
    /// while the spell still lasts.
    names: Vec<String>,
    grows: usize,
    others: usize,
}
impl Version {
    fn text(&self) -> String {
        let Version { state, tuning, part, names, grows, .. } = self;
        let tuning = if tuning.is_empty() { String::new() } else { format!("tuning {{\n{}}}\n", written(tuning)) };
        let one = |(i, n): (usize, &String)| {
            format!("        if order == {} {{ cue(\"{n}\")\n haste.add(\"{n}\", 2, 1000s) }}\n", i + 1)
        };
        let calls: String = names.iter().enumerate().map(one).collect();
        let others: String = (0..self.others).map(|i| format!("object Other{i} {{\n    n = {i}\n}}\n")).collect();
        format!(
            "{}part Piece {{\n{}}}\nobject Box {{\n{tuning}{}    pieces: list of Piece\n    weights: list of number\n    age = 0\n    \
             order = 0\n    haste: Boost\n    speed = 1\n    on update {{\n        age += {grows}\n{calls}        order = 0\n        \
             speed = haste.amount()\n    }}\n}}\n",
            if grows % 2 == 0 { others.clone() } else { String::new() },
            written(part),
            written(state),
        ) + if grows % 2 == 0 { "" } else { &others }
    }
    /// A few changes of all kinds.
    fn edited(&self, r: &mut Rng, names: &mut usize) -> Version {
        let mut new = self.clone();
        if r.one_in(2) {
            // one name goes, or comes back, or changes its place
            let name = format!("name {}", r.below(8));
            match new.names.iter().position(|n| *n == name) {
                Some(i) => _ = new.names.remove(i),
                None => new.names.insert(r.below(new.names.len() + 1), name),
            }
        }
        for _ in 0..1 + r.below(3) {
            let what = r.below(3);
            let all = [&mut new.state, &mut new.tuning, &mut new.part].into_iter().nth(what).unwrap();
            match r.below(8) {
                0..3 => {
                    *names += 1;
                    let letter = if what == 1 { "t" } else { ["n", "n", "b", "l"][r.below(4)] };
                    let first = if letter == "b" { r.below(2) as f32 } else { r.number() };
                    let at = r.below(all.len() + 1);
                    all.insert(at, (format!("{letter}{names}"), first))
                }
                // a part has to have something in it
                3 if all.len() > 1 => _ = all.remove(r.below(all.len())),
                4 if !all.is_empty() => {
                    let n = r.below(all.len());
                    let one = &mut all[n];
                    one.1 = if one.0.starts_with('b') { 1.0 - one.1 } else { r.number() }
                }
                5 if !all.is_empty() => {
                    let (a, b) = (r.below(all.len()), r.below(all.len()));
                    all.swap(a, b)
                }
                6 => new.others = r.below(4),
                _ => new.grows = 1 + r.below(5),
            }
        }
        new
    }
}
/// What has to be in an object.
struct Expected {
    link: Link,
    state: Values,
    /// The value, and whether it is the object's own.
    tuning: BTreeMap<String, (f32, bool)>,
    pieces: Vec<Values>,
    weights: Vec<f32>,
    age: f32,
    /// Each of them doubles the speed, and the same one does it only once.
    spells: BTreeSet<String>,
}
/// The rule for an edit: what is still there stays, and what is new begins.
fn change(values: &mut Values, fields: &Fields) {
    values.retain(|name, _| fields.iter().any(|f| f.0 == *name));
    fields.iter().for_each(|f| _ = values.entry(f.0.clone()).or_insert(begins(f)))
}
impl Expected {
    fn new(link: Link, v: &Version) -> Expected {
        let mut new = Expected {
            link,
            state: Values::new(),
            tuning: BTreeMap::new(),
            pieces: vec![],
            weights: vec![],
            age: 0.0,
            spells: BTreeSet::new(),
        };
        new.edit(v);
        new
    }
    fn edit(&mut self, v: &Version) {
        change(&mut self.state, &v.state);
        self.pieces.iter_mut().for_each(|p| change(p, &v.part));
        self.tuning.retain(|name, now| now.1 && v.tuning.iter().any(|t| t.0 == *name));
        v.tuning.iter().for_each(|(name, first)| _ = self.tuning.entry(name.clone()).or_insert((*first, false)))
    }
    fn compare(&self, w: &World, v: &Version, all: &[Link]) {
        assert_eq!(w.get(self.link, "age"), Some(Value::Num(self.age)));
        assert_eq!(
            w.get(self.link, "speed"),
            Some(Value::Num(2f32.powi(self.spells.len() as i32))),
            "{:?}",
            self.spells
        );
        for (name, _) in &v.state {
            // a link to somebody who has gone leads to nobody
            let there = |v: Value| {
                if let Value::Link(l) = v
                    && !all.contains(&l)
                {
                    Value::Link(Link(0))
                } else {
                    v
                }
            };
            assert_eq!(w.get(self.link, name).map(there), Some(there(self.state[name])), "{name}")
        }
        for (name, _) in &v.tuning {
            assert_eq!(w.tuning(self.link, name), Some(self.tuning[name]), "{name}")
        }
        for (name, _) in &v.part {
            let want: Vec<Value> = self.pieces.iter().map(|p| p[name]).collect();
            assert_eq!(w.list(self.link, &format!("pieces.{name}")), Some(want), "pieces.{name}")
        }
        assert_eq!(w.numbers_in(self.link, "weights"), Some(&self.weights[..]));
        assert_eq!(w.get(self.link, "nothing"), None)
    }
}

#[test]
fn everything_keeps_its_value() {
    let games = std::env::var("GAMES").ok().and_then(|n| n.parse().ok()).unwrap_or(4u64);
    for seed in 0..games {
        let mut r = Rng((seed + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let mut names = 3;
        let first = |name: &str, v| (name.to_string(), v);
        let mut now = Version {
            state: vec![first("n1", 3.0), first("b1", 1.0)],
            tuning: vec![first("t2", 1.5)],
            part: vec![first("n3", 2.0), first("l3", 0.0)],
            names: vec!["name 0".into(), "name 1".into()],
            grows: 1,
            others: 1,
        };
        let mut before = vec![now.clone()];
        let how = Options { speed: Speed::Edit, ..Default::default() };
        let mut w = World::new(&now.text(), how).unwrap_or_else(|e| panic!("line {}: {}", e.line, e.message));
        let mut all: Vec<Expected> = vec![];
        for step in 0..30 {
            // somebody comes, and somebody goes
            for _ in 0..if step == 0 { 5 } else { r.below(3) } {
                all.push(Expected::new(w.spawn("Box", "b", 0).unwrap(), &now))
            }
            if all.len() > 2 && r.one_in(3) {
                assert!(w.despawn(all.remove(r.below(all.len())).link))
            }
            // the world outside changes something
            let links: Vec<Link> = all.iter().map(|x| x.link).collect();
            for x in &mut all {
                for (name, _) in &now.state {
                    if r.one_in(3) {
                        let v = match &name[..1] {
                            "b" => Value::Bool(r.one_in(2)),
                            "l" => Value::Link(links[r.below(links.len())]),
                            _ => Value::Num(r.number()),
                        };
                        assert!(w.set(x.link, name, v));
                        x.state.insert(name.clone(), v);
                    }
                }
                for (name, first) in &now.tuning {
                    let v = r.number();
                    match r.below(6) {
                        0 => assert!(w.tune(x.link, name, Some(v))),
                        1 => assert!(w.tune(x.link, name, None)),
                        // this does not make it the object's own, so the next edit takes it away again
                        2 if !x.tuning[name].1 => assert!(w.set(x.link, name, Value::Num(v))),
                        _ => continue,
                    }
                    let is_own = w.tuning(x.link, name).unwrap().1;
                    x.tuning.insert(name.clone(), (w.tuning(x.link, name).unwrap().0, is_own));
                    assert!(is_own || x.tuning[name].0 == *first || x.tuning[name].0 == v)
                }
                // as many pieces as there are numbers, and what is new in them begins
                if let Some((name, _)) = now.part.iter().find(|f| f.0.starts_with('n') && r.one_in(2)) {
                    let these: Vec<f32> = (0..r.below(6)).map(|_| r.number()).collect();
                    assert!(w.set_numbers_in(x.link, &format!("pieces.{name}"), &these));
                    let new = || now.part.iter().map(|f| (f.0.clone(), begins(f))).collect();
                    x.pieces.resize_with(these.len(), new);
                    for (piece, v) in x.pieces.iter_mut().zip(these) {
                        piece.insert(name.clone(), Value::Num(v));
                    }
                }
                if r.one_in(3) {
                    x.weights = (0..r.below(5)).map(|_| r.number()).collect();
                    assert!(w.set_numbers_in(x.link, "weights", &x.weights))
                }
            }
            for _ in 0..r.below(3) {
                let mut calls = vec![];
                for x in &mut all {
                    // most of them say nothing
                    let i = r.below(now.names.len() * 4 + 1);
                    if i >= now.names.len() {
                        continue;
                    }
                    assert!(w.set(x.link, "order", Value::Num(i as f32 + 1.0)));
                    x.spells.insert(now.names[i].clone());
                    calls.push(Event::Cue { object: x.link, host_id: 0, name: now.names[i].clone() })
                }
                assert!(w.tick(&[]));
                assert_eq!(w.events(), calls);
                all.iter_mut().for_each(|x| x.age += now.grows as f32)
            }
            all.iter().for_each(|x| x.compare(&w, &now, &links));
            // a new version, or one from before
            now = if r.one_in(4) { before[r.below(before.len())].clone() } else { now.edited(&mut r, &mut names) };
            let text = now.text();
            w.reload(&text).unwrap_or_else(|e| panic!("line {}: {} ({})\n{text}", e.line, e.message, e.field));
            all.iter_mut().for_each(|x| x.edit(&now));
            all.iter().for_each(|x| x.compare(&w, &now, &links));
            before.push(now.clone())
        }
    }
}
