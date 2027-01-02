//! Files that somebody writes in several steps while a game runs. The tests say what time it is, so they come out the same however busy
//! a machine is. Only the last one goes by the real clock.
use super::*;

/// How long somebody stops in the middle, in thousandths of a second.
const PAUSES: [u64; 5] = [10, 20, 40, 50, 100];
fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}
/// A new folder for a test.
fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("juke-game-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}
/// Somebody does this at that time.
type Step<'a> = (Duration, &'a dyn Fn());

/// What the plugin takes in, and when, if it looks at these times.
fn taken(files: &mut GameFile, looks: &[Duration], steps: &[Step]) -> Vec<(Duration, Vec<(String, String)>)> {
    let (mut before, mut steps, mut all) = (Duration::ZERO, steps.iter().peekable(), vec![]);
    for now in looks {
        while let Some((_, does)) = steps.next_if(|s| s.0 <= *now) {
            does()
        }
        if let Some((new, _)) = later(files, *now - before).new_files() {
            all.push((*now, new))
        }
        before = *now
    }
    all
}

/// A file is written in two steps, with pauses of every length, at every frame rate, and beginning at every point of a frame. Half of it
/// only gets in if the pause is longer than the plugin waits. Then nobody can tell that there is more to come.
#[test]
fn half_a_file_only_gets_in_after_a_long_pause() {
    let folder = folder("halves");
    let main = folder.join("nest.jk");
    // each of them has another length. On some systems, two that come right after one another can have the same date
    let [old, half, whole] = ["n = 10", "n = 2", "n = 2\n    m = 1"].map(|n| format!("object Nest {{\n    {n}\n}}\n"));
    let mut rng = divide::Rng(0x1f83_d9ab_fb41_bd6b);
    // with 0, every frame takes another time
    for fps in [10, 30, 60, 90, 144, 240, 1000, 0] {
        for pause in PAUSES.map(ms) {
            let mut halves = 0;
            for part in 0..16 {
                let mut frame = || match fps {
                    0 => Duration::from_micros(500 + rng.below(80_000) as u64),
                    _ => Duration::from_secs(1) / fps,
                };
                let first = frame() * part / 16;
                let looks = std::iter::repeat_with(&mut frame).scan(Duration::ZERO, |now, frame| {
                    *now += frame;
                    Some(*now)
                });
                let looks: Vec<_> = looks.take_while(|now| *now < first + pause + ms(400)).collect();
                std::fs::write(&main, &old).unwrap();
                let (mut files, _) = GameFile::open(&main);
                let put = |text: &str| std::fs::write(&main, text).unwrap();
                let got = taken(&mut files, &looks, &[(first, &|| put(&half)), (first + pause, &|| put(&whole))]);
                // the first look that sees something, and the first one that is late enough after it
                let after = |written: Duration| {
                    let seen = looks.iter().find(|l| **l >= written).unwrap();
                    *looks.iter().find(|l| **l >= *seen + QUIET).unwrap()
                };
                let early = Some((after(first), &half)).filter(|e| e.0 < first + pause);
                halves += early.is_some() as u32;
                let right = early.into_iter().chain([(after(first + pause), &whole)]);
                let right: Vec<_> = right.map(|(at, text)| (at, vec![("nest.jk".into(), text.clone())])).collect();
                assert_eq!(got, right, "{fps} frames, a pause of {pause:?}, from {first:?} on")
            }
            match (pause > QUIET, fps) {
                (false, _) => assert_eq!(halves, 0),
                // it looks so rarely that the whole file is there when it looks again
                (true, 10) => assert_eq!(halves, 0),
                (true, 0) => assert!(halves > 0),
                (true, _) => assert_eq!(halves, 16),
            }
        }
    }
    std::fs::remove_dir_all(&folder).unwrap()
}

/// Every file of the game begins the wait anew, also one of a library, and one that is not there yet. Nothing else does.
#[test]
fn every_file_of_the_game_begins_the_wait_anew() {
    let folder = folder("every");
    let put = |name: &str, text: &str| {
        let path = folder.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap()
    };
    let uses = "use near\nuse far\nuse library air\n";
    for (name, text) in
        [("nest.jk", uses), ("near.jk", ""), ("libraries/air/main.jk", "use strong\n"), ("libraries/air/strong.jk", "")]
    {
        put(name, text)
    }
    let (mut files, _) = GameFile::open(&folder.join("nest.jk"));
    /// At this time, in thousandths of a second, somebody writes this into that file.
    type Edit<'a> = (u64, &'a str, &'a str);
    // it looks every 10 ms, and every time somebody has written files that are not in the game
    let others = ["other.jk", "nest.new", "nest.jk.new", "strong.jk", "libraries/near.jk", "libraries/wind/main.jk"];
    let mut look = |edits: &[Edit]| {
        let mut got = vec![];
        for now in (10..=400).step_by(10) {
            edits.iter().filter(|e| e.0 == now).for_each(|(_, name, text)| put(name, text));
            others.iter().for_each(|name| put(name, &format!("// {now}\n")));
            got.extend(later(&mut files, ms(10)).new_files().map(|f| (now, f.0)))
        }
        assert_eq!(got.len(), 1);
        got.remove(0)
    };
    // less than the wait lies between two of these, so they are one change
    let main = format!("{uses}// new\n");
    let edits = [
        (10, "nest.jk", &*main),
        (50, "libraries/air/strong.jk", "// new\n"),
        (90, "near.jk", "// new\n"),
        (130, "far.jk", "// new\n"),
        (170, "libraries/air/main.jk", "use strong\n// new\n"),
    ];
    let (when, all) = look(&edits);
    assert!(when == 220 && edits.iter().all(|e| all.contains(&(e.1.into(), e.2.into()))), "{when}: {all:?}");
    // That a file is new to the game only shows when the others have been read, at 60. From then on, it has to be left alone as well
    let (one, two) = (format!("{uses}use egg\n"), format!("{uses}use egg\nuse yolk\n"));
    let (half, whole) = ("part Shell { n = 1 }\n", "part Shell { n = 1 }\npart Egg { n = 1 }\n");
    let (when, all) = look(&[(10, "nest.jk", &one), (40, "egg.jk", half), (80, "egg.jk", whole)]);
    assert!(when == 130 && all.contains(&("egg.jk".into(), whole.into())), "{when}: {all:?}");
    assert_eq!(look(&[(10, "yolk.jk", ""), (10, "nest.jk", &two)]).0, 110);
    std::fs::remove_dir_all(&folder).unwrap()
}

/// Every tick adds what the rules say, so one tick by other rules shows for ever. And the host gives `kept` a value that is nowhere else.
const NEST: &str = "use strong
object Nest {
    tuning { by = 1 }
    strong: Strong
    kept = 0
    left = 0
    on update { left += by * strong.times() } // größer
}
";
const STRONG: &str = "part Strong {
    function times() { return 1 }
}
";
impl Game {
    /// A game whose frames take this long. Its ticks are as far apart as ever.
    fn slow(at: PathBuf, src: &str, frame: Duration) -> Game {
        let mut g = Game::at(at, src);
        g.app.insert_resource(TimeUpdateStrategy::ManualDuration(frame));
        g.frame = frame;
        g
    }
    fn kept(&self) -> f32 {
        let w = self.app.world();
        w.non_send::<Juke>().get(w.resource::<First>().0, "kept").unwrap()
    }
    fn keep(&mut self, value: f32) {
        let first = self.app.world().resource::<First>().0;
        assert!(self.app.world_mut().non_send_mut::<Juke>().set(first, "kept", value))
    }
    fn ticks(&self) -> u128 {
        let time = self.app.world().resource::<Time<Fixed>>();
        time.elapsed().as_nanos() / time.timestep().as_nanos()
    }
    /// Plays while somebody does this, and until everything must be in. Gives back how much a tick has added, every time that it is
    /// something else, and what the plugin has said.
    fn play(&mut self, steps: &[Step]) -> (Vec<f32>, Vec<Saved>) {
        let (mut by, mut said, mut now) = (vec![], vec![], Duration::ZERO);
        let end = steps.last().unwrap().0 + QUIET + self.frame * 4;
        let (mut steps, ticks) = (steps.iter().peekable(), self.ticks());
        while now < end {
            now += self.frame;
            while let Some((_, does)) = steps.next_if(|s| s.0 <= now) {
                does()
            }
            let before = (self.ticks(), self.left());
            self.tick(0.0, false);
            let n = (self.ticks() - before.0) as f32;
            if n > 0.0 {
                by.push((self.left() - before.1) / n)
            }
            said.extend(self.app.world_mut().resource_mut::<Messages<Saved>>().drain())
        }
        // the game goes on all the time, also while the plugin waits
        assert!((self.ticks() - ticks).abs_diff(now.as_millis() * 60 / 1000) <= 1);
        by.dedup();
        (by, said)
    }
}

/// What a program leaves in the files for a moment while it writes them can be a game as well: without a field, with other tuning, or
/// with other rules. Nothing of that gets into the world, and neither does what is no game at all. Nobody hears of a mistake either.
///
/// If it stops for too long, half of it gets in, and the world does not come back from that. So whoever writes such files had better
/// replace them.
#[test]
fn a_running_game_loses_nothing_to_half_written_files() {
    let folder = folder("slowly");
    let (main, other) = (folder.join("nest.jk"), folder.join("strong.jk"));
    let (field, line) = ("    kept = 0\n", "    // hello\n");
    let new = NEST.replace("by = 1", "by = 2").replace(field, &format!("{line}{field}"));
    let strong = STRONG.replace("return 1", "return 3");
    let over = new.find(line).unwrap() + line.len();
    let text = |from: &str, to: &str| new.replace(from, to).into_bytes();
    let halves: [(&str, bool, Vec<u8>, &str); 11] = [
        ("without a field", true, text(field, ""), &strong),
        ("with the values from the beginning", true, text("by = 2", "by = 100"), &strong),
        ("with other rules", true, text("left += by", "left = by"), &strong),
        ("only one of two files", true, new.clone().into(), STRONG),
        ("only the other one", true, NEST.into(), &strong),
        // from the front over the old text. The new line is as long as the one with the field
        ("the beginning of the new text in the old one", true, [&new[..over], &NEST[over..]].concat().into(), &strong),
        ("nothing", false, vec![], &strong),
        ("nothing in the other one", false, new.clone().into(), ""),
        ("the first half", false, new[..new.len() / 2].into(), &strong),
        ("everything up to the middle of a letter", false, new[..new.find("größer").unwrap() + 2].into(), &strong),
        ("the new text, and the end of the old one", false, [&*new, "}\n"].concat().into(), &strong),
    ];
    let put = |nest: &[u8], strong: &str| {
        std::fs::write(&main, nest).unwrap();
        std::fs::write(&other, strong).unwrap()
    };
    let (old, whole) = (|| put(NEST.as_bytes(), STRONG), || put(new.as_bytes(), &strong));
    let is_live = |said: &[Saved]| matches!(said, [Saved::Live { .. }]);
    for fps in [30, 60, 144] {
        std::fs::write(&other, STRONG).unwrap();
        let mut g = Game::slow(main.clone(), NEST, Duration::from_secs(1) / fps);
        g.keep(7.0);
        for (n, (name, _, nest, more)) in halves.iter().enumerate() {
            let half = || put(nest, more);
            for (i, pause) in PAUSES.map(ms).into_iter().filter(|p| *p <= QUIET).enumerate() {
                let first = g.frame * ((n * 5 + i * 3) % 16) as u32 / 16;
                let (by, said) = g.play(&[(first, &half), (first + pause, &whole)]);
                let all = (by == [1.0, 6.0], is_live(&said), g.kept());
                assert_eq!(
                    all,
                    (true, true, 7.0),
                    "{fps} frames, {name} for {pause:?}: {by:?}, {} answers",
                    said.len()
                );
                let (by, said) = g.play(&[(first, &old)]);
                assert!(by == [6.0, 1.0] && is_live(&said) && g.kept() == 7.0)
            }
        }
        // whoever writes into another file first, and then gives that one the name, can take as long as it likes
        for (name, _, nest, _) in &halves {
            let (new_main, new_other) = (main.with_extension("new"), other.with_extension("new"));
            let half = || std::fs::write(&new_main, nest).unwrap();
            let rest = || {
                std::fs::write(&new_main, &new).unwrap();
                std::fs::write(&new_other, &strong).unwrap();
                std::fs::rename(&new_main, &main).unwrap()
            };
            let last = || std::fs::rename(&new_other, &other).unwrap();
            let (by, said) = g.play(&[(ms(5), &half), (ms(205), &rest), (ms(245), &last)]);
            assert!(by == [1.0, 6.0] && is_live(&said) && g.kept() == 7.0, "{fps} frames, {name}, replaced: {by:?}");
            assert_eq!(g.play(&[(ms(5), &old)]).0, [6.0, 1.0])
        }
    }
    // this is what the wait does not rule out
    std::fs::write(&other, STRONG).unwrap();
    let mut g = Game::slow(main.clone(), NEST, Duration::from_secs(1) / 60);
    for (name, is_game, nest, more) in &halves {
        g.keep(7.0);
        let (by, said) = g.play(&[(ms(5), &|| put(nest, more)), (ms(105), &whole)]);
        let is_lost = by != [1.0, 6.0] || g.kept() != 7.0;
        assert_eq!(is_lost, *is_game, "{name}: {by:?}, {}", g.kept());
        match &said[..] {
            [Saved::Live { .. }, Saved::Live { .. }] => assert!(is_game, "{name}"),
            [Saved::Refused { .. }, Saved::Live { .. }] | [Saved::Live { .. }] => assert!(!is_game, "{name}"),
            _ => panic!("{name}: {} answers", said.len()),
        }
        assert_eq!(g.play(&[(ms(5), &old)]).0.last(), Some(&1.0))
    }
    drop(g);
    std::fs::remove_dir_all(&folder).unwrap()
}

/// A save can wait for a task to end. If somebody has begun to write something newer by then, it stays out, also as long as nobody
/// knows yet whether the newer one is finished.
#[test]
fn what_waits_for_a_task_gives_way_to_something_newer() {
    let folder = folder("waits");
    let (main, away) = (folder.join("nest.jk"), folder.join("nest.away"));
    let old = "object Nest {
    tuning { by = 1 }
    input: Input
    used = 1
    left = 0
    on update {
        if input.jump.pressed { start rest() }
        left += by
    }
    task rest() {
        wait 0.5s
        used += 1
    }
}
";
    // Without a field that the task uses. If this got in, what is in the field would be lost, also if the newest version has it again
    let without = |by: &str| old.replace("    used = 1\n", "").replace("used += 1", "left += 0").replace("by = 1", by);
    let mut g = Game::at(main.clone(), old);
    g.frame = Duration::from_secs_f64(1.0 / 60.0);
    let put = |text: &str| std::fs::write(&main, text).unwrap();
    /// Everybody is back at the beginning, and the task has begun.
    fn begin(g: &mut Game, put: &dyn Fn()) {
        g.play(&[(Duration::ZERO, put)]);
        let first = g.app.world().resource::<First>().0;
        assert!(g.app.world_mut().non_send_mut::<Juke>().set(first, "used", 7.0));
        g.tick(0.0, true);
    }
    let used = |g: &Game| {
        let w = g.app.world();
        w.non_send::<Juke>().get(w.resource::<First>().0, "used")
    };
    let words = |said: &[Saved]| -> Vec<&str> {
        let word = |s: &Saved| match s {
            Saved::Live { .. } => "live",
            Saved::Waiting(_) => "waiting",
            Saved::Refused { .. } => "refused",
        };
        said.iter().map(word).collect()
    };
    let (back, waits) = (|| put(old), || put(&without("by = 10")));
    // the frame in which it gets in if nobody does anything else
    begin(&mut g, &back);
    waits();
    let said = |g: &mut Game| g.app.world_mut().resource_mut::<Messages<Saved>>().drain().collect::<Vec<_>>();
    let mut last = 0;
    let mut all = vec![];
    while all.len() < 2 && last < 100 {
        last += 1;
        g.tick(0.0, false);
        all.extend(said(&mut g))
    }
    assert!(words(&all) == ["waiting", "live"] && used(&g).is_none() && last > 20, "{last}");
    /// What somebody writes before this frame, how fast the game goes on and what it says then, and what is in the field.
    type Case<'a> = (&'a str, u32, &'a [u8], &'a [f32], &'a [&'a str], Option<f32>);
    let (newer, too) = (old.replace("by = 1", "by = 2"), without("by = 20"));
    let (newer, too) = (newer.as_bytes(), too.as_bytes());
    let cases: [Case; 10] = [
        ("newer", last - 10, newer, &[1.0, 2.0], &["waiting", "live"], Some(8.0)),
        ("newer", last - 1, newer, &[1.0, 2.0], &["waiting", "live"], Some(8.0)),
        ("newer", last, newer, &[1.0, 2.0], &["waiting", "live"], Some(8.0)),
        // nobody has done anything newer when the task ends. So this is as it should be
        ("newer", last + 1, newer, &[1.0, 10.0, 2.0], &["waiting", "live", "live"], Some(1.0)),
        ("broken", last - 10, b"object Nest {", &[1.0], &["waiting", "refused"], Some(8.0)),
        ("broken", last, b"object Nest {", &[1.0], &["waiting", "refused"], Some(8.0)),
        ("no text", last - 10, b"object Nest { // gr\xc3", &[1.0], &["waiting"], Some(8.0)),
        ("empty", last - 10, b"", &[1.0], &["waiting"], Some(8.0)),
        ("waits as well", last - 10, too, &[1.0, 20.0], &["waiting", "waiting", "live"], None),
        ("waits as well", last, too, &[1.0, 20.0], &["waiting", "live"], None),
    ];
    for (name, at, text, by, said, left) in cases {
        begin(&mut g, &back);
        let write = || std::fs::write(&main, text).unwrap();
        let (grown, told) = g.play(&[(Duration::ZERO, &waits), (g.frame * at, &write), (g.frame * 50, &|| ())]);
        assert_eq!((&grown[..], &words(&told)[..], used(&g)), (by, said, left), "{name}, before frame {at} of {last}")
    }
    // The files can also be as they were after all. Then it is no longer out of date, and nobody has to wait for anything
    begin(&mut g, &back);
    let (grown, told) =
        g.play(&[(Duration::ZERO, &waits), (g.frame * last, &|| std::fs::rename(&main, &away).unwrap())]);
    assert!(grown == [1.0] && words(&told) == ["waiting"] && used(&g) == Some(8.0), "{grown:?}");
    std::fs::rename(&away, &main).unwrap();
    g.tick(0.0, false);
    assert!(words(&said(&mut g)) == ["live"] && used(&g).is_none());
    // it does not use this file any more. So it is not out of date because of what happens in there
    let busy = |n: usize| format!("part Busy {{ n = 1 }}\n// {}\n", "a".repeat(1 + n % 7));
    let write = |n: usize| std::fs::write(folder.join("busy.jk"), busy(n)).unwrap();
    let uses = || {
        write(0);
        put(&format!("use busy\n{old}"))
    };
    g.play(&[(Duration::ZERO, &uses), (g.frame * 20, &|| ())]);
    begin(&mut g, &|| ());
    let writes: Vec<_> = (0..30).map(|n| move || write(n)).collect();
    let writes = writes.iter().enumerate().map(|(n, f)| (g.frame * 2 * n as u32, f as &dyn Fn()));
    let steps: Vec<Step> = [(Duration::ZERO, &waits as &dyn Fn())].into_iter().chain(writes).collect();
    let (grown, told) = g.play(&steps);
    assert!(grown == [1.0, 10.0] && words(&told) == ["waiting", "live"] && used(&g).is_none(), "{grown:?}");
    drop(g);
    std::fs::remove_dir_all(&folder).unwrap()
}

/// As long as it waits, the plugin only looks. It reads everything once after that, and nothing in a frame without changes. An empty main
/// file is only the beginning of one, so nobody reads that either.
#[test]
fn nothing_is_read_while_it_waits() {
    let folder = folder("reads");
    let main = folder.join("nest.jk");
    let (text, more) = ("use near\nuse far\n", "use near\nuse far\n// more\n");
    let put = |text: &str| std::fs::write(&main, text).unwrap();
    ["near.jk", "far.jk"].iter().for_each(|name| std::fs::write(folder.join(name), "").unwrap());
    put(text);
    let reads = Arc::new(Mutex::new(0));
    let count = reads.clone();
    let tell = move |name: &str| *count.lock().unwrap() += (!name.is_empty()) as u32;
    let (mut files, _) = GameFile::open_while(&main, Some(Box::new(tell)));
    let mut look = |by: Duration| {
        let found = later(&mut files, by).new_files().is_some();
        (std::mem::take(&mut *reads.lock().unwrap()), found)
    };
    assert_eq!(look(ms(1)), (3, false), "these were read at the start");
    assert!((0..200).all(|_| look(ms(1)) == (0, false)));
    for text in [more, text] {
        put(text);
        assert!((0..50).all(|_| look(ms(1)) == (0, false)));
        assert_eq!(look(ms(1)), (3, true));
        assert!((0..200).all(|_| look(ms(1)) == (0, false)))
    }
    put("");
    assert!((0..200).all(|_| look(ms(1)) == (0, false)));
    put(more);
    assert!((0..50).all(|_| look(ms(1)) == (0, false)));
    assert_eq!(look(ms(1)), (3, true));
    // One of them is written every 40 ms. So the two others are read once, to see whether the game still has that one, and it stays closed
    put(text);
    for n in 0..400 {
        if n % 40 == 0 {
            std::fs::write(folder.join("near.jk"), format!("// {}\n", "a".repeat(1 + n / 40 % 7))).unwrap()
        }
        assert_eq!(look(ms(1)), (if n == 50 { 2 } else { 0 }, false), "{n}")
    }
    assert!((400..410).all(|_| look(ms(1)) == (0, false)));
    assert_eq!(look(ms(1)), (3, true));
    std::fs::remove_dir_all(&folder).unwrap()
}

/// A game that is only starting waits for nothing. So it can start with half of a file, and then it gets the rest like any other edit.
/// If it cannot start with what there is, it says so as soon as the files have been left alone.
#[test]
fn a_start_does_not_wait() {
    let folder = folder("start");
    let (main, other) = (folder.join("nest.jk"), folder.join("strong.jk"));
    std::fs::write(&other, STRONG).unwrap();
    let mut g = Game::slow(main.clone(), NEST, ms(10));
    // no time has passed for the plugin
    assert_eq!((g.kept(), g.left()), (0.0, 0.0));
    let (by, said) = g.play(&[(ms(5), &|| std::fs::write(&other, STRONG.replace("return 1", "return 3")).unwrap())]);
    assert!(by == [1.0, 3.0] && matches!(said[..], [Saved::Live { .. }]));
    std::fs::write(&main, "object Nest {").unwrap();
    let (files, all) = GameFile::open(&main);
    assert_eq!(all, Some(vec![("nest.jk".to_string(), "object Nest {".to_string())]));
    let looks: Vec<_> = (0..40).map(|n| ms(5) * n).collect();
    let all = taken(&mut files.retry(), &looks, &[]);
    assert!(all.len() == 1 && all[0].0 <= QUIET, "{all:?}");
    drop(g);
    std::fs::remove_dir_all(&folder).unwrap()
}

/// Somebody writes a file all the time, and then the game no longer uses it. That does not keep the edit out, wherever the game had it
/// from. And the plugin never opens a file that it sees changing.
///
/// If the game still has the file from somewhere else, nothing gets in before it is left alone.
#[test]
fn nobody_waits_for_a_file_that_the_game_no_longer_uses() {
    /// The files of a game, the one that somebody writes every 40 ms, what another one becomes, and how long that takes to get in.
    type Case<'a> = (&'a [(&'a str, &'a str)], &'a str, (&'a str, &'a str), Option<u64>);
    let (weather, climate) = (("nest.jk", "use weather\n"), ("climate.jk", "use weather\n"));
    let cases: [Case; 9] = [
        (&[weather], "weather.jk", ("nest.jk", "// new\n"), Some(50)),
        // through another file that the game goes on using, and through one that it does not use any more either
        (&[("nest.jk", "use climate\n"), climate], "weather.jk", ("climate.jk", "// new\n"), Some(50)),
        (&[("nest.jk", "use climate\n"), climate], "weather.jk", ("nest.jk", "// new\n"), Some(50)),
        // a library, a file inside of one, and a library that only another one uses
        (&[("nest.jk", "use library weather\n")], "libraries/weather/main.jk", ("nest.jk", "// new\n"), Some(50)),
        (
            &[("nest.jk", "use library weather\n"), ("libraries/weather/main.jk", "use wind\n")],
            "libraries/weather/wind.jk",
            ("libraries/weather/main.jk", "// new\n"),
            Some(50),
        ),
        (
            &[("nest.jk", "use library birds\n"), ("libraries/birds/main.jk", "use library weather\n")],
            "libraries/weather/main.jk",
            ("libraries/birds/main.jk", "// new\n"),
            Some(50),
        ),
        // another one comes instead, and nobody has watched that one yet
        (&[weather, ("sun.jk", "")], "weather.jk", ("nest.jk", "use sun\n"), Some(100)),
        // the game still has it, from another file or under another name
        (&[("nest.jk", "use weather\nuse climate\n"), climate], "weather.jk", ("nest.jk", "use climate\n"), None),
        (&[weather], "weather.jk", ("nest.jk", "use weather with Rain as Drops\n"), None),
    ];
    let folder = folder("busy");
    for (n, (files, busy, edit, after)) in cases.iter().enumerate() {
        for part in 0..4 {
            let root = folder.join(format!("{n}-{part}"));
            let put = |name: &str, text: &str| {
                let path = root.join(name);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(path, text).unwrap()
            };
            files.iter().chain([&(*busy, "")]).for_each(|(name, text)| put(name, text));
            let opened = Arc::new(Mutex::new(vec![]));
            let tell = {
                let opened = opened.clone();
                move |name: &str| opened.lock().unwrap().push(name.to_string())
            };
            let (mut files, _) = GameFile::open_while(&root.join("nest.jk"), Some(Box::new(tell)));
            opened.lock().unwrap().clear();
            // the edit comes at 100, and the last one of the others at 1,000 and something
            let (mut got, mut last) = (vec![], 0);
            for now in (0..1200).step_by(10) {
                if now % 40 == part * 10 && now <= 1000 {
                    // two that follow each other never have the same length
                    put(busy, &format!("// {}\n", "a".repeat(1 + now as usize / 40 % 7)));
                    last = now
                }
                if now == 100 {
                    put(edit.0, edit.1)
                }
                got.extend(later(&mut files, ms(10)).new_files().map(|f| (now, f.0)));
                assert!(now > 1000 || !opened.lock().unwrap().iter().any(|f| f == busy), "{n}: {busy} at {now}")
            }
            let right = (after.map_or(last + 50, |a| 100 + a), juke::Files::read(&root.join("nest.jk")).unwrap().0);
            assert_eq!(got, [right], "{n}, from {part} on")
        }
    }
    std::fs::remove_dir_all(&folder).unwrap()
}

/// Two files of a game change, and one of them is still being written when the other one has been left alone. What it named before still
/// counts then. So nobody has to get to know those files again, and wait for them once more.
#[test]
fn a_file_that_is_still_written_names_whom_it_named_before() {
    let folder = folder("still");
    let put = |name: &str, text: &str| std::fs::write(folder.join(name), text).unwrap();
    [("nest.jk", "use climate\n"), ("climate.jk", "use weather\n"), ("weather.jk", "")]
        .iter()
        .for_each(|f| put(f.0, f.1));
    let (mut files, _) = GameFile::open(&folder.join("nest.jk"));
    let looks: Vec<_> = (1..=40).map(|n| ms(5) * n).collect();
    let main = || put("nest.jk", "use climate\n// new\n");
    let (half, whole) = (|| put("climate.jk", "// n"), || put("climate.jk", "// new\nuse weather\n"));
    let got = taken(&mut files, &looks, &[(ms(5), &main), (ms(20), &half), (ms(65), &whole)]);
    assert!(got.len() == 1 && got[0].0 == ms(115) && got[0].1.len() == 3, "{got:?}");
    std::fs::remove_dir_all(&folder).unwrap()
}

/// A running game has a library that somebody writes all the time, and then its main file no longer uses it. That one is written in two
/// steps, and what is there in between lacks a field. Every tick goes by the old rules or by the new ones, and nothing gets lost.
#[test]
fn a_running_game_can_drop_a_file_that_somebody_always_writes() {
    let folder = folder("drops");
    let (main, library) = (folder.join("nest.jk"), folder.join("libraries/strong/main.jk"));
    std::fs::create_dir_all(library.parent().unwrap()).unwrap();
    let old = NEST.replace("use strong", "use library strong");
    let new =
        NEST.replace("use strong\n", "").replace("    strong: Strong\n", "").replace("by * strong.times()", "by * 2");
    let half = new.replace("    kept = 0\n", "");
    for fps in [30, 60, 144] {
        std::fs::write(&library, STRONG).unwrap();
        let mut g = Game::slow(main.clone(), &old, Duration::from_secs(1) / fps);
        g.keep(7.0);
        let others: Vec<_> = (0..25)
            .map(|n| {
                let (library, text) = (&library, format!("{STRONG}// {}\n", "a".repeat(1 + n % 7)));
                move || std::fs::write(library, &text).unwrap()
            })
            .collect();
        let edits: [(Duration, &dyn Fn()); 2] =
            [(ms(405), &|| std::fs::write(&main, &half).unwrap()), (ms(445), &|| std::fs::write(&main, &new).unwrap())];
        let mut steps: Vec<Step> =
            others.iter().enumerate().map(|(n, f)| (ms(40) * n as u32, f as &dyn Fn())).collect();
        steps.extend(edits);
        steps.sort_by_key(|s| s.0);
        // it is in before the library is left alone. After that, it does not matter what happens there
        let (by, said) = g.play(&steps[..steps.len() - 8]);
        assert!(by == [1.0, 2.0] && matches!(said[..], [Saved::Live { .. }]) && g.kept() == 7.0, "{fps}: {by:?}");
        let (by, said) = g.play(&[(ms(5), others.last().unwrap())]);
        assert!(by == [2.0] && said.is_empty() && g.kept() == 7.0)
    }
    std::fs::remove_dir_all(&folder).unwrap()
}

/// A game and two libraries, of which every file can name others.
struct Net {
    folder: PathBuf,
    /// For every file: whom it names, how often somebody has written it, and the first look that could see the last of that.
    files: Vec<(Vec<usize>, usize, u64)>,
}
impl Net {
    const FILES: [&str; 8] = [
        "nest.jk",
        "a.jk",
        "b.jk",
        "c.jk",
        "libraries/x/main.jk",
        "libraries/x/in.jk",
        "libraries/y/main.jk",
        "libraries/y/in.jk",
    ];
    /// What each of them can write after `use`, and which file that is.
    const USES: [&[(&str, usize)]; 8] = [
        &[("a", 1), ("b", 2), ("c", 3), ("library x", 4), ("library y", 6)],
        &[("nest", 0), ("b", 2), ("c", 3), ("library x", 4)],
        &[("a", 1), ("c", 3), ("library y", 6)],
        &[("a", 1), ("b", 2), ("library x", 4)],
        &[("in", 5), ("library y", 6)],
        &[("main", 4), ("library y", 6)],
        &[("in", 7)],
        &[("main", 6)],
    ];
    fn text(&self, file: usize) -> String {
        let uses = self.files[file].0.iter().map(|u| format!("use {}\n", Net::USES[file][*u].0));
        // Those that follow each other never have the same length, whatever they name. On some systems, they can have the same date
        uses.collect::<String>() + &format!("// {}\n", "a".repeat(1 + self.files[file].1 % 5 * 50))
    }
    fn write(&mut self, file: usize, now: u64) {
        (self.files[file].1, self.files[file].2) = (self.files[file].1 + 1, now);
        std::fs::write(self.folder.join(Net::FILES[file]), self.text(file)).unwrap()
    }
    /// The same, and it names others now.
    fn edit(&mut self, file: usize, now: u64, rng: &mut divide::Rng) {
        self.files[file].0 = (0..Net::USES[file].len()).filter(|_| rng.below(5) < 2).collect();
        self.write(file, now)
    }
    /// The files that the game has now, in the order in which they are named.
    fn has(&self) -> Vec<usize> {
        let (mut all, mut i) = (vec![0], 0);
        while let Some(&file) = all.get(i) {
            let uses = self.files[file].0.iter().map(|u| Net::USES[file][*u].1);
            all.extend(uses.filter(|u| !all.contains(u)).collect::<Vec<_>>());
            i += 1
        }
        all
    }
    fn all(&self) -> Vec<(String, String)> {
        self.has().into_iter().map(|f| (Net::FILES[f].to_string(), self.text(f))).collect()
    }
}
/// Random games with libraries. Some files are written all the time, and others come to name other files than before. Whatever the
/// plugin hands over is what is there, and each of its files has been left alone. And as soon as that is so for all files that the game
/// has now, it gets in. `GAMES=100000` tries more.
#[test]
fn a_game_gets_in_once_its_own_files_are_left_alone() {
    let folder = folder("random");
    ["libraries/x", "libraries/y"].iter().for_each(|f| std::fs::create_dir_all(folder.join(f)).unwrap());
    let mut rng = divide::Rng(0x5be0_cd19_137e_2179);
    let (mut dropped, mut kept) = (0, 0);
    for game in 0..std::env::var("GAMES").map_or(150, |n| n.parse().unwrap()) {
        let mut net = Net { folder: folder.clone(), files: vec![(vec![], 0, 0); 8] };
        (0..8).for_each(|f| net.edit(f, 0, &mut rng));
        let (mut files, found) = GameFile::open(&folder.join("nest.jk"));
        let mut got = net.all();
        assert_eq!(found.as_ref(), Some(&got));
        // Some files are written every few milliseconds, with less than the wait in between, until everybody stops at 1,000. Of the
        // others, some are edited before 300
        let (busy, free): (Vec<_>, Vec<_>) = (0..8).partition(|f| *f > 0 && rng.below(4) == 0);
        let busy: Vec<(usize, u64)> = busy.into_iter().map(|f| (f, 5 + rng.below(40) as u64)).collect();
        let edits = 1 + rng.below(4);
        let edits: Vec<_> = (0..edits).map(|_| (1 + rng.below(300) as u64, free[rng.below(free.len())])).collect();
        let is_busy = |net: &Net| net.has().iter().any(|f| busy.iter().any(|b| b.0 == *f));
        let had_busy = is_busy(&net);
        let (mut now, mut alone) = (0, None);
        while now < 1200 {
            let before = now;
            now += 1 + rng.below(30) as u64;
            for (_, f) in edits.iter().filter(|e| before < e.0 && e.0 <= now) {
                net.edit(*f, now, &mut rng)
            }
            for (f, _) in busy.iter().filter(|b| now <= 1000 && now / b.1 > before / b.1) {
                net.write(*f, now)
            }
            let what =
                || format!("game {game} at {now}, {busy:?} are busy, edits {edits:?}, left alone since {alone:?}");
            let is_alone = net.has().iter().all(|f| net.files[*f].2 + 50 <= now);
            if let Some((new, _)) = later(&mut files, ms(now - before)).new_files() {
                assert!(is_alone && new == net.all(), "{}: this is not it, or only just now: {new:?}", what());
                got = new
            }
            // Files that are new to the game are known from then on at the latest, and have to be left alone as well
            let since = alone.filter(|_| is_alone).unwrap_or(now);
            assert!(!is_alone || now < since + 50 || got == net.all(), "{}: it is not in: {:?}", what(), net.all());
            alone = is_alone.then_some(since);
            if before <= 1000 && now > 1000 {
                (dropped, kept) = (dropped + (had_busy && !is_busy(&net)) as u32, kept + is_busy(&net) as u32)
            }
        }
    }
    assert!(dropped > 5 && kept > 5, "{dropped} games dropped such a file, and {kept} still had one");
    std::fs::remove_dir_all(&folder).unwrap()
}

/// How long it takes from a save until the game gets it, by the real clock. That shows in the log of every system. It takes longer if a
/// machine is busy, and never less than the wait.
#[test]
fn a_save_gets_in_soon_after() {
    let folder = folder("soon");
    let main = folder.join("nest.jk");
    for fps in [30, 60, 144] {
        let frame = Duration::from_secs(1) / fps;
        std::fs::write(&main, "object Nest { n = 1 }\n").unwrap();
        let (mut files, _) = GameFile::open(&main);
        let (begin, mut frames) = (Instant::now(), 0);
        let mut took: Vec<_> = (0..7)
            .map(|n| {
                // at another point of a frame every time, and not right after the last one: some systems would give both the same date
                let part = frame * n / 7;
                std::thread::sleep(frame * 3 + part);
                std::fs::write(&main, format!("object Nest {{ n = {} }}\n", n + 2)).unwrap();
                let written = Instant::now();
                std::thread::sleep(frame - part);
                frames += 4;
                while files.new_files().is_none() {
                    std::thread::sleep(frame);
                    frames += 1;
                    assert!(written.elapsed() < Duration::from_secs(60), "it never gets in")
                }
                written.elapsed()
            })
            .collect();
        let long = begin.elapsed() / frames;
        took.sort();
        let [middle, most, long] = [took[3], took[6], long].map(|t| t.as_secs_f64() * 1000.0);
        // a busy machine is late with every frame
        let said = format!("a save, with {long:.0} ms from frame to frame: {middle:.0} ms, {most:.0} at most");
        writeln!(std::io::stderr(), "{said}").unwrap();
        assert!(took[0] >= QUIET, "{took:?}")
    }
    std::fs::remove_dir_all(&folder).unwrap()
}
