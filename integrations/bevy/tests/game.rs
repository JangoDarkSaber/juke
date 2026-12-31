//! A game that makes and destroys its own objects, inside Bevy and without a window.
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use juke_bevy::{Controls, Cue, First, GamePlugin, HostPlugin, Juke, Note, Object, Place, Saved};
use std::path::PathBuf;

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
        Game { app, path }
    }
    /// One tick. Gives back the cues.
    fn tick(&mut self, x: f32, jump: bool) -> Vec<Cue> {
        let mut c = self.app.world_mut().resource_mut::<Controls>();
        (c.direction.x, c.jump) = (x, jump);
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
        let mut out = vec![];
        for _ in 0..4 {
            self.tick(0.0, false);
            out.extend(self.app.world_mut().resource_mut::<Messages<Saved>>().drain())
        }
        out
    }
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
