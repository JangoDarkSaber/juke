//! A game that makes and destroys its own objects, inside Bevy and without a window.
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use juke_bevy::{Controls, Cue, First, GameFile, GamePlugin, HostPlugin, Juke, Note, Object, Place, QUIET, Saved};
use std::{
    collections::BTreeMap,
    io::Write,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime},
};

#[path = "../../../tests/divide/mod.rs"]
mod divide;
#[path = "../../../tests/linked/mod.rs"]
mod linked;
mod quiet;
#[path = "../../../tests/shelf/mod.rs"]
mod shelf;

const SRC: &str = "
object Nest {
    tuning { most = 5 }
    body: Body(radius: 1m)
    input: Input
    left = 0
    on update {
        body.velocity = input.direction * 6m/s
        if input.jump.pressed and all(Bird).count < most {
            let bird = make Bird(nest: self) at body.place + vec(0m, 2m, 0m)
            bird.body.velocity.y = 3m/s
            cue(\"chirp\")
            // this one is gone before anybody can see it
            let ghost = make Bird(nest: self) at body.place
            destroy ghost
        }
    }
}
object Bird {
    body: Body(radius: 0.2m)
    nest: Nest?
    on update {
        if body.place.y > 5m {
            if nest { nest.left += 1 }
            cue(\"gone\")
            destroy self
        }
    }
}";
struct Game {
    app: App,
    path: PathBuf,
    /// How much later it is in the next frame, for the plugin. If nothing says otherwise, files that have not changed since the last
    /// frame have been left alone for long enough.
    frame: Duration,
}
/// Lets this much time pass for the plugin. Then it does not matter how long a test takes.
fn later(files: &mut GameFile, by: Duration) -> &mut GameFile {
    files.clock = Some(files.clock.unwrap_or_else(Instant::now) + by);
    files
}
impl Game {
    fn new(name: &str, src: &str) -> Game {
        Game::at(std::env::temp_dir().join(format!("juke-game-{}-{name}", std::process::id())), src)
    }
    fn at(path: PathBuf, src: &str) -> Game {
        std::fs::write(&path, src).unwrap();
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            HostPlugin { hz: 60 },
            GamePlugin { path: path.clone(), built_in: SRC, first: "Nest" },
        ))
        .insert_resource(TimeUpdateStrategy::FixedTimesteps(1));
        app.update();
        Game { app, path, frame: QUIET }
    }
    /// One tick. Gives back the cues.
    fn tick(&mut self, x: f32, jump: bool) -> Vec<Cue> {
        let mut c = self.app.world_mut().resource_mut::<Controls>();
        (c.direction.x, c.jump) = (x, jump);
        later(&mut self.app.world_mut().resource_mut::<GameFile>(), self.frame);
        self.app.update();
        self.app.world_mut().resource_mut::<Messages<Cue>>().drain().collect()
    }
    fn birds(&mut self) -> Vec<(Entity, Place)> {
        let w = self.app.world_mut();
        w.query::<(Entity, &Object, &Place)>().iter(w).filter(|b| b.1.kind == "Bird").map(|b| (b.0, *b.2)).collect()
    }
    fn left(&self) -> f32 {
        let w = self.app.world();
        w.non_send::<Juke>().get(w.resource::<First>().0, "left").unwrap()
    }
    fn save(&mut self, text: &str) -> Vec<Saved> {
        self.save_to(&self.path.clone(), text)
    }
    fn save_to(&mut self, path: &std::path::Path, text: &str) -> Vec<Saved> {
        std::thread::sleep(std::time::Duration::from_millis(15));
        std::fs::write(path, text).unwrap();
        self.answers()
    }
    /// Does this while the plugin reads a file of this name the next time.
    fn while_reading(&mut self, file: &'static str, does: impl FnOnce() + Send + Sync + 'static) {
        let mut does = Some(does);
        let tell = move |name: &str| {
            if let Some(does) = does.take_if(|_| name == file) {
                does()
            }
        };
        self.app.world_mut().resource_mut::<GameFile>().while_reading = Some(Box::new(tell))
    }
    /// What it says in the next few ticks about files that somebody has saved.
    fn answers(&mut self) -> Vec<Saved> {
        let mut out = vec![];
        for _ in 0..4 {
            self.tick(0.0, false);
            out.extend(self.app.world_mut().resource_mut::<Messages<Saved>>().drain())
        }
        out
    }
}
/// Gives a file this date. It is also the time at which the file was made then, and nobody can set that on Linux.
fn set_date(at: &Path, date: SystemTime) {
    let times = std::fs::FileTimes::new().set_modified(date);
    #[cfg(target_os = "macos")]
    let times = std::os::macos::fs::FileTimesExt::set_created(times, date);
    #[cfg(windows)]
    let times = std::os::windows::fs::FileTimesExt::set_created(times, date);
    std::fs::File::options().write(true).open(at).unwrap().set_times(times).unwrap()
}
impl Drop for Game {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

#[test]
fn entities_come_and_go_with_their_objects() {
    let mut g = Game::new("come-and-go", SRC);
    assert!(g.birds().is_empty());
    let cues = g.tick(0.0, true);
    assert_eq!(cues.iter().map(|c| &c.name[..]).collect::<Vec<_>>(), ["chirp"]);
    let birds = g.birds();
    assert_eq!((birds.len(), birds[0].1.now, birds[0].1.was), (1, Vec3::new(0.0, 2.0, 0.0), Vec3::new(0.0, 2.0, 0.0)));
    g.tick(0.0, false);
    let b = g.birds()[0];
    assert!(b.0 == birds[0].0 && b.1.was == birds[0].1.now && (b.1.now.y - 2.05).abs() < 1e-5);
    // two of them, the second one from further to the right
    for _ in 0..10 {
        g.tick(1.0, false);
    }
    g.tick(0.0, true);
    let birds = g.birds();
    assert!(birds.len() == 2 && (birds[1].1.now.x - 1.0).abs() < 1e-5, "{birds:?}");
    // each leaves when it is high enough, and is drawn until then
    let (mut gone, mut ticks) = (vec![], 0);
    while !g.birds().is_empty() {
        gone.extend(g.tick(0.0, false).into_iter().map(|c| (c.name, c.at.x.round())));
        ticks += 1;
        assert!(ticks < 100)
    }
    assert_eq!(gone, [("gone".to_string(), 0.0), ("gone".to_string(), 1.0)]);
    assert_eq!(g.left(), 2.0);
    assert!(g.app.world_mut().resource_mut::<Messages<Note>>().drain().next().is_none());
}

#[test]
fn the_file_can_be_changed_while_the_game_runs() {
    let mut g = Game::new("changed", SRC);
    g.tick(0.0, true);
    // a new field, a new rule and a new value, for the bird that is flying already
    let new = SRC
        .replace("    nest: Nest?\n", "    nest: Nest?\n    loud = true\n")
        .replace("cue(\"gone\")", "if loud { cue(\"bye\") }")
        .replace("most = 5", "most = 1");
    assert!(
        matches!(&g.save(&new)[..], [Saved::Live { changes, .. }] if changes.len() == 1 && changes[0].name == "most")
    );
    g.tick(0.0, true);
    assert_eq!(g.birds().len(), 1);
    assert!(matches!(&g.save("object Nest {")[..], [Saved::Refused { .. }]));
    let mut cues = vec![];
    while !g.birds().is_empty() {
        cues.extend(g.tick(0.0, false).into_iter().map(|c| c.name))
    }
    assert_eq!(cues, ["bye"]);
}

/// What gameplay code says in a step that fails later still arrives, and is marked, so that nobody takes it for true.
#[test]
fn what_an_undone_step_said_is_marked_in_bevy_too() {
    let src = SRC
        .replace(
            "        if input.jump.pressed and all(Bird).count < most {",
            "        if left == 0 { say(\"fine\") }
        if input.jump.pressed {
            say(\"a bird comes\")
            let lost = make Bird(nest: self) at body.place
            pause.start(1s / left)
        }
        if input.jump.pressed and all(Bird).count < most {",
        )
        .replace("    left = 0\n", "    left = 0\n    pause: Countdown\n");
    let mut g = Game::new("undone", &src);
    let mut told = |jump| {
        g.tick(0.0, jump);
        let notes = g.app.world_mut().resource_mut::<Messages<Note>>().drain().collect::<Vec<_>>();
        assert!(g.birds().is_empty());
        notes
    };
    let first = told(false);
    assert_eq!(first.iter().map(|n| (n.fault, n.undone, &n.text[..])).collect::<Vec<_>>(), [(false, false, "fine")]);
    let then = told(true);
    let what = then.iter().map(|n| (n.fault, n.undone, n.text.split(" at line").next().unwrap())).collect::<Vec<_>>();
    assert_eq!(what, [(false, true, "fine"), (false, true, "a bird comes"), (true, false, "Nest.update stopped")]);
    assert_eq!(then[1].shown(), "a bird comes (undone, because this step failed)");
    assert_eq!(first[0].shown(), "fine");
}

#[test]
fn a_broken_file_does_not_stop_the_game_from_opening() {
    let mut g = Game::new("broken", "object Nest { on");
    assert_eq!(g.tick(0.0, true).len(), 1);
    assert_eq!(g.birds().len(), 1);
    // once it is right, it takes the place of what the program has brought with it. That is another text, and the bird stays
    let new = SRC.replace("cue(\"gone\")", "cue(\"bye\")");
    assert!(matches!(g.save(&new).last(), Some(Saved::Live { .. })));
    assert_eq!(g.birds().len(), 1);
    let mut cues = vec![];
    while !g.birds().is_empty() {
        cues.extend(g.tick(0.0, false).into_iter().map(|c| c.name))
    }
    assert_eq!(cues, ["bye"]);
}

/// Two files have a Bird, and the main file has another name for one of them. That is what Bevy calls it.
#[test]
fn two_files_can_have_an_object_of_the_same_name() {
    let folder = std::env::temp_dir().join(format!("juke-game-{}-names", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let at = SRC.find("object Bird").unwrap();
    let bird = |uses: &str| format!("{uses}\n{}", &SRC[at..]);
    std::fs::write(folder.join("near.jk"), bird("use nest")).unwrap();
    std::fs::write(folder.join("far.jk"), bird("use nest")).unwrap();
    let uses = "use near\nuse far with Bird as FarBird\n";
    let nest =
        SRC[..at].replace("make Bird(nest: self) at body.place + vec", "make FarBird(nest: self) at body.place + vec");
    let mut g = Game::at(folder.join("nest.jk"), &format!("{uses}{nest}"));
    g.tick(0.0, true);
    let kinds = |g: &mut Game| {
        let w = g.app.world_mut();
        let mut all: Vec<String> = w.query::<&Object>().iter(w).map(|o| o.kind.clone()).collect();
        all.sort();
        all
    };
    assert_eq!(kinds(&mut g), ["FarBird"]);
    // the names cannot be swapped while the game runs. Whoever draws a FarBird would draw the other one
    let swapped = format!("use near with Bird as FarBird\nuse far\n{nest}");
    match &g.save(&swapped)[..] {
        [Saved::Refused { file, line, message, .. }] => assert!(
            file == "nest.jk" && *line == 1 && message.starts_with("for the host, FarBird is Bird in far.jk"),
            "{file}:{line}: {message}"
        ),
        s => panic!("{} answers", s.len()),
    }
    assert_eq!(kinds(&mut g), ["FarBird"]);
    std::fs::remove_dir_all(&folder).unwrap();
}

/// What a file keeps to itself is a matter for code. Bevy sees a private bird under the name that the main file has for it, reads
/// and tunes what is private, and notices nothing if more or less of it is.
#[test]
fn bevy_sees_what_is_private() {
    let folder = std::env::temp_dir().join(format!("juke-game-{}-private", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let nest = "use bird with Bird as WildBird
object Nest {
    body: Body(radius: 1m)
    input: Input
    flock: Flock
    left = 0
    on update { if input.jump.pressed { flock.grow(self) } }
}
";
    let bird = "use nest
part Flock {
    tuning { private most = 1 }
    private made = 0
    function grow(home: Nest) {
        if made < most {
            made += 1
            make Bird(nest: home) at home.body.place + vec(0m, 2m, 0m)
        }
    }
}
private object Bird {
    private body: Body(radius: 0.2m)
    nest: Nest?
    on update { body.velocity.y = 3m/s }
}
";
    let bird_file = folder.join("bird.jk");
    std::fs::write(&bird_file, bird).unwrap();
    let mut g = Game::at(folder.join("nest.jk"), nest);
    let birds = |g: &mut Game| {
        let w = g.app.world_mut();
        let mut all = w.query::<(&Object, &Place)>();
        all.iter(w).filter(|b| b.0.kind == "WildBird").map(|b| b.1.now.y).collect::<Vec<_>>()
    };
    let first = |g: &Game| g.app.world().resource::<First>().0;
    let made = |g: &Game| g.app.world().non_send::<Juke>().get(first(g), "flock.made");
    g.tick(0.0, true);
    g.tick(0.0, false);
    assert_eq!((birds(&mut g).len(), made(&g)), (1, Some(1.0)));
    // it can be shown and changed from outside like every other value
    let who = first(&g);
    {
        let juke = g.app.world().non_send::<Juke>();
        assert!(juke.tuning().iter().any(|t| t.name == "flock.most"));
        assert_eq!(juke.tuned(who, "flock.most").map(|t| t.0), Some(1.0));
    }
    assert!(g.app.world_mut().non_send_mut::<Juke>().set_own(who, "flock.most", Some(2.0)));
    g.tick(0.0, true);
    assert_eq!((birds(&mut g).len(), made(&g)), (2, Some(2.0)));

    // the word goes and comes, and the birds fly on
    let height = birds(&mut g)[0];
    for text in [bird.replace("private ", ""), bird.to_string()] {
        let saved = g.save_to(&bird_file, &text);
        assert!(matches!(&saved[..], [Saved::Live { changes, .. }] if changes.is_empty()), "{text}");
        assert_eq!((birds(&mut g).len(), made(&g)), (2, Some(2.0)))
    }
    assert!(birds(&mut g)[0] > height);
    // code of another file gets no further than before
    let reads = nest.replace("flock.grow(self)", "left = flock.made");
    match &g.save(&reads)[..] {
        [Saved::Refused { file, line, message, .. }] => assert!(
            file == "nest.jk" && *line == 7 && message == "made is private in bird.jk, so only that file can use it",
            "{file}:{line}: {message}"
        ),
        s => panic!("{} answers", s.len()),
    }
    assert_eq!(birds(&mut g).len(), 2);
    std::fs::remove_dir_all(&folder).unwrap()
}

/// The game begins with the text that the program has brought with it, because there is a mistake in the file. Once that is right,
/// two files have a Bird, and nobody can say which of them the one from the beginning is.
#[test]
fn the_bird_from_the_beginning_is_not_taken_for_one_of_two() {
    let folder = std::env::temp_dir().join(format!("juke-game-{}-beginning", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let (nest, bird) = SRC.split_at(SRC.find("object Bird").unwrap());
    ["near.jk", "far.jk"].iter().for_each(|f| std::fs::write(folder.join(f), format!("use nest\n{bird}")).unwrap());
    let mut g = Game::at(folder.join("nest.jk"), "object Nest { on");
    g.tick(0.0, true);
    let two = format!("use near\nuse far with Bird as FarBird\n{nest}");
    match g.save(&two).last() {
        Some(Saved::Refused { file, message, .. }) => assert!(
            file == "near.jk" && message.starts_with("for the host, Bird is Bird in a file without a name"),
            "{file}: {message}"
        ),
        _ => panic!("this should be refused"),
    }
    assert_eq!(g.birds().len(), 1);
    // with one of them it is certain, and that one stays the same when the other one comes
    for text in [&format!("use near\n{nest}"), &two] {
        assert!(matches!(g.save(text).last(), Some(Saved::Live { .. })));
        assert_eq!(g.birds().len(), 1)
    }
    std::fs::remove_dir_all(&folder).unwrap();
}

/// The main file names another one. Both are watched, and so is one that is named and not there yet.
#[test]
fn a_game_in_several_files_is_watched_as_a_whole() {
    let folder = std::env::temp_dir().join(format!("juke-game-{}-files", std::process::id()));
    std::fs::create_dir_all(folder.join("wild")).unwrap();
    let at = SRC.find("object Bird").unwrap();
    let (nest, bird) = (format!("use wild/bird\n{}", &SRC[..at]), format!("use nest\n\n{}", &SRC[at..]));
    let bird_file = folder.join("wild/bird.jk");
    std::fs::write(&bird_file, &bird).unwrap();
    let mut g = Game::at(folder.join("nest.jk"), &nest);
    g.tick(0.0, true);
    assert_eq!(g.birds().len(), 1);

    // only the file of the bird changes, and the bird goes on flying
    let loud = bird.replace("cue(\"gone\")", "cue(\"bye\")");
    let height = g.birds()[0].1.now.y;
    assert!(matches!(&g.save_to(&bird_file, &loud)[..], [Saved::Live { .. }]));
    assert!(g.birds()[0].1.now.y > height);
    let refused = |s: Vec<Saved>| match &s[..] {
        [Saved::Refused { file, line, message, .. }] => (file.clone(), *line, message.clone()),
        _ => panic!("{} answers", s.len()),
    };
    let wrong = loud.replace("body.place.y > 5m", "body.place.y > 5s");
    let (file, line, message) = refused(g.save_to(&bird_file, &wrong));
    assert!(file == "wild/bird.jk" && line == 7 && message.contains("cannot compare"), "{file}:{line}: {message}");
    // nothing has changed since, so nobody hears of it again
    assert!((0..5).all(|_| g.tick(0.0, false).is_empty()));
    assert!(matches!(&g.save_to(&bird_file, &loud)[..], [Saved::Live { .. }]));

    // a file that is not there yet, and then it is
    let more = nest.replace("use wild/bird\n", "use wild/bird\nuse egg\n");
    let missing = ("nest.jk".to_string(), 2, "there is no file called egg.jk".to_string());
    assert_eq!(refused(g.save(&more)), missing);
    let egg = folder.join("egg.jk");
    assert!(matches!(&g.save_to(&egg, "object Egg { warm = 1 }\n")[..], [Saved::Live { .. }]));
    std::fs::remove_file(&egg).unwrap();
    let mut answers = vec![];
    for _ in 0..4 {
        g.tick(0.0, false);
        answers.extend(g.app.world_mut().resource_mut::<Messages<Saved>>().drain())
    }
    assert_eq!(refused(answers), missing);
    let mut cues = vec![];
    while !g.birds().is_empty() {
        cues.extend(g.tick(0.0, false).into_iter().map(|c| c.name))
    }
    assert_eq!(cues, ["bye"]);
    std::fs::remove_dir_all(&folder).unwrap();
}

/// A library that only another library uses is watched as well. An edit that does not go in leaves the whole game as it is, and the
/// message says which file it is about.
#[test]
fn libraries_are_watched_like_everything_else() {
    let folder = std::env::temp_dir().join(format!("juke-game-{}-libraries", std::process::id()));
    let put = |name: &str, text: &str| {
        let path = folder.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap()
    };
    let nest = "use library birds
object Nest {
    body: Body(radius: 1m)
    input: Input
    seen = 0
    on update {
        seen = all(Bird).count
        if input.jump.pressed { make Bird at body.place + vec(0m, 2m, 0m) }
    }
}
";
    let wind = "part Wind {\n    lift = 3m/s\n    strong: Strong\n}\n";
    let strong = "part Strong { times = 1 }\n";
    put(
        "libraries/birds/main.jk",
        "use library air
object Bird {
    body: Body(radius: 0.2m)
    wind: Wind
    on update {
        wind.blow(self)
        if body.place.y > 5m {
            cue(\"gone\")
            destroy self
        }
    }
}
"
        .replace("wind.blow(self)", "body.velocity.y = wind.lift")
        .as_str(),
    );
    put("libraries/air/main.jk", &format!("use strong\n{wind}"));
    put("libraries/air/strong.jk", strong);
    let mut g = Game::at(folder.join("nest.jk"), nest);
    g.tick(0.0, true);
    assert_eq!(g.birds().len(), 1);
    let height = |g: &mut Game| g.birds()[0].1.now.y;

    // a file that only a library knows that only another library uses
    let at = |name: &str| folder.join("libraries").join(name);
    let before = height(&mut g);
    assert!(matches!(&g.save_to(&at("air/strong.jk"), "part Strong { times = 2 }\n")[..], [Saved::Live { .. }]));
    assert!(height(&mut g) > before);
    let refused = |s: Vec<Saved>| match &s[..] {
        [Saved::Refused { file, line, message, .. }] => (file.clone(), *line, message.clone()),
        _ => panic!("{} answers", s.len()),
    };
    let wrong = |file: &str, line: u32, message: &str| (file.to_string(), line, message.to_string());
    assert_eq!(
        refused(g.save_to(&at("air/strong.jk"), "part Strong { times = 2m + 1 }\n")),
        wrong("libraries/air/strong.jk", 1, "cannot add a distance and a plain number")
    );
    // the game goes on, and the same file can be right again
    let before = height(&mut g);
    assert!((0..5).all(|_| g.tick(0.0, false).is_empty()));
    assert!(height(&mut g) > before);
    assert!(matches!(&g.save_to(&at("air/strong.jk"), strong)[..], [Saved::Live { .. }]));
    // what is inside of a library is for that one alone, also in an edit
    let inside = "Strong is inside of the library air, so only that library can use it";
    assert_eq!(
        refused(g.save(&nest.replace("    seen = 0\n", "    seen = 0\n    strong: Strong?\n"))),
        wrong("nest.jk", 6, inside)
    );
    assert!(matches!(&g.save(nest)[..], [Saved::Live { .. }]));

    // a library that is not there yet, and then it is, with a file that is not there yet
    let more = nest.replacen("use library birds\n", "use library birds\nuse library eggs\n", 1);
    let missing = "there is no library called eggs. Its main file would be libraries/eggs/main.jk";
    assert_eq!(refused(g.save(&more)), wrong("nest.jk", 2, missing));
    std::fs::create_dir_all(at("eggs")).unwrap();
    let missing =
        "there is no file called libraries/eggs/shell.jk. A library only finds its own files and other libraries";
    assert_eq!(
        refused(g.save_to(&at("eggs/main.jk"), "use shell\nobject Egg { warm = 1 }\n")),
        wrong("libraries/eggs/main.jk", 1, missing)
    );
    assert!(matches!(&g.save_to(&at("eggs/shell.jk"), "part Shell { thick = 1 }\n")[..], [Saved::Live { .. }]));
    let mut cues = vec![];
    while !g.birds().is_empty() {
        cues.extend(g.tick(0.0, false).into_iter().map(|c| c.name))
    }
    assert_eq!(cues, ["gone"]);

    // A message that has no room for how to keep the order says that there is more
    put(
        "libraries/birds/main.jk",
        "use library air\nuse library eggs\nobject Bird { n = 1 }\nobject Feather { n = 1 }\n",
    );
    put("libraries/eggs/main.jk", "object Nest { n = 1 }\n");
    put("libraries/air/main.jk", "object Gust { n = 1 }\n");
    let (file, line, message) = refused(g.save(nest));
    assert!(
        (&*file, line) == ("nest.jk", 1)
            && message.contains(" at the end. That puts ")
            && message.ends_with(" ... (juke check says all of it)"),
        "{file}:{line}: {message}"
    );
    std::fs::remove_dir_all(&folder).unwrap();
}

/// The plugin and `juke check` find the same files, whatever the game looks like: in the same order, and with the same names. That is
/// so for a library by itself as well.
#[test]
fn the_plugin_finds_the_same_files_as_the_command() {
    let folder = std::env::temp_dir().join(format!("juke-game-{}-find", std::process::id()));
    let mut rng = divide::Rng(0x510e_527f_ade6_82d1);
    for n in 0..30 {
        let (root, game) = (folder.join(n.to_string()), shelf::Shelf::new(&mut rng).files());
        for (name, text) in &game.0 {
            let path = root.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap()
        }
        let same = |main: &Path| {
            let all = juke::Files::read(main).unwrap().0;
            assert_eq!(GameFile::open(main).1.as_ref(), Some(&all), "{}", main.display());
            all
        };
        let mut found = same(&root.join("main.jk"));
        // everybody in the game is found, and nothing else is there
        found.sort();
        let mut all = game.0.clone();
        all.sort();
        assert_eq!(found, all);
        for (library, _) in game.0.iter().filter(|f| f.0.starts_with("libraries/") && f.0.matches('/').count() == 2) {
            let found = same(&root.join(library));
            assert_eq!(found[0].0, *library);
            assert!(juke::check::library(&juke::Files(found.clone())).is_ok(), "{library}: {found:?}")
        }
    }
    // small and capital letters differ on every machine, also where the disk does not care
    let root = folder.join("letters");
    std::fs::create_dir_all(root.join("More")).unwrap();
    for (name, text) in [("main.jk", "use wind\nuse more/gusts\n"), ("Wind.jk", ""), ("More/gusts.jk", "")] {
        std::fs::write(root.join(name), text).unwrap()
    }
    let (mut files, found) = GameFile::open(&root.join("main.jk"));
    let found = [juke::Files::read(&root.join("main.jk")).unwrap().0, found.unwrap()];
    assert!(found.iter().all(|f| f.len() == 1), "{found:?}");
    // once one of them has the right name, it is there
    std::fs::rename(root.join("Wind.jk"), root.join("wind.jk")).unwrap();
    assert!(later(&mut files, QUIET).new_files().is_none(), "it has to be left alone first");
    assert_eq!(later(&mut files, QUIET).new_files().map(|f| f.0.len()), Some(2));
    std::fs::remove_dir_all(&folder).unwrap();
}

/// A library can be a link to a folder that is somewhere else. The plugin and `juke check` find the same files then as well, whatever
/// way somebody writes: those of the game, and nothing from around the place where the link leads to. And an edit of one is seen.
///
/// A way begins in the folder that a process is in, so this test starts itself again in each of them.
#[test]
fn a_link_to_a_library_is_like_its_folder() {
    const WAYS: &str = "JUKE_TEST_WAYS";
    if let Ok(ways) = std::env::var(WAYS) {
        let wrong = ways.lines().filter(|way| std::panic::catch_unwind(|| look(way)).is_err());
        return assert_eq!(wrong.collect::<Vec<_>>(), Vec::<&str>::new());
    }
    let root = std::env::temp_dir().join(format!("juke-game-{}-links", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let mut from: BTreeMap<_, String> = BTreeMap::new();
    for (way, g) in linked::games(&root).iter().flat_map(linked::Shared::ways) {
        let line = format!("{}\t{}\t{}\t{}\n", way.path, g.folder.display(), g.library, g.real.display());
        *from.entry((way.here, way.shell)).or_default() += &line
    }
    let mut wrong = vec![];
    for ((here, shell), ways) in &from {
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "a_link_to_a_library_is_like_its_folder", "--nocapture"])
            .env(WAYS, ways)
            .envs(shell.as_ref().map(|s| ("PWD", s)))
            .current_dir(here)
            .output()
            .unwrap();
        if !out.status.success() {
            wrong.push(format!("in {}: {}", here.display(), String::from_utf8_lossy(&out.stderr)))
        }
    }
    assert!(wrong.is_empty(), "{} folders are wrong:\n{}", wrong.len(), wrong.join("\n"));
    std::fs::remove_dir_all(&root).unwrap()
}
/// Both look at a library that is there, and then somebody edits it. That is what the test above starts.
fn look(way: &str) {
    let [path, folder, library, real] = way.split('\t').collect::<Vec<_>>()[..] else { panic!("{way}") };
    let g = linked::Shared { folder: folder.into(), library: library.into(), real: real.into() };
    for file in ["main.jk", "demo.jk"] {
        let (main, all) = (PathBuf::from(format!("{path}{file}")), g.found(file));
        assert_eq!(juke::Files::read(&main).unwrap().0, all, "the command");
        let (mut files, found) = GameFile::open(&main);
        assert_eq!(found, Some(all), "the plugin");
        assert!(files.new_files().is_none(), "nobody has done anything");
        // the folder of everything is where the one that is called `shared` is
        let root = g.folder.ancestors().find(|f| f.join("shared").is_dir()).unwrap();
        for place in ["", "shared", "shared/weather"] {
            let other = root.join(place).join("libraries/weather");
            if other == g.real {
                continue;
            }
            let (other, text) = (other.join("clouds.jk"), std::fs::read_to_string(other.join("clouds.jk")).unwrap());
            std::fs::write(&other, format!("{text}// another one\n")).unwrap();
            assert!(
                (0..3).all(|_| later(&mut files, QUIET).new_files().is_none()),
                "{} is not in the game",
                other.display()
            )
        }
        let (at, text) = (g.real.join("clouds.jk"), std::fs::read_to_string(g.real.join("clouds.jk")).unwrap());
        for text in [format!("{text}// more\n"), text] {
            std::fs::write(&at, text).unwrap();
            assert!(later(&mut files, QUIET).new_files().is_none(), "it has to be left alone first");
            assert_eq!(later(&mut files, QUIET).new_files().map(|f| f.0), Some(g.found(file)), "after an edit");
            assert!(later(&mut files, QUIET).new_files().is_none(), "once is enough")
        }
    }
}

/// Two games share libraries that are only linked into their folders, and two more are demos in such a library. One edit reaches
/// all of them while they run. If nobody can take it, all go on as they were. Later, a link can lead to another folder.
#[test]
fn games_that_share_a_library_all_hear_of_an_edit() {
    let root = std::env::temp_dir().join(format!("juke-game-{}-shared", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let put = |name: &str, text: &str| {
        let path = root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap()
    };
    let strong = |times: &str| {
        format!(
            "part Strong {{\n    tuning {{ times = {times} }}\n    n = 0\n    function lift() {{ return 1m/s * times }}\n}}\n"
        )
    };
    // those of the games, others that one of them is to have later, and those that are only near
    for (place, times) in [("shared", "3"), ("other", "4"), ("libraries", "9"), ("shared/libraries", "9")] {
        put(
            &format!("{place}/birds/main.jk"),
            "use library air\nobject Bird {\n    body: Body(radius: 0.2m)\n    wind: Wind\n    on update { body.velocity.y = wind.lift() }\n}\n",
        );
        let wind = "use strong\npart Wind {\n    strong: Strong\n    function lift() { return strong.lift() }\n}\n";
        put(&format!("{place}/air/main.jk"), wind);
        put(&format!("{place}/air/strong.jk"), &strong(times))
    }
    put("shared/birds/eggs/blue.jk", "part Blue { n = 1 }\n");
    let up = Path::new("..").join("..");
    for (game, library) in [("farm", "birds"), ("farm", "air"), ("town", "birds"), ("town", "air")] {
        let libraries = root.join(game).join("libraries");
        std::fs::create_dir_all(&libraries).unwrap();
        if !linked::link(&up.join("shared").join(library), &libraries.join(library)) {
            return;
        }
    }
    let nest = "object Nest {
    body: Body(radius: 1m)
    input: Input
    on update { if input.jump.pressed { make Bird at body.place } }
}
";
    let mut games = [
        Game::at(root.join("farm/nest.jk"), &format!("use library birds\n{nest}")),
        Game::at(root.join("town/nest.jk"), &format!("use library birds\n{nest}")),
        // this one is a file of the library, and looks at it through the link
        Game::at(root.join("town/libraries/birds/demo.jk"), &format!("use main\n{nest}")),
        // and so is this one. Its way goes further in and comes back
        Game::at(root.join("farm/libraries/birds/eggs/../show.jk"), &format!("use main\n{nest}")),
    ];
    games.iter_mut().for_each(|g| _ = g.tick(0.0, true));
    /// How fast the only bird goes up in each of them.
    fn lifts(games: &mut [Game]) -> Vec<f32> {
        let one = |g: &mut Game| {
            let before = g.birds()[0].1.now.y;
            g.tick(0.0, false);
            ((g.birds()[0].1.now.y - before) * 60.0).round()
        };
        games.iter_mut().map(one).collect()
    }
    assert_eq!(lifts(&mut games), [3.0; 4]);
    let save = |games: &mut [Game], name: &str, text: &str| -> Vec<Vec<Saved>> {
        std::thread::sleep(std::time::Duration::from_millis(15));
        put(name, text);
        games.iter_mut().map(Game::answers).collect()
    };
    let live = |s: &Vec<Saved>| matches!(s[..], [Saved::Live { .. }]);

    assert!(save(&mut games, "shared/air/strong.jk", &strong("5")).iter().all(live));
    assert_eq!(lifts(&mut games), [5.0; 4]);
    for answers in save(&mut games, "shared/air/strong.jk", &strong("5m + 1")) {
        let [Saved::Refused { file, line, .. }] = &answers[..] else { panic!("{} answers", answers.len()) };
        assert_eq!((&file[..], *line), ("libraries/air/strong.jk", 2))
    }
    assert_eq!(lifts(&mut games), [5.0; 4]);
    for near in ["libraries/air/strong.jk", "shared/libraries/air/strong.jk"] {
        assert!(save(&mut games, near, &strong("8")).iter().all(Vec::is_empty), "{near} is in none of them")
    }
    assert!(save(&mut games, "shared/air/strong.jk", &strong("2")).iter().all(live));
    assert_eq!(lifts(&mut games), [2.0; 4]);
    // in one of the games, the link leads to another folder now
    let air = root.join("farm/libraries/air");
    linked::unlink(&air);
    assert!(linked::link(&up.join("other").join("air"), &air));
    let answers: Vec<_> = games.iter_mut().map(Game::answers).collect();
    assert!([0, 3].iter().all(|i| live(&answers[*i])) && answers[1..3].iter().all(Vec::is_empty));
    assert_eq!(lifts(&mut games), [4.0, 2.0, 2.0, 4.0]);
    let answers = save(&mut games, "shared/air/strong.jk", &strong("6"));
    assert!([0, 3].iter().all(|i| answers[*i].is_empty()) && answers[1..3].iter().all(live));
    assert_eq!(lifts(&mut games), [4.0, 6.0, 6.0, 4.0]);
    drop(games);
    std::fs::remove_dir_all(&root).unwrap()
}

/// A link can come to lead to another version of a library whose files are exactly as old and as long, as after copying them with
/// their dates. Nobody has saved anything, and the game takes the new version in all the same: as a whole, or not at all.
#[test]
fn another_version_can_look_the_same() {
    let root = std::env::temp_dir().join(format!("juke-game-{}-same", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let date = SystemTime::now() - Duration::from_secs(86_400);
    let age = |path: &Path| set_date(path, date);
    let put = |name: &str, text: &str| {
        let path = root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        age(&path)
    };
    // how fast something grows comes from both files, so it would show if a game had one of each version
    let version = |place: &str, lift: &str, times: &str| {
        let wind = "use strong\npart Wind {\n    strong: Strong\n    function lift()";
        put(&format!("{place}/air/main.jk"), &format!("{wind} {{ return strong.lift() * {times} }}\n}}\n"));
        put(
            &format!("{place}/air/strong.jk"),
            &format!("part Strong {{\n    function lift() {{ return {lift} }}\n}}\n"),
        )
    };
    for (place, lift, times) in [("one", "3", "1"), ("two", "4", "2"), ("new", "5", "3"), ("bad", "m", "2")] {
        version(place, lift, times);
        for file in ["main.jk", "strong.jk"] {
            let look = |place: &str| std::fs::metadata(root.join(place).join("air").join(file)).unwrap();
            let (this, one) = (look(place), look("one"));
            assert_eq!((this.modified().unwrap(), this.len()), (one.modified().unwrap(), one.len()));
            assert!(cfg!(target_os = "linux") || this.created().unwrap() == one.created().unwrap())
        }
    }
    let near = ["libraries", "one/libraries", "one/air/libraries", "two/air/libraries"];
    near.iter().for_each(|place| version(place, "9", "9"));
    let air = root.join("farm/libraries/air");
    std::fs::create_dir_all(air.parent().unwrap()).unwrap();
    let to = |place: &str| Path::new("..").join("..").join(place).join("air");
    if !linked::link(&to("one"), &air) {
        return;
    }
    let nest = "use library air
object Nest {
    body: Body(radius: 1m)
    input: Input
    wind: Wind
    left = 0
    on update { left += wind.lift() }
}
";
    let mut g = Game::at(root.join("farm/nest.jk"), nest);
    /// How fast it grows in the next ticks, and what it says about its files.
    fn next(g: &mut Game) -> (Vec<f32>, Vec<Saved>) {
        let (mut by, mut said) = (vec![], vec![]);
        for _ in 0..6 {
            let before = g.left();
            g.tick(0.0, false);
            by.push(g.left() - before);
            said.extend(g.app.world_mut().resource_mut::<Messages<Saved>>().drain())
        }
        by.dedup();
        (by, said)
    }
    // whoever hears of it is not told that it took a whole day
    let is_live = |said: &[Saved]| matches!(said, [Saved::Live { ms, .. }] if *ms < 3_600_000.0);
    let is_refused =
        |said: &[Saved]| matches!(said, [Saved::Refused { file, line: 2, .. }] if file == "libraries/air/strong.jk");
    let switch = |place: &str| {
        linked::unlink(&air);
        assert!(linked::link(&to(place), &air))
    };
    let edit = |name: &str, text: &str| std::fs::write(root.join(name), text).unwrap();
    let strong = |lift: &str| format!("part Strong {{\n    function lift() {{ return {lift} }}\n}}\n");

    age(&g.path);
    next(&mut g);
    let (by, said) = next(&mut g);
    assert!(by == [3.0] && said.is_empty(), "nobody has done anything");
    for (place, before, after) in [("two", 3.0, 8.0), ("one", 8.0, 3.0), ("new", 3.0, 15.0), ("two", 15.0, 8.0)] {
        switch(place);
        let (by, said) = next(&mut g);
        assert_eq!(by, [before, after], "{place}");
        assert!(is_live(&said), "{place}")
    }
    // It is read file by file, and somebody can change the link just then. There is a version with 3 and one with 8. With one file of
    // each, it would be 4 or 6
    let (main, strong_jk) = ("libraries/air/main.jk", "libraries/air/strong.jk");
    let change = |g: &mut Game, file, place: &str| {
        let (at, to) = (air.clone(), to(place));
        g.while_reading(file, move || {
            linked::unlink(&at);
            assert!(linked::link(&to, &at))
        })
    };
    for (first, then, after) in [("one", "two", 8.0), ("two", "one", 3.0)] {
        for file in [main, strong_jk] {
            switch("new");
            next(&mut g);
            change(&mut g, file, then);
            switch(first);
            let (by, said) = next(&mut g);
            assert_eq!(by, [15.0, after], "{first}, and {then} from {file} on");
            assert!(is_live(&said), "{first}, and {then} from {file} on")
        }
    }
    // if the other version is only there while one file is read, nothing of it shows any more when the plugin looks the next time
    for file in [main, strong_jk] {
        switch("new");
        next(&mut g);
        change(&mut g, file, "two");
        switch("one");
        (0..2).for_each(|_| _ = g.tick(0.0, false));
        switch("one");
        assert_eq!(next(&mut g).0, [15.0, 3.0], "two only while {file} is read")
    }
    // and if all is as before in the end, there is nothing to say
    change(&mut g, main, "one");
    switch("two");
    let (by, said) = next(&mut g);
    assert!(by == [3.0] && said.is_empty());
    // it is the same while a game is opened
    for (first, then) in [("one", "two"), ("two", "one")] {
        for file in [main, strong_jk] {
            switch(first);
            let (at, to) = (air.clone(), to(then));
            let mut is_first = true;
            let tell = move |name: &str| {
                if name == file && std::mem::take(&mut is_first) {
                    linked::unlink(&at);
                    assert!(linked::link(&to, &at))
                }
            };
            let found = GameFile::open_while(&g.path, Some(Box::new(tell))).1;
            assert_eq!(found, Some(juke::Files::read(&g.path).unwrap().0), "{first}, and {then} from {file} on")
        }
    }
    // it can also go away while it is read. Then the game stays as it is
    let at = air.clone();
    g.while_reading(strong_jk, move || linked::unlink(&at));
    switch("two");
    let (by, said) = next(&mut g);
    let is_missed = |w: &str| w.contains("there is no library called air");
    assert!(by == [3.0] && matches!(&said[..], [Saved::Refused { message, .. }] if is_missed(message)));
    assert!(linked::link(&to("two"), &air));
    let (by, said) = next(&mut g);
    assert!(by == [3.0, 8.0] && is_live(&said));
    // one that does not work changes nothing
    switch("bad");
    let (by, said) = next(&mut g);
    assert!(by == [8.0] && is_refused(&said));
    switch("two");
    let (by, said) = next(&mut g);
    assert!(by == [8.0] && is_live(&said));
    // the version from before has nothing to do with the game any more, and neither has what is around both
    for name in ["one/air/strong.jk"].into_iter().map(String::from).chain(near.map(|n| format!("{n}/air/strong.jk"))) {
        edit(&name, &strong("7 + 7"));
        let (by, said) = next(&mut g);
        assert!(by == [8.0] && said.is_empty(), "{name}")
    }
    edit("two/air/strong.jk", &strong("7 + 7"));
    let (by, said) = next(&mut g);
    assert!(by == [8.0, 28.0] && is_live(&said));
    // the link stays as it is, and another folder comes to the place where it leads to
    version("two", "4", "2");
    assert_eq!(next(&mut g).0, [28.0, 8.0]);
    std::fs::rename(root.join("two/air"), root.join("two/old")).unwrap();
    std::fs::rename(root.join("new/air"), root.join("two/air")).unwrap();
    let (by, said) = next(&mut g);
    assert!(by == [8.0, 15.0] && is_live(&said));
    // everything there is thrown away and made anew
    std::fs::remove_dir_all(root.join("two/air")).unwrap();
    version("two", "4", "2");
    let (by, said) = next(&mut g);
    assert!(by == [15.0, 8.0] && is_live(&said));
    // while somebody changes the link, it can be away for a moment
    linked::unlink(&air);
    g.tick(0.0, false);
    assert!(linked::link(&to("two"), &air));
    let (by, said) = next(&mut g);
    assert!(by == [8.0] && said.is_empty(), "it is the same as before");

    // a single file can be a link as well
    let pool = |place: &str, n: u32| put(&format!("{place}/pool.jk"), &format!("part Pool {{ n = {n} }}\n"));
    (pool("one", 1), pool("two", 2));
    put("farm/swim.jk", "use pool\nobject Duck { pool: Pool }\n");
    let (at, to) = (root.join("farm/pool.jk"), |place: &str| Path::new("..").join(place).join("pool.jk"));
    assert!(linked::link(&to("one"), &at));
    let (mut files, all) = GameFile::open(&root.join("farm/swim.jk"));
    assert!(all.unwrap()[1].1.contains("n = 1") && files.new_files().is_none());
    linked::unlink(&at);
    assert!(linked::link(&to("two"), &at));
    let mut is_taken = |n: u32| {
        assert!(later(&mut files, QUIET).new_files().is_none(), "it has to be left alone first");
        assert!(later(&mut files, QUIET).new_files().unwrap().0[1].1.contains(&format!("n = {n}")));
        assert!(later(&mut files, QUIET).new_files().is_none(), "once is enough")
    };
    is_taken(2);
    // many disks give the number of a file that is gone to the next one
    for n in 3..8 {
        std::thread::sleep(Duration::from_millis(15));
        std::fs::remove_file(root.join("two/pool.jk")).unwrap();
        pool("two", n);
        is_taken(n)
    }
    drop(g);
    std::fs::remove_dir_all(&root).unwrap()
}

/// The files of a game and of its library can change at any point: between two looks, and while any of them is read. Whatever the
/// plugin hands over was on the disk like that for as long as it has to be left alone, and still is. And the last of it is what is
/// there in the end. `GAMES=100000` tries more.
#[test]
fn whatever_happens_the_files_are_from_one_moment() {
    let root = std::env::temp_dir().join(format!("juke-game-{}-moment", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let date = SystemTime::now() - Duration::from_secs(86_400);
    /// A new file with this date.
    fn put(at: PathBuf, text: &str, date: SystemTime) {
        let _ = std::fs::remove_file(&at);
        std::fs::write(&at, text).unwrap();
        set_date(&at, date)
    }
    /// The versions of the library. One has a file more, and one names a file that is not there.
    const VERSIONS: [(&str, &str); 5] = [("new", ""), ("one", ""), ("two", ""), ("more", "gusts"), ("less", "waves")];
    /// What somebody can do: let the link lead to a version, take the link or a file away, put another file in its place, or write
    /// into it.
    #[derive(Clone, Copy, Debug)]
    enum Change {
        To(&'static str),
        Away,
        Lose(&'static str),
        Find(&'static str),
        Write(&'static str),
    }
    use Change::*;
    const ALL: [Change; 11] = [
        To("new"),
        To("one"),
        To("two"),
        To("more"),
        To("less"),
        Away,
        Lose("one/air/strong.jk"),
        Find("one/air/strong.jk"),
        Lose("more/air/gusts.jk"),
        Find("more/air/gusts.jk"),
        Write("two/air/strong.jk"),
    ];
    let change = move |root: &Path, what: Change| {
        let air = root.join("farm/libraries/air");
        if matches!(what, To(_) | Away) && air.is_symlink() {
            linked::unlink(&air)
        }
        match what {
            To(place) => assert!(linked::link(&Path::new("..").join("..").join(place).join("air"), &air)),
            Away => {}
            Lose(file) => _ = std::fs::remove_file(root.join(file)),
            Find(file) => put(root.join(file), "part Found { n = 1000 }\n", date),
            Write(file) => std::fs::write(root.join(file), "part Written { n = 2000 }\n").unwrap(),
        }
    };
    for (n, (place, more)) in VERSIONS.iter().enumerate() {
        std::fs::create_dir_all(root.join(place).join("air")).unwrap();
        let more = if more.is_empty() { String::new() } else { format!("use {more}\n") };
        put(root.join(place).join("air/main.jk"), &format!("use strong\n{more}part Wind {{ n = {n} }}\n"), date)
    }
    std::fs::create_dir_all(root.join("farm/libraries")).unwrap();
    let main = root.join("farm/nest.jk");
    put(main.clone(), "use library air\nobject Nest { wind: Wind }\n", date);
    /// Counts what the plugin does: every look, every file that it opens, and the end of reading. At some of these points, something
    /// changes.
    struct Clock {
        now: usize,
        plan: Vec<(usize, Change)>,
        /// What is there, after each of the changes.
        was: Vec<Vec<(String, String)>>,
    }
    let count = std::env::var("GAMES").map_or(300, |n| n.parse().unwrap());
    let mut rng = divide::Rng(0x3c6e_f372_fe94_f82b);
    // The plugin opens the game at the first four, and looks for the first time at the fifth. Something changes there, and something
    // else at one of the points that follow. Or nothing has changed before that, and the game is just being opened
    let first = ALL.map(|what| (5, what)).into_iter().chain([(0, To("new"))]);
    let pairs =
        first.flat_map(|first| (1..11).flat_map(move |after| ALL.map(|then| vec![first, (first.0 + after, then)])));
    // or there is another version, or none, and soon after that the same one again
    let moments = [(0, To("new")), (5, To("one")), (5, To("more"))].into_iter().flat_map(|first| {
        let back = move |at, then| (1..4).map(move |n| vec![first, (at, then), (at + n, first.1)]);
        (1..11).flat_map(move |after| ALL.into_iter().take(6).flat_map(move |then| back(first.0 + after, then)))
    });
    // a file is missed, and for a moment there is a version that misses another one. Then the first file comes
    let gusts = "more/air/gusts.jk";
    let missed = (6..10).flat_map(|at| {
        let less =
            move |n| vec![(1, Lose(gusts)), (1, To("more")), (at, To("less")), (at + n, To("more")), (30, Find(gusts))];
        (1..7).map(less)
    });
    let some =
        (0..count).map(|_| (0..1 + rng.below(6)).map(|_| (1 + rng.below(20), ALL[rng.below(ALL.len())])).collect());
    // and somebody who does not stop while the plugin tries to open the game
    let never = (1..=410).map(|at| (at, ALL[1 + at % 2])).collect();
    let some: Vec<Vec<_>> = some.collect();
    let all: Vec<Vec<_>> = pairs.chain(moments).chain(missed).chain([never]).collect();
    // between two looks, there is exactly as much time as is needed, or anything from a thousandth of a second on
    let all: Vec<_> =
        all.into_iter().map(|plan| (plan, false)).chain(some.into_iter().map(|plan| (plan, true))).collect();
    let mut wrong = vec![];
    'plans: for (plan, is_uneven) in &all {
        for (n, (place, _)) in VERSIONS.iter().enumerate() {
            put(root.join(place).join("air/strong.jk"), &format!("part Strong {{ n = {n} }}\n"), date)
        }
        put(root.join("more/air/gusts.jk"), "part Gusts { n = 3 }\n", date);
        if !root.join("farm/libraries/air").is_symlink()
            && !linked::link(&Path::new("..").join("..").join("new").join("air"), &root.join("farm/libraries/air"))
        {
            return;
        }
        change(&root, To("new"));
        let was = vec![juke::Files::read(&main).unwrap().0];
        let clock = Arc::new(Mutex::new(Clock { now: 0, plan: plan.clone(), was }));
        let next = {
            let (clock, root, main) = (clock.clone(), root.clone(), main.clone());
            move || {
                let mut c = clock.lock().unwrap();
                c.now += 1;
                let due: Vec<_> = c.plan.iter().filter(|p| p.0 == c.now).map(|p| p.1).collect();
                for what in due {
                    change(&root, what);
                    c.was.push(juke::Files::read(&main).unwrap().0)
                }
            }
        };
        let is = || clock.lock().unwrap().was.last().unwrap().clone();
        let last = plan.iter().map(|p| p.0).max().unwrap();
        let tell = next.clone();
        let (mut files, mut has) = GameFile::open_while(&main, Some(Box::new(move |_| tell())));
        let mut is_right = has == (last < 100).then(is);
        // in two, there is a file that only more has in the game, and somebody never stops writing that one
        let comes = |version: &str| plan.iter().any(|p| matches!(p.1, To(v) if v == version));
        let is_busy = comes("two") && comes("more");
        // when it was, and what there was: at every look, and after everything that the plugin does then
        let (mut now, mut left_alone) = (Duration::ZERO, Duration::ZERO);
        let mut there = vec![(now, is())];
        while left_alone < QUIET * 6 {
            let frame = if *is_uneven { Duration::from_millis(1 + rng.below(70) as u64) } else { QUIET };
            now += frame;
            next();
            if is_busy {
                std::fs::write(root.join("two/air/gusts.jk"), "a".repeat(1 + there.len() % 7)).unwrap()
            }
            there.push((now, is()));
            let new = later(&mut files, frame).new_files().map(|f| f.0);
            there.push((now, is()));
            if let Some(new) = new {
                let since = there.iter().rposition(|t| t.0 + QUIET <= now);
                is_right &= since.is_some_and(|i| there[i..].iter().all(|t| t.1 == new));
                has = Some(new)
            }
            if !is_right {
                wrong.push(format!("{plan:?}: nobody has written this like that, or only just now: {has:?}"));
                continue 'plans;
            }
            if clock.lock().unwrap().now > last {
                left_alone += frame
            }
        }
        if has != Some(is()) || (0..3).any(|_| later(&mut files, QUIET).new_files().is_some()) {
            wrong.push(format!("{plan:?}: this is not the last of it, or it comes again: {has:?}"))
        }
    }
    let some = wrong.iter().take(5).fold(String::new(), |all, w| all + w + "\n");
    assert!(wrong.is_empty(), "{} of {} went wrong:\n{some}", wrong.len(), all.len());
    std::fs::remove_dir_all(&root).unwrap()
}

/// In a frame in which nothing has changed, the plugin only asks what the system knows about the files. It reads none, so it does
/// not matter how long they are.
#[test]
fn a_frame_without_changes_reads_nothing() {
    let root = std::env::temp_dir().join(format!("juke-game-{}-quiet", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    /// How long this takes if nobody is in the way, in millionths of a second.
    fn time(mut does: impl FnMut()) -> f64 {
        let once = (0..100).map(|_| {
            let begin = Instant::now();
            does();
            begin.elapsed().as_secs_f64() * 1e6
        });
        once.fold(f64::MAX, f64::min)
    }
    let game = |name: &str, letters: usize| -> Vec<PathBuf> {
        let folder = root.join(name);
        std::fs::create_dir_all(&folder).unwrap();
        let all: Vec<_> = (0..40).map(|n| folder.join(format!("f{n}.jk"))).collect();
        let uses = (1..40).map(|n| format!("use f{n}\n")).collect::<String>();
        all[1..].iter().for_each(|f| std::fs::write(f, format!("// {}\n", "a".repeat(letters))).unwrap());
        std::fs::write(&all[0], uses).unwrap();
        all
    };
    let look = |all: &[PathBuf]| {
        let (mut files, found) = GameFile::open(&all[0]);
        assert_eq!(found.unwrap().len(), 40);
        time(|| assert!(files.new_files().is_none()))
    };
    let (short, long) = (game("short", 10), game("long", 1_000_000));
    let (few, many) = (look(&short), look(&long));
    // how it would be to ask the path, and then once more where it ends
    let twice = time(|| short.iter().for_each(|f| _ = std::hint::black_box((f.metadata(), f.canonicalize()))));
    // this shows in the log of every system, also if all is well
    let said =
        format!("40 files: {few:.0} us for a look, {many:.0} if they are long, {twice:.0} to ask each path twice");
    writeln!(std::io::stderr(), "{said}").unwrap();
    assert!(many < few * 3.0, "{said}");
    std::fs::remove_dir_all(&root).unwrap()
}
