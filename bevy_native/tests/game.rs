//! A game that makes and destroys its own objects, inside Bevy and without a window.
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use lab::{Controls, LabPlugin, Note, Saved};
use std::path::PathBuf;
use volley_bevy_native::{Cue, First, GamePlugin, Object, Place, ffi::Volley};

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
        let path = std::env::temp_dir().join(format!("volley-game-{}-{name}", std::process::id()));
        std::fs::write(&path, src).unwrap();
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            LabPlugin { hz: 60 },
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
        w.non_send::<Volley>().get(w.resource::<First>().0, "left").unwrap()
    }
    fn save(&mut self, text: &str) -> Vec<Saved> {
        std::thread::sleep(std::time::Duration::from_millis(15));
        std::fs::write(&self.path, text).unwrap();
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
}
