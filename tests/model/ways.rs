//! One game in many ways: one by one and so many at once, with and without guards, compiled for playing, for editing and for
//! checking, and in the simple model.
use super::pair::Pair;
use super::{Cell, Model};
use juke::ir::Program;
use juke::{Options, Speed, Value, World, check::check, shortcuts};

pub fn program(src: &str) -> Program {
    check(src).unwrap_or_else(|e| {
        let line = src.lines().nth(e.at.line as usize - 1).unwrap_or_default();
        panic!("line {}: {}\n{line}", e.at.line, e.message)
    })
}
/// Everybody is played side by side. After every tick all of them have to be the same.
pub struct Game {
    pub worlds: Vec<(String, World)>,
    /// The model, next to one more world.
    pub pair: Pair,
}
impl Game {
    pub fn new(src: &str) -> Game {
        let mut worlds = vec![];
        for speed in [Speed::Play, Speed::Edit, Speed::Check] {
            // so many at once, and then so many without guards. A few are enough if nothing is optimized
            let (with, without) = match speed {
                Speed::Play => (vec![0, 2, 3, 8, 16, 32, 64], vec![8, 32]),
                Speed::Edit => (vec![0, 3], vec![]),
                Speed::Check => (vec![0, 2, 3, 8, 32, 64], vec![32]),
            };
            for (many, guards) in with.into_iter().map(|n| (n, true)).chain(without.into_iter().map(|n| (n, false))) {
                let how = Options { speed, many: Some(many), guards, ..Default::default() };
                let w = World::new(src, how).unwrap_or_else(|e| panic!("line {}: {}", e.line, e.message));
                worlds.push((format!("{speed:?}, {many} at once, {}", if guards { "guards" } else { "no guards" }), w))
            }
        }
        let mut p = program(src);
        shortcuts::take(&mut p, 5);
        let world = World::new(src, Options { speed: Speed::Check, many: Some(5), ..Default::default() });
        Game {
            worlds,
            pair: Pair { model: Model::new(p, 60), world: world.unwrap_or_else(|e| panic!("{}", e.message)) },
        }
    }
    pub fn spawn(&mut self, kind: &str) {
        self.pair.model.spawn(kind, "S");
        self.pair.world.spawn(kind, "S", 0).unwrap();
        self.worlds.iter_mut().for_each(|w| _ = w.1.spawn(kind, "S", 0).unwrap())
    }
    pub fn set(&mut self, kind: &str, n: usize, field: &str, v: f32) {
        let m = &mut self.pair.model;
        let (k, c) = (m.kind(kind), m.column(m.kind(kind), field));
        let id = m.objects().iter().filter(|o| o.kind == k).nth(n).unwrap().id;
        m.obj_mut(id).cells[c] = match m.obj_mut(id).cells[c] {
            Cell::Bool(_) => Cell::Bool(v != 0.0),
            _ => Cell::Num(v),
        };
        let is_bool = matches!(m.obj_mut(id).cells[c], Cell::Bool(_));
        let v = if is_bool { Value::Bool(v != 0.0) } else { Value::Num(v) };
        for w in self.worlds.iter_mut().map(|w| &mut w.1).chain([&mut self.pair.world]) {
            assert!(w.set(w.all(kind)[n], field, v), "{field}")
        }
    }
    pub fn fill(&mut self, kind: &str, field: &str, all: &[f32]) {
        let m = &mut self.pair.model;
        let (k, c) = (m.kind(kind), m.column(m.kind(kind), field));
        let id = m.objects().iter().find(|o| o.kind == k).unwrap().id;
        m.obj_mut(id).cells[c] = Cell::Nums(all.to_vec());
        for w in self.worlds.iter_mut().map(|w| &mut w.1).chain([&mut self.pair.world]) {
            assert!(w.set_numbers_in(w.all(kind)[0], field, all))
        }
    }
    /// One tick. Gives back what was said.
    pub fn tick(&mut self) -> Vec<String> {
        self.pair.model.tick();
        assert!(self.pair.world.tick(&[]));
        let mut first = None;
        for (name, w) in &mut self.worlds {
            assert!(w.tick(&[]));
            let all: Vec<_> = std::iter::from_fn(|| w.next_message()).map(|m| m.text).collect();
            let ends: Vec<_> = std::iter::from_fn(|| w.next_ending()).map(|m| m.text).collect();
            let events = format!("{:?}", w.events());
            let now = (w.hash(), all, ends, events);
            let first = first.get_or_insert_with(|| now.clone());
            assert_eq!(now, *first, "{name}")
        }
        let (hash, said, ..) = first.unwrap();
        assert_eq!(self.pair.world.hash(), hash, "compiled for checking, 5 at once");
        self.pair.compare().unwrap_or_else(|e| panic!("the model: {e}"));
        said
    }
    pub fn all(&self, kind: &str, field: &str) -> Vec<f32> {
        self.pair.world.numbers(kind, field).unwrap().to_vec()
    }
}
