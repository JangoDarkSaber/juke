//! The temporary folders that games are compiled in. A program that crashes leaves its own behind, and some day another one gets
//! the same number from the system. It has to start all the same, and to leave alone what is not its own.
use juke::toolchain::Folder;
use juke::{Options, Value, World};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

/// Every folder of this program gets the next number, so these tests take turns.
fn alone() -> MutexGuard<'static, ()> {
    static ONE_BY_ONE: Mutex<()> = Mutex::new(());
    ONE_BY_ONE.lock().unwrap_or_else(|e| e.into_inner())
}
fn ours(place: &Path, number: u32) -> PathBuf {
    place.join(format!("juke-{}-{number}", std::process::id()))
}
/// The number that the next folder gets.
fn next() -> u32 {
    let last = Folder::new().unwrap();
    last.0.to_str().unwrap().rsplit('-').next().unwrap().parse::<u32>().unwrap() + 1
}
/// What a program with the same number as this one has left behind: folders with something in them.
fn left_behind(place: &Path, numbers: std::ops::Range<u32>) -> Vec<Folder> {
    let make = |n| {
        let p = ours(place, n);
        std::fs::create_dir(&p).unwrap();
        std::fs::write(p.join("game.c"), format!("not yours, {n}")).unwrap();
        Folder(p)
    };
    numbers.map(make).collect()
}
fn are_as_they_were(all: &[Folder]) -> bool {
    all.iter().all(|f| {
        let number = f.0.to_str().unwrap().rsplit('-').next().unwrap();
        let files = std::fs::read_dir(&f.0).unwrap().count();
        files == 1 && std::fs::read_to_string(f.0.join("game.c")).unwrap() == format!("not yours, {number}")
    })
}

#[test]
fn a_name_that_is_taken_is_passed_over() {
    let _alone = alone();
    let place = Folder::new().unwrap();
    let n = next();
    let old = left_behind(&place.0, n..n + 20);
    // a file can have such a name as well
    std::fs::write(ours(&place.0, n + 20), "a file").unwrap();
    let new = Folder::within(&place.0).unwrap();
    assert_eq!(new.0, ours(&place.0, n + 21), "the first name that is free");
    assert_eq!(std::fs::read_dir(&new.0).unwrap().count(), 0, "a new one is empty");
    std::fs::write(new.0.join("game.c"), "ours").unwrap();
    assert!(are_as_they_were(&old));
    // the next one does not have to look for long
    assert_eq!(Folder::within(&place.0).unwrap().0, ours(&place.0, n + 22));
    // our own goes away with everything in it, and nothing else does
    let path = new.0.clone();
    drop(new);
    assert!(!path.exists() && are_as_they_were(&old));
    assert_eq!(std::fs::read_to_string(ours(&place.0, n + 20)).unwrap(), "a file")
}

#[test]
fn everybody_gets_a_folder_of_their_own() {
    let _alone = alone();
    let place = Folder::new().unwrap();
    let n = next();
    let old = left_behind(&place.0, n..n + 40);
    let some = || (0..20).map(|_| Folder::within(&place.0).unwrap()).collect::<Vec<_>>();
    let new: Vec<Folder> = std::thread::scope(|s| {
        let all: Vec<_> = (0..8).map(|_| s.spawn(some)).collect();
        all.into_iter().flat_map(|t| t.join().unwrap()).collect()
    });
    let mut names: Vec<&PathBuf> = old.iter().chain(&new).map(|f| &f.0).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), 40 + 8 * 20);
    assert!(new.iter().all(|f| f.0.is_dir()) && are_as_they_were(&old));
    drop(new);
    assert_eq!(std::fs::read_dir(&place.0).unwrap().count(), 40)
}

/// Only a name that is taken is a reason to try the next one. Everything else is said at once.
#[test]
fn a_real_error_is_passed_on() {
    let _alone = alone();
    let place = Folder::new().unwrap();
    let file = place.0.join("file");
    std::fs::write(&file, "").unwrap();
    for wrong in [place.0.join("nowhere"), file] {
        let n = next();
        let why = Folder::within(&wrong).err().expect("there is no such folder");
        let start = format!("cannot make {}: ", ours(&wrong, n).display());
        assert!(why.len() > start.len() && why.starts_with(&start), "{why}");
        assert_eq!(next(), n + 2, "it was tried once")
    }
}

/// As it happened: a game that did not start, because somebody else had crashed.
#[test]
fn a_game_starts_all_the_same() {
    let _alone = alone();
    let src = "object A { n = 0\non update { n += 1 } }";
    let (place, n) = (std::env::temp_dir(), next());
    let mut old = left_behind(&place, n..n + 10);
    let mut world = World::new(src, Options::default()).unwrap_or_else(|e| panic!("line {}: {}", e.line, e.message));
    let a = world.spawn("A", "a", 0).unwrap();
    assert!((0..3).all(|_| world.tick(&[])));
    assert_eq!(world.get(a, "n"), Some(Value::Num(3.0)));
    // and so does its next version, in the middle of the game
    let n = next();
    old.extend(left_behind(&place, n..n + 10));
    world.reload(&src.replace("+= 1", "+= 2")).unwrap_or_else(|_| panic!("the next version does not start"));
    assert!(world.tick(&[]));
    assert_eq!(world.get(a, "n"), Some(Value::Num(5.0)));
    assert!(are_as_they_were(&old))
}
