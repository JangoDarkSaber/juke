//! A recorded game that has to go the same way on every machine, to the last bit. The tests run on Linux, Mac and
//! Windows, on processors from two families, and all of them are held against the one recording in replay-ids-1.txt.
//!
//! `RECORD=1 cargo test -p juke --test replay` records it again, which is right after a change that is meant
//! to change the game. `moves` is only about how far everyone went. If `state` changes and `moves` does not, then what
//! happened is still the same, and only what a world remembers about it is not.
//!
//! replay.txt is the same game from before programs had the numbers in compiler/identity.md. It still has to come out, if the
//! world is told what these programs were called then. Nothing records that one again.
use juke::{Event, Files, Input, Link, Options, Speed, World};

mod divide;
mod hidden;

const GAME: &str = include_str!("replay.jk");
const EDITS: [(&str, &str); 5] = [
    ("run_speed = 6m/s", "run_speed = 7.3m/s"),
    ("wait wind_up\n", "wait wind_up * 1.7\n"),
    ("    lean: Direction\n", "    lean: Direction\n    luck = 0.3\n"),
    ("far / 3", "far / 5"),
    ("0.03)", "0.11)"),
];
/// The game with some of these edits, one bit for each.
fn edited(chosen: u64) -> String {
    let edit = |s: String, (i, (from, to)): (usize, &(&str, &str))| {
        assert!(s.contains(from), "{from}");
        if chosen >> i & 1 == 1 { s.replace(from, to) } else { s }
    };
    EDITS.iter().enumerate().fold(GAME.to_string(), edit)
}
/// What each of these 32 programs was called when replay.txt was recorded.
const BEFORE: [u64; 32] = [
    0x7033_ac20_75ef_ff39,
    0x7f15_cc39_f16a_c1d7,
    0xbe46_be77_ad4e_8a54,
    0xb978_b5aa_e997_22fe,
    0xf5d2_6df2_07ae_d792,
    0x00f1_66aa_ac6c_b968,
    0x0f8f_ba45_9ef8_7437,
    0xa766_50a4_dbfd_f179,
    0x26c5_d8d5_96f8_0473,
    0x355a_63b1_1fea_c905,
    0x91fa_160e_e5d9_c372,
    0xe0f3_9620_b208_87b8,
    0x5f7d_ecb0_1e1d_2588,
    0xeee8_1861_5241_0372,
    0xc960_ce32_4da8_5459,
    0x466d_7fc5_01a7_eb57,
    0x141b_d6f8_7eb2_e4de,
    0xacb6_64dd_1185_a348,
    0x0d23_cde1_45e4_38fb,
    0xa0e9_ba95_4733_2ee9,
    0xa635_b1ff_2d38_28a1,
    0xedb6_8473_005e_56b3,
    0x4c64_3bbd_ead9_8d7c,
    0x6085_b87c_b991_9c02,
    0xc749_874f_75d3_4c44,
    0xd367_629f_8c97_e0ba,
    0x3b89_cfc3_7063_88fd,
    0xbbc1_90f6_8663_d3ff,
    0x9372_e0e4_2496_07d3,
    0xcd40_7f45_1a44_2481,
    0x3bfd_87c6_f8ed_e962,
    0x42e7_e45c_a21e_c49c,
];
fn before(src: &str) -> u64 {
    BEFORE[(0..32).position(|chosen| edited(chosen) == src).expect("one of the 32")]
}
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
fn play(speed: Speed, called: Option<fn(&str) -> u64>) -> String {
    play_with(Options { speed, called, ..Default::default() }, &mut |src| src.into(), 0)
}
/// The same, with something to do to each version before the world gets it. If `again` is not 0, it gets the version that runs once
/// more every so many ticks.
fn play_with(how: Options, hand_over: &mut dyn FnMut(&str) -> Files, again: u64) -> String {
    let mut now = GAME.to_string();
    let mut w = World::new(hand_over(&now), how).unwrap_or_else(|e| panic!("line {}: {}", e.line, e.message));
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
                // some are refused, because a task is still using what they take away
                let next = edited(chosen);
                if w.reload(hand_over(&next)).is_ok() {
                    now = next
                }
            }
            7 if w.all("Pod").len() < 3 => assert!(w.spawn("Pod", "P", t).is_some()),
            _ => {}
        }
        if again > 0 && t % again == 0 {
            let versions = w.kept().versions;
            w.reload(hand_over(&now)).unwrap_or_else(|e| panic!("tick {t}: {e:?}"));
            assert_eq!(w.kept().versions, versions, "tick {t}: the same program was taken for another one")
        }
        for g in &guards {
            if p.below(40) == 0 && !runners.is_empty() {
                let who = runners[p.below(runners.len() as u64) as usize];
                assert!(w.set(*g, "target", juke::Value::Link(who)))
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
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/replay-ids-1.txt");
    let quick = play(Speed::Edit, None);
    if std::env::var("RECORD").is_ok() {
        std::fs::write(file, &quick).unwrap()
    }
    let recorded = std::fs::read_to_string(file).unwrap();
    for (now, how) in [(quick, "compiled for editing"), (play(Speed::Play, None), "compiled for playing")] {
        same(&now, &recorded, how)
    }
}
fn same(now: &str, recorded: &str, how: &str) {
    for (a, b) in now.lines().zip(recorded.lines()) {
        assert_eq!(a, b, "{how}: now, and as it was recorded")
    }
    assert_eq!(now.lines().count(), recorded.lines().count())
}

/// The game that was recorded before is still the same game.
#[test]
fn a_game_from_before_goes_the_same_way() {
    let recorded = include_str!("replay.txt");
    same(&play(Speed::Edit, Some(before)), recorded, "with the numbers from before");
    // and in the recording with the new numbers, nothing else is another one
    let without_state = |text: &str| -> Vec<String> {
        let one = |line: &str| match &line.split(' ').collect::<Vec<_>>()[..] {
            [tick, _, moves] => format!("{tick} {moves}"),
            _ => line.to_string(),
        };
        text.lines().map(one).collect()
    };
    let now = include_str!("replay-ids-1.txt");
    assert_eq!(without_state(recorded), without_state(now));
    assert!(recorded.lines().zip(now.lines()).skip(1).take(30).all(|(a, b)| a != b), "the numbers are other ones")
}

/// The same recording once more. Now every object and part has a file of its own, and hides what no other file uses. With every
/// edit, and once more in between, other names are private. If a world noticed anything of that, it would come to other numbers.
#[test]
fn no_recording_knows_what_is_private() {
    use divide::{Rng, things};
    use hidden::{Uses, hide, names};
    let (mut rng, uses) = (Rng(0x2545_f491_4f6c_dd1d), Uses::read(include_str!("hidden/replay.txt")));
    let files = |src: &str| {
        let is_first = |l: &&str| l.starts_with("object ") || l.starts_with("part ");
        let name = |t: &String| t.lines().find(is_first).unwrap().split(' ').nth(1).unwrap().to_lowercase();
        let all: Vec<(String, String)> = things(src).iter().map(|t| (name(t), t.clone())).collect();
        let uses = |but: &str| all.iter().filter(|f| f.0 != but).map(|f| format!("use {}\n", f.0)).collect::<String>();
        let main = ("main.jk".to_string(), uses(""));
        Files([main].into_iter().chain(all.iter().map(|(n, t)| (format!("{n}.jk"), uses(n) + t))).collect())
    };
    let (mut hidden, mut most) = (0, 0);
    let mut hand_over = |src: &str| {
        let open = files(src);
        let chosen: Vec<String> =
            names(&open).into_iter().filter(|n| rng.below(3) > 0 && !uses.elsewhere(&open, n)).collect();
        (hidden, most) = (hidden + chosen.len(), most.max(chosen.len()));
        hide(&open, &chosen)
    };
    let now = play_with(Options::default(), &mut hand_over, 150);
    // an error that keeps happening is told once more after every edit, whatever is in it
    let without = |text: &str| {
        let (start, errors) = text.rsplit_once(" messages, ").unwrap();
        format!("{start}{}", errors.split_once(' ').unwrap().1)
    };
    same(&without(&now), &without(include_str!("replay-ids-1.txt")), "in files that hide something");
    assert!(hidden > 500 && most > 20, "{hidden} names, and {most} at once")
}
