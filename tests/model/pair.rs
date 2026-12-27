//! One game in the simple model and compiled, side by side.
use super::{Cell, Event, Id, Model};
use juke::{Link, Value, World, ir};

fn same(a: f32, b: f32) -> bool {
    a.to_bits() == b.to_bits() || a.is_nan() && b.is_nan()
}
pub struct Pair {
    pub model: Model,
    pub world: World,
}
impl Pair {
    /// Everyone in both, kind by kind and by age.
    pub fn all(&self) -> Vec<(Id, Link)> {
        let mut out = vec![];
        for (k, kind) in self.model.kinds().iter().enumerate() {
            let a: Vec<Id> = self.model.objects().iter().filter(|o| o.kind == k).map(|o| o.id).collect();
            let b = self.world.all(kind);
            assert_eq!(a.len(), b.len(), "how many of {kind}");
            out.extend(a.into_iter().zip(b))
        }
        out
    }
    /// Whether everything is the same after a tick, bit for bit: every field, whoever moved, what the world outside and
    /// whoever makes the game are told, and the tasks.
    pub fn compare(&mut self) -> Result<(), String> {
        let all = self.all();
        let known = |id: Id| all.iter().find(|x| x.0 == id).map_or(Link(0), |x| x.1);
        let same_link = |a: Id, b: Link| known(a) == if self.world.exists(b) { b } else { Link(0) };
        for (id, link) in &all {
            let o = self.model.objects().iter().find(|o| o.id == *id).unwrap();
            for (i, c) in self.model.columns(o.kind).iter().enumerate() {
                let (cell, got, list) = (&o.cells[i], self.world.get(*link, &c.name), self.world.list(*link, &c.name));
                let nums = |v: &[f32], w: &[Value]| {
                    v.len() == w.len() && v.iter().zip(w).all(|(a, b)| matches!(b, Value::Num(b) if same(*a, *b)))
                };
                let fine = match (cell, got, &list) {
                    (Cell::Num(a), Some(Value::Num(b)), _) => same(*a, b),
                    (Cell::Bool(a), Some(Value::Bool(b)), _) => *a == b,
                    (Cell::Link(a), Some(Value::Link(b)), _) => same_link(*a, b),
                    (Cell::Nums(a), _, Some(b)) => nums(a, b),
                    (Cell::Vecs(a), _, Some(b)) => {
                        a.len() == b.len()
                            && a.iter()
                                .zip(b)
                                .all(|(a, b)| matches!(b, Value::Vec(b) if (0..3).all(|i| same(a[i], b[i]))))
                    }
                    (Cell::Links(a), _, Some(b)) => {
                        let a: Vec<_> = a.iter().filter(|a| self.model.exists(**a)).collect();
                        a.len() == b.len()
                            && a.iter().zip(b).all(|(a, b)| matches!(b, Value::Link(b) if same_link(**a, *b)))
                    }
                    (Cell::Parts(all), ..) => {
                        let ir::Store::Parts(r) = c.store else { panic!("{c:?}") };
                        self.model.fields(r).iter().enumerate().all(|(f, field)| {
                            let got = self.world.list(*link, &format!("{}.{}", c.name, field.name)).unwrap();
                            got.len() == all.len()
                                && all.iter().zip(got).all(|(a, b)| match (&a[f], b) {
                                    (Cell::Num(a), Value::Num(b)) => same(*a, b),
                                    (Cell::Bool(a), Value::Bool(b)) => *a == b,
                                    (Cell::Link(a), Value::Link(b)) => same_link(*a, b),
                                    x => panic!("{x:?}"),
                                })
                        })
                    }
                    (Cell::Tick(_) | Cell::Effects(_), ..) => true,
                    x => panic!("{x:?}"),
                };
                if !fine {
                    let rows = if let ir::Store::Parts(r) = c.store { self.model.fields(r) } else { &[] };
                    let all: Vec<_> =
                        rows.iter().map(|f| self.world.list(*link, &format!("{}.{}", c.name, f.name))).collect();
                    return Err(format!("{} of {}: {cell:?}, and {got:?} {list:?} {all:?}", c.name, o.name));
                }
                if c.tuning && self.world.tuning(*link, &c.name).map(|t| t.1) != Some(o.own[i]) {
                    return Err(format!("whose own {} is", c.name));
                }
            }
        }
        let moves = self.world.moves();
        let same_move = |a: &(Id, [f32; 3]), b: &juke::Move| {
            // whoever has left after moving is known by nobody any more
            (known(a.0) == b.object || !self.model.exists(a.0)) && (0..3).all(|i| same(a.1[i], b.d[i]))
        };
        if self.model.moves.len() != moves.len() || !self.model.moves.iter().zip(moves).all(|(a, b)| same_move(a, b)) {
            return Err(format!("moves: {:?}\n{moves:?}", self.model.moves));
        }
        let short = |e: &Event| match e {
            Event::Made(_) => "+".to_string(),
            Event::Gone(_) => "-".into(),
            Event::Cue(_, name) => name.clone(),
        };
        let short2 = |e: juke::Event| match e {
            juke::Event::Made { .. } => "+".to_string(),
            juke::Event::Gone { .. } => "-".into(),
            juke::Event::Cue { name, .. } => name,
        };
        let (a, b): (Vec<_>, Vec<_>) =
            (self.model.events().iter().map(short).collect(), self.world.events().into_iter().map(short2).collect());
        if a != b {
            return Err(format!("events: {a:?}\n{b:?}"));
        }
        let (a, b) = (
            self.model.take_endings(),
            std::iter::from_fn(|| self.world.next_ending()).map(|m| m.text).collect::<Vec<_>>(),
        );
        // only the last 200 are kept
        if a.len() < 200 && a != b {
            return Err(format!("endings: {a:#?}\n{b:#?}"));
        }
        // the same error within a second is told once, and the model tells it every time
        let mut a = std::mem::take(&mut self.model.messages);
        let b: Vec<_> = std::iter::from_fn(|| self.world.next_message()).map(|m| m.text).collect();
        let many = a.len() >= 200 || b.len() >= 200;
        if !many {
            a.retain(|m| b.contains(m) || !m.contains(" stopped at line ") && !m.contains("cannot move"));
            let once = |all: &[String]| {
                let mut out: Vec<String> = vec![];
                for m in all {
                    if !(m.contains(" stopped at line ") || m.contains("cannot move")) || !out.contains(m) {
                        out.push(m.clone())
                    }
                }
                out
            };
            if once(&a) != b {
                return Err(format!("messages: {a:#?}\n{b:#?}"));
            }
        }
        if self.model.live_tasks() != self.world.live_tasks() {
            return Err(format!("{} tasks, and {}", self.model.live_tasks(), self.world.live_tasks()));
        }
        Ok(())
    }
}
