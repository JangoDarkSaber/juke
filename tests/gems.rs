//! The small complete game in examples/gems, played from beginning to end by simple players that only see what the
//! world outside can see. Two whole evenings of it are in recorded-ids-1.txt, and have to go the same way everywhere.
//! recorded.txt has the same two evenings from before programs had the numbers in compiler/identity.md. They still have to
//! come out, and nothing records them again.
use juke::{Event, Files, Input, Link, Options, Speed, Value, World};

mod divide;
mod hidden;

const GAME: &str = include_str!("../examples/gems/gems.jk");
const KINDS: [&str; 7] = ["Game", "Hero", "Wolf", "Archer", "Bolt", "Arrow", "Gem"];

struct Play {
    w: World,
    game: Link,
}
#[derive(Clone, Copy, PartialEq)]
enum Player {
    /// Runs from wolves and arrows, picks up gems, and uses the blast.
    Careful,
    /// Only ever presses Space.
    Lazy,
}
impl Play {
    fn new(src: &str, speed: Speed) -> Play {
        Play::with(src, Options { speed, ..Default::default() })
    }
    fn with(game: impl Into<Files>, how: Options) -> Play {
        let mut w = World::new(game, how).unwrap_or_else(|e| panic!("line {}: {}", e.line, e.message));
        let game = w.spawn("Game", "Game", 0).unwrap();
        Play { w, game }
    }
    fn num(&self, who: Link, field: &str) -> f32 {
        let Some(Value::Num(v)) = self.w.get(who, field) else { panic!("{field}") };
        v
    }
    fn is(&self, field: &str) -> bool {
        self.w.get(self.game, field) == Some(Value::Bool(true))
    }
    /// The places of everyone of a kind, seen from above.
    fn places(&self, kind: &str) -> Vec<[f32; 2]> {
        let [x, _, z] = self.w.places(kind).unwrap();
        x.iter().zip(z).map(|(x, z)| [*x, *z]).collect()
    }
    fn tick(&mut self, how: Player) {
        let (mut way, mut space, mut dash) = ([0.0, 0.0], false, false);
        if !self.is("playing") {
            space = true
        } else if how == Player::Careful
            && let Some(me) = self.places("Hero").first()
        {
            let from = |p: &[f32; 2]| {
                let d = [me[0] - p[0], me[1] - p[1]];
                (d, (d[0] * d[0] + d[1] * d[1]).sqrt().max(0.01))
            };
            let mut push = |d: [f32; 2], by: f32| way = [way[0] + d[0] * by, way[1] + d[1] * by];
            let mut close = 0;
            for (kind, fear) in [("Wolf", 3.0), ("Archer", 0.6), ("Arrow", 1.5)] {
                for p in self.places(kind) {
                    let (d, far) = from(&p);
                    if far < 3.5 {
                        push(d, fear / (far * far * far))
                    }
                    close += (far < 2.0 && kind != "Arrow") as u32;
                    dash |= far < 1.0
                }
            }
            let gem = self.places("Gem").iter().map(from).min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((d, far)) = gem {
                push(d, -0.9 / far)
            }
            push(*me, -0.02 * (me[0] * me[0] + me[1] * me[1]).sqrt());
            space = close >= 2;
            let far = (way[0] * way[0] + way[1] * way[1]).sqrt();
            way = if far > 0.05 { [way[0] / far, way[1] / far] } else { [0.0, 0.0] }
        }
        let input = Input::new(self.game, way[0], way[1], true, space, dash);
        assert!(self.w.tick(&[input]));
        if let Some(m) = self.w.next_message() {
            panic!("{} in tick {}", m.text, m.tick)
        }
    }
    /// Plays one game to its end. Says whether it was won, how many ticks it took, and the score.
    fn game(&mut self, how: Player) -> (bool, u32, f32) {
        let mut ticks = 0;
        while !self.is("playing") {
            self.tick(how)
        }
        while self.is("playing") {
            self.tick(how);
            ticks += 1;
            assert!(ticks < 60 * 600, "a game takes less than ten minutes")
        }
        (self.is("won"), ticks, self.num(self.game, "score"))
    }
}

#[test]
fn a_careful_player_wins_and_a_lazy_one_loses() {
    for wait in 0..5 {
        for how in [Player::Careful, Player::Lazy] {
            let mut p = Play::new(GAME, Speed::Edit);
            for _ in 0..wait {
                assert!(p.w.tick(&[])) // the longer somebody waits, the more the game differs
            }
            let (won, ticks, score) = p.game(how);
            assert_eq!(won, how == Player::Careful, "after {wait} ticks: {ticks} ticks, score {score}");
            assert_eq!(p.num(p.game, "best"), score);
            assert_eq!(p.w.all("Hero").len(), won as usize);
        }
    }
}

/// Once a game is won or lost, nothing in it goes on: nobody runs, shoots, bites, scores or collects, whatever is pressed.
#[test]
fn after_the_end_nothing_goes_on() {
    for wait in 0..12 {
        for how in [Player::Careful, Player::Lazy] {
            let mut p = Play::new(GAME, Speed::Edit);
            for _ in 0..wait {
                assert!(p.w.tick(&[]))
            }
            let end = p.game(how);
            // two gems right next to the winner, and one of them within reach
            for (x, z) in
                p.places("Hero").first().map(|h| [(h[0] + 0.1, h[1]), (h[0], h[1] + 1.0)]).into_iter().flatten()
            {
                let gem = p.w.spawn("Gem", "G", 0).unwrap();
                assert!(p.w.set(gem, "body.place.x", Value::Num(x)) && p.w.set(gem, "body.place.z", Value::Num(z)));
            }
            let look = |p: &Play| {
                let game = ["score", "best", "wave"].map(|f| p.num(p.game, f));
                let hero = p.w.all("Hero").first().map(|h| ["gems", "health.left"].map(|f| p.num(*h, f)));
                (p.is("won"), game, hero, KINDS[1..].iter().map(|k| (*k, p.places(k))).collect::<Vec<_>>())
            };
            let before = look(&p);
            assert_eq!(before.1[0].max(before.1[1]), before.1[1], "the best score is at least this one");
            for t in 1..=600 {
                let (x, y) = [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)][t / 40 % 4];
                assert!(p.w.tick(&[Input::new(p.game, x, y, true, false, t % 50 == 0)]));
                assert_eq!(look(&p), before, "{wait} {end:?}, {t} ticks later");
                assert_eq!(p.w.events(), [], "{wait} {end:?}, {t} ticks later");
            }
        }
    }
}

/// Whoever hits Space for a blast in the very moment of losing still gets to see how it ended.
#[test]
fn the_last_press_of_a_game_does_not_start_the_next_one() {
    for how in [Player::Careful, Player::Lazy] {
        let mut p = Play::new(GAME, Speed::Edit);
        p.game(how);
        let mut ticks = 0;
        while !p.is("playing") {
            assert!(p.w.tick(&[Input::new(p.game, 0.0, 0.0, true, true, false)]));
            ticks += 1;
        }
        assert_eq!(ticks, 36, "0.6 seconds");
        assert_eq!(p.num(p.game, "score"), 0.0);
    }
}

/// Losing leaves wolves and gems behind. The next game starts without any of them.
#[test]
fn playing_again_starts_from_the_beginning() {
    let mut p = Play::new(GAME, Speed::Edit);
    let (_, _, first) = p.game(Player::Lazy);
    let left = |p: &Play| KINDS[1..].iter().map(|k| p.w.all(k).len()).sum::<usize>();
    assert!(left(&p) > 0 && p.w.all("Hero").is_empty());
    while !p.is("playing") {
        p.tick(Player::Lazy)
    }
    assert_eq!((left(&p), p.num(p.game, "score"), p.num(p.game, "wave")), (1, 0.0, 1.0));
    let (won, _, second) = p.game(Player::Careful);
    assert!(won && second > first && p.num(p.game, "best") == second);
    let (_, _, third) = p.game(Player::Lazy);
    assert!(third < second && p.num(p.game, "best") == second);
}

/// The game is changed over and over while it is played. Nothing is lost, and it can still be won.
#[test]
fn the_game_can_be_changed_while_it_is_played() {
    let edits = [
        ("speed: 2.4m/s", "speed: 2.6m/s"),
        ("reload = 0.5s", "reload = 0.4s"),
        ("    busy: Flag\n", "    busy: Flag\n    mood = 0.5\n"),
        ("bite_reach * 1.2", "bite_reach * 1.1"),
        ("wait rest\n    }\n}\n\nobject Bolt", "wait rest * 0.9\n    }\n}\n\nobject Bolt"),
        ("destroy gem\n", "destroy gem\n        if gems == 7 { cue(\"seven\") }\n"),
    ];
    let mut p = Play::new(GAME, Speed::Edit);
    for how in [Player::Careful, Player::Lazy] {
        while !p.is("playing") {
            p.tick(how)
        }
        let (mut t, mut taken) = (0, 0);
        while p.is("playing") {
            p.tick(how);
            t += 1;
            if t % 60 == 0 {
                let chosen = t / 60 % 64;
                let edit = |s: String, (i, (from, to)): (usize, &(&str, &str))| {
                    assert!(s.contains(from), "{from}");
                    if chosen >> i & 1 == 1 { s.replace(from, to) } else { s }
                };
                let src = edits.iter().enumerate().fold(GAME.to_string(), edit);
                let foes = p.w.all("Wolf").len() + p.w.all("Archer").len();
                match p.w.reload(&src) {
                    Ok(()) => taken += 1,
                    Err(why) => assert!(!why.code && !why.task.is_empty(), "{}", why.message),
                }
                assert_eq!(p.w.all("Wolf").len() + p.w.all("Archer").len(), foes);
            }
        }
        assert!(taken > 5, "{taken} edits went in");
        assert_eq!(p.is("won"), how == Player::Careful);
    }
}

/// One game after the other, for 100 seconds with each player.
fn evenings(game: impl Into<Files>, speed: Speed, called: Option<fn(&str) -> u64>) -> String {
    let game = game.into();
    let evening = |how: Player| {
        let mut p = Play::with(&game, Options { speed, called, ..Default::default() });
        let (mut out, mut cues) = (String::new(), 0);
        for t in 1..=6000 {
            p.tick(how);
            cues += p.w.events().iter().filter(|e| matches!(e, Event::Cue { .. })).count();
            if t % 200 == 0 {
                let [wave, score, best] = ["wave", "score", "best"].map(|f| p.num(p.game, f));
                out += &format!("{t} {:016x} wave {wave} score {score} best {best} cues {cues}\n", p.w.hash())
            }
        }
        out
    };
    format!("careful\n{}lazy\n{}", evening(Player::Careful), evening(Player::Lazy))
}
/// examples/gems/gems.c plays the second evening through the C interface, and has to come to the same lines.
/// `RECORD=1 cargo test -p juke --test gems` records them again.
#[test]
fn two_recorded_evenings_go_the_same_way_on_every_machine() {
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/gems/recorded-ids-1.txt");
    let quick = evenings(GAME, Speed::Edit, None);
    if std::env::var("RECORD").is_ok() {
        std::fs::write(file, &quick).unwrap()
    }
    let recorded = std::fs::read_to_string(file).unwrap();
    assert_eq!(recorded, quick, "compiled for editing");
    assert_eq!(recorded, evenings(GAME, Speed::Play, None), "compiled for playing");
}
/// Whoever divides the game into files has not changed it, so the recording of the game in one file is one of this as well. It
/// does not matter either whether these files hide what no other one uses.
#[test]
fn in_several_files_it_is_the_same_game() {
    let recorded = include_str!("../examples/gems/recorded-ids-1.txt");
    let uses = hidden::Uses::read(include_str!("hidden/gems.txt"));
    let mut rng = divide::Rng(0x1234_5678_9abc_def1);
    for (speed, hides) in [(Speed::Edit, false), (Speed::Play, true)] {
        let mut files = divide::divided(GAME, &mut rng);
        assert!(files.0.len() > 3, "{files:?}");
        if hides {
            let all = hidden::names(&files).into_iter().filter(|n| !uses.elsewhere(&files, n)).collect::<Vec<_>>();
            assert!(all.len() > 40, "{all:?}");
            files = hidden::hide(&files, &all)
        }
        assert_eq!(recorded, evenings(&files, speed, None), "{files:?}")
    }
}
/// The dice can come from a library, if that stands where they were. The library can also have more in it than this game needs, and it
/// can get more while somebody plays.
#[test]
fn with_a_library_it_is_the_same_game() {
    let recorded = include_str!("../examples/gems/recorded-ids-1.txt");
    let all = divide::things(GAME);
    let (dice, others): (Vec<String>, Vec<String>) = all.into_iter().partition(|t| t.contains("\npart Dice {"));
    let [dice] = &dice[..] else { panic!("{dice:?}") };
    let at = GAME.find(dice).unwrap();
    assert_eq!(others.concat().len() + dice.len(), GAME.len());
    let game = format!("{}use library dice\n{}", &GAME[..at], &GAME[at + dice.len()..]);
    let cards = "part Cards {\n    left = 52\n    dice: Dice\n    hand: list of Card\n    \
                 function draw() {\n        hand.add(Card(worth: 1))\n        left -= 1\n    }\n}\npart Card { worth = 0 }\n";
    let with = |library: String, more: &str| {
        Files(vec![
            ("gems.jk".into(), game.clone()),
            ("libraries/dice/main.jk".into(), library),
            ("libraries/dice/more.jk".into(), format!("use main\n{more}part Coin {{ heads: bool }}\n")),
        ])
    };
    let [plain, more] =
        [with(dice.clone(), ""), with(format!("{cards}use more\n{dice}"), "private part Dice { n = 1 }\n")];
    for (files, speed) in [(&plain, Speed::Edit), (&more, Speed::Play)] {
        assert_eq!(recorded, evenings(files, speed, None))
    }
    // the library gets a new version every second
    let mut p = Play::with(&plain, Options::default());
    let mut twin = Play::with(GAME, Options::default());
    for t in 1..=1200 {
        [&mut p, &mut twin].into_iter().for_each(|p| p.tick(Player::Careful));
        assert_eq!((p.w.hash(), p.w.events()), (twin.w.hash(), twin.w.events()), "tick {t}");
        if t % 60 == 0 {
            p.w.reload(if t % 120 == 0 { &plain } else { &more }).unwrap();
            assert_eq!(p.w.kept().versions, 1, "tick {t}")
        }
    }
}
/// The evenings that were recorded before are still the same evenings.
#[test]
fn evenings_from_before_go_the_same_way() {
    let recorded = include_str!("../examples/gems/recorded.txt");
    // what this game was called then
    assert_eq!(recorded, evenings(GAME, Speed::Edit, Some(|_| 0x996e_55fc_ef73_e153)));
    // and in the recording with the new numbers, nothing else is another one
    let without_state = |text: &str| -> Vec<String> {
        let one = |line: &str| match line.split_once(' ').and_then(|(tick, rest)| Some((tick, rest.split_once(' ')?))) {
            Some((tick, (_, rest))) => format!("{tick} {rest}"),
            None => line.to_string(),
        };
        text.lines().map(one).collect()
    };
    let now = include_str!("../examples/gems/recorded-ids-1.txt");
    assert_eq!(without_state(recorded), without_state(now));
}
