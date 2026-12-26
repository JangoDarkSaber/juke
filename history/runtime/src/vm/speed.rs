//! The reference runtime as a guest in Juke's gameplay benchmark, benchmarks/gameplay in the root of the repository. It
//! does the same work as everyone there, and has to come to the same values, bit for bit. Run it with
//! `cargo test -p volley_runtime --release speed -- --ignored --nocapture`.
use super::*;
use std::cell::RefCell;
#[path = "../../../../benchmarks/gameplay/race.rs"]
mod race;
use race::{Guest, Start};

fn open(src: &str) -> World {
    World::new(src, 60, 1_000_000).unwrap_or_else(|e| panic!("line {}: {}", e.at.line, e.message))
}
fn num(w: &World, h: Handle, field: &str) -> u32 {
    let (f, axis) = field.split_once('.').unwrap_or((field, "x"));
    match w.object(h).unwrap().field(f) {
        Some(Slot::Val(Val::Num(v))) => v.to_bits(),
        Some(Slot::Val(Val::Vec(v))) => v[["x", "y", "z"].iter().position(|a| *a == axis).unwrap()].to_bits(),
        _ => panic!("{field}"),
    }
}
fn guest(
    w: World,
    tick: impl Fn(&mut World, usize) + 'static,
    value: impl Fn(&World, usize, usize) -> u32 + 'static,
) -> Guest {
    let w = Rc::new(RefCell::new(w));
    let also = w.clone();
    Guest {
        name: "reference runtime",
        tick: Box::new(move |t| tick(&mut w.borrow_mut(), t)),
        value: Box::new(move |i, what| value(&also.borrow(), i, what)),
    }
}

fn sparks(start: &[[f32; 6]]) -> Guest {
    let mut w = open(include_str!("../../bench/sparks.vol"));
    let one = |v: &[f32; 6]| {
        let h = w.spawn("Spark", "s", 0).unwrap();
        w.set_field(h, "place", Val::Vec([v[0], v[1], v[2]]));
        w.set_field(h, "velocity", Val::Vec([v[3], v[4], v[5]]));
        h
    };
    let all: Vec<Handle> = start.iter().map(one).collect();
    guest(
        w,
        |w, _| assert!(w.tick(std::iter::empty())),
        move |w, i, what| {
            num(w, all[i], ["place.x", "place.y", "place.z", "velocity.x", "velocity.y", "velocity.z"][what])
        },
    )
}
fn guards(start: &[(usize, f32)]) -> Guest {
    let mut w = open(include_str!("../../bench/guards.vol"));
    let mut all = |kind: &str| -> Vec<Handle> { start.iter().map(|_| w.spawn(kind, "x", 0).unwrap()).collect() };
    let (mages, guards) = (all("Mage"), all("Guard"));
    for ((target, delay), g) in start.iter().zip(&guards) {
        w.set_field(*g, "target", Val::Handle(mages[*target]));
        w.set_field(*g, "delay", Val::Num(*delay));
    }
    guest(
        w,
        |w, _| assert!(w.tick(std::iter::empty())),
        move |w, i, what| {
            let (who, field) = [(&mages, "amount"), (&mages, "walked"), (&guards, "hits"), (&guards, "age")][what];
            num(w, who[i], field)
        },
    )
}
fn players(plan: &[Vec<race::Press>]) -> Guest {
    let mut w = open(include_str!("../../../game/player.vol"));
    let all: Vec<Handle> = (0..plan[0].len()).map(|i| w.spawn("Player", "p", i as u64).unwrap()).collect();
    let inputs: Vec<Vec<_>> = plan
        .iter()
        .map(|t| t.iter().zip(&all).map(|(i, h)| (*h, Input { x: i.0, y: i.1, jump: i.3, dash: i.4 }, i.2)).collect())
        .collect();
    guest(
        w,
        move |w, t| assert!(w.tick(inputs[t % inputs.len()].iter().copied())),
        |w, i, axis| {
            assert!(i < w.moves.len());
            w.moves[i].d[axis].to_bits()
        },
    )
}

#[test]
#[ignore = "takes a minute, and only means something with --release"]
fn speed() {
    race::everything(&|start| {
        Some(match start {
            Start::Sparks(s) => sparks(s),
            Start::Guards(s) => guards(s),
            Start::Players(s) => players(s),
        })
    })
}
