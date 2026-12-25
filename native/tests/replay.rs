//! A recorded game that has to go the same way on every machine, to the last bit. The tests run on Linux, Mac and
//! Windows, on processors from two families, and all of them are held against the one recording in replay.txt.
//!
//! `RECORD=1 cargo test -p volley_native --test replay` records it again, which is right after a change that is meant
//! to change the game. `moves` is only about how far everyone went. If `state` changes and `moves` does not, then what
//! happened is still the same, and only what a world remembers about it is not.
use volley_native::{Event, Input, Link, Options, Speed, World};

const GAME: &str = include_str!("replay.volley");
const EDITS: [(&str, &str); 5] = [
    ("run_speed = 6m/s", "run_speed = 7.3m/s"),
    ("wait wind_up\n", "wait wind_up * 1.7\n"),
    ("    lean: Direction\n", "    lean: Direction\n    luck = 0.3\n"),
    ("far / 3", "far / 5"),
    ("0.03)", "0.11)"),
];
/// Whole numbers only, so that the player of this game cannot differ either.
struct Player(u64);
impl Player {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) % n
    }
}
fn play(speed: Speed) -> String {
    let mut w = World::new(GAME, Options { speed, ..Default::default() })
        .unwrap_or_else(|e| panic!("line {}: {}", e.line, e.message));
    let mut p = Player(0x5eed_0fa1_17e5);
    let (mut runners, mut guards): (Vec<Link>, Vec<Link>) = (vec![], vec![]);
    let mut out = String::from("tick state moves\n");
    let (mut moves, mut endings, mut said, mut errors) = (0xcbf29ce484222325u64, 0, 0, 0);
    let (mut made, mut gone, mut cues) = (0, 0, 0);
    for t in 1..=3000u64 {
        match p.below(50) {
            0 if runners.len() < 5 => runners.push(w.spawn("Runner", "R", t).unwrap()),
            1 if guards.len() < 6 => guards.push(w.spawn("Guard", "G", t).unwrap()),
            2 if runners.len() > 2 => assert!(w.despawn(runners.remove(p.below(runners.len() as u64) as usize))),
            3 if guards.len() > 2 => assert!(w.despawn(guards.remove(p.below(guards.len() as u64) as usize))),
            4 if !runners.is_empty() => {
                let (i, v) = (p.below(runners.len() as u64) as usize, p.below(900) as f32 / 64.0);
                assert!(w.tune(runners[i], "run_speed", (p.below(3) > 0).then_some(v)))
            }
            5 if !guards.is_empty() => {
                let (i, v) = (p.below(guards.len() as u64) as usize, p.below(200) as f32 / 128.0);
                assert!(w.tune(guards[i], "wind_up", (p.below(3) > 0).then_some(v)))
            }
            6 if p.below(4) == 0 => {
                let chosen = p.below(1 << EDITS.len());
                let edit = |s: String, (i, (from, to)): (usize, &(&str, &str))| {
                    assert!(s.contains(from), "{from}");
                    if chosen >> i & 1 == 1 { s.replace(from, to) } else { s }
                };
                // some are refused, because a task is still using what they take away
                let _ = w.reload(&EDITS.iter().enumerate().fold(GAME.to_string(), edit));
            }
            7 if w.all("Pod").len() < 3 => assert!(w.spawn("Pod", "P", t).is_some()),
            _ => {}
        }
        for g in &guards {
            if p.below(40) == 0 && !runners.is_empty() {
                let who = runners[p.below(runners.len() as u64) as usize];
                assert!(w.set(*g, "target", volley_native::Value::Link(who)))
            }
        }
        let inputs: Vec<_> = runners
            .iter()
            .map(|r| {
                let mut axis = || p.below(17) as f32 / 8.0 - 1.0;
                let (x, y) = (axis(), axis());
                Input::new(*r, x, y, p.below(3) > 0, p.below(9) == 0, p.below(15) == 0)
            })
            .collect();
        assert!(w.tick(&inputs));
        for m in w.moves() {
            for b in m.host_id.to_le_bytes().into_iter().chain(m.d.iter().flat_map(|d| d.to_bits().to_le_bytes())) {
                moves = (moves ^ b as u64).wrapping_mul(0x100000001b3)
            }
        }
        for e in w.events() {
            match e {
                Event::Made { .. } => made += 1,
                Event::Gone { .. } => gone += 1,
                Event::Cue { .. } => cues += 1,
            }
        }
        while let Some(m) = w.next_message() {
            assert!(!m.fault || m.text.starts_with("Pod.touch stopped at line"), "{}", m.text);
            if m.fault { errors += 1 } else { said += 1 }
        }
        while w.next_ending().is_some() {
            endings += 1
        }
        if t % 100 == 0 {
            out += &format!("{t} {:016x} {moves:016x}\n", w.hash())
        }
    }
    out + &format!(
        "{endings} tasks ended early, {said} messages, {errors} kinds of errors\n{made} made, {gone} destroyed, {cues} cues\n"
    )
}

#[test]
fn a_recorded_game_goes_the_same_way_on_every_machine() {
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/replay.txt");
    let quick = play(Speed::Edit);
    if std::env::var("RECORD").is_ok() {
        std::fs::write(file, &quick).unwrap()
    }
    let recorded = std::fs::read_to_string(file).unwrap();
    for (now, how) in [(quick, "compiled for editing"), (play(Speed::Play), "compiled for playing")] {
        for (a, b) in now.lines().zip(recorded.lines()) {
            assert_eq!(a, b, "{how}: now, and as it was recorded")
        }
        assert_eq!(now.lines().count(), recorded.lines().count())
    }
}
