//! The runtime is compiled once in a process. Every world shares it, and after the last one its library and its folder are gone.
//! The next world gets them back without the C compiler.
use juke::{Options, Speed, Value, World};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

const GAME: &str = "object Hen { eggs = 0\nwarmth = 1\non update { eggs += 1\nwarmth = warmth / 3 + dt / 1s } }";

/// These tests look at every folder of this process, so they take turns.
fn alone() -> MutexGuard<'static, ()> {
    static ONE_BY_ONE: Mutex<()> = Mutex::new(());
    ONE_BY_ONE.lock().unwrap_or_else(|e| e.into_inner())
}
/// The folders of this process that have a file in them that is called like this.
fn folders_with(name: &str) -> Vec<PathBuf> {
    let ours = format!("juke-{}-", std::process::id());
    let all = std::fs::read_dir(std::env::temp_dir()).unwrap().map(|e| e.unwrap());
    let ours = all.filter(|e| e.file_name().to_string_lossy().starts_with(&ours)).map(|e| e.path());
    ours.filter(|p| p.join(name).exists()).collect()
}
fn library() -> String {
    format!("juke_rt{}", std::env::consts::DLL_SUFFIX)
}
/// Whether the C compiler was here. It needs the source, and nobody else puts that into the folder.
fn is_compiled(folder: &Path) -> bool {
    folder.join("juke_rt.c").exists()
}
fn open(speed: Speed) -> World {
    World::new(GAME, Options { speed, ..Default::default() })
        .unwrap_or_else(|e| panic!("line {}: {}", e.line, e.message))
}
/// Ten ticks of the game: what there is in the end, and the state of everything.
fn play(world: &mut World) -> (Option<Value>, u64) {
    let hen = world.spawn("Hen", "h", 0).unwrap();
    assert!((0..10).all(|_| world.tick(&[])));
    (world.get(hen, "eggs"), world.hash())
}

#[test]
fn the_next_world_does_not_have_it_compiled_again() {
    let _alone = alone();
    let mut first = None;
    let mut times = 0;
    for speed in [Speed::Edit, Speed::Play, Speed::Edit, Speed::Check] {
        let mut world = open(speed);
        let [folder] = &folders_with(&library())[..] else { panic!("there is one runtime") };
        times += is_compiled(folder) as u32;
        let end = play(&mut world);
        assert_eq!(end.0, Some(Value::Num(10.0)));
        assert_eq!(*first.get_or_insert(end), end, "it is the same runtime, so it is the same game");
        drop(world);
        assert!(!folder.exists(), "nothing is left of it when nobody needs it");
    }
    // another test can have been first
    assert!(times <= 1, "it was compiled {times} times")
}

#[test]
fn everybody_shares_it() {
    let _alone = alone();
    let worlds = [Speed::Edit, Speed::Play, Speed::Edit].map(open);
    assert_eq!(folders_with(&library()).len(), 1);
    // it does not matter who goes first
    let [a, mut b, c] = worlds;
    drop(a);
    assert_eq!(folders_with(&library()).len(), 1);
    assert_eq!(play(&mut b).0, Some(Value::Num(10.0)));
    drop(b);
    assert_eq!(folders_with(&library()).len(), 1);
    drop(c);
    assert_eq!(folders_with(&library()).len(), 0);
    assert_eq!(folders_with("game.c").len(), 0)
}

/// Worlds come and go in several threads, so one can open just when the last one closes.
#[test]
fn worlds_come_and_go() {
    let _alone = alone();
    let want = play(&mut open(Speed::Edit));
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| (0..8).for_each(|_| assert_eq!(play(&mut open(Speed::Edit)), want)));
        }
    });
    assert_eq!(folders_with(&library()).len(), 0)
}

/// A game that is refused has not started. That must not get in the way of the next one.
#[test]
fn a_world_that_does_not_open() {
    let _alone = alone();
    for wrong in ["object Hen { eggs = }", "object Hen { on update { eggs += 1 } }"] {
        assert!(World::new(wrong, Options::default()).is_err());
        assert_eq!(folders_with(&library()).len(), 0);
        assert_eq!(play(&mut open(Speed::Edit)).0, Some(Value::Num(10.0)))
    }
}
