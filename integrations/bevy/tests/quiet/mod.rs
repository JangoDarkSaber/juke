//! Files that somebody writes while a game runs, by the real clock.
use super::*;

/// A new folder for a test.
fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("juke-game-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

/// How long it takes from a save until the game gets it. That shows in the log of every system.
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
                // at another point of a frame every time
                let part = frame * n / 7;
                // not right after the last one, because that is another question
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
        writeln!(std::io::stderr(), "{said}").unwrap()
    }
    std::fs::remove_dir_all(&folder).unwrap()
}

/// The date of a file only goes on with the clock of the system, and that can take many thousandths of a second from one step to the
/// next. So two saves can have the same date. If they are as long as each other as well, the second one only shows if the first one has
/// not been read yet. Here it always has been: at the start, or after it was a save itself.
#[test]
fn two_saves_can_have_the_same_date() {
    let folder = folder("date");
    let main = folder.join("nest.jk");
    let put = |n: usize| std::fs::write(&main, format!("object Nest {{ n = {} }}\n", n % 10)).unwrap();
    let frame = Duration::from_secs(1) / 144;
    let wait = |files: &mut GameFile| {
        let begin = Instant::now();
        while begin.elapsed() < Duration::from_millis(150) {
            if files.new_files().is_some() {
                return true;
            }
            std::thread::sleep(frame)
        }
        false
    };
    let (mut first, mut later) = (0, 0);
    for n in 0..12 {
        put(n);
        let (mut files, _) = GameFile::open(&main);
        put(n + 1);
        first += !wait(&mut files) as u32;
        std::thread::sleep(Duration::from_millis(20 + n as u64));
        put(n + 2);
        assert!(wait(&mut files));
        put(n + 3);
        later += !wait(&mut files) as u32;
        std::thread::sleep(Duration::from_millis(20))
    }
    let said = format!(
        "of 12 saves right after the one before, the game never heard of {first} at the start, and {later} later"
    );
    writeln!(std::io::stderr(), "{said}").unwrap();
    std::fs::remove_dir_all(&folder).unwrap()
}

/// On Windows, a program can keep all others out of a file for as long as it has it open. What does the plugin make of that?
#[cfg(windows)]
#[test]
fn somebody_can_keep_a_file_to_himself() {
    use std::os::windows::fs::OpenOptionsExt;
    let folder = folder("locked");
    let (main, other) = (folder.join("nest.jk"), folder.join("strong.jk"));
    for (at, text) in [(&main, "use strong\nobject Nest { n = 2 }\n"), (&other, "part Strong { n = 2 }\n")] {
        std::fs::write(&main, "use strong\nobject Nest { n = 1 }\n").unwrap();
        std::fs::write(&other, "part Strong { n = 1 }\n").unwrap();
        let (mut files, _) = GameFile::open(&main);
        let mut look = || -> Vec<Vec<(String, String)>> {
            let look = |_| {
                std::thread::sleep(Duration::from_millis(20));
                files.new_files().map(|f| f.0)
            };
            (0..10).filter_map(look).collect()
        };
        let mut file = std::fs::File::options().write(true).truncate(true).share_mode(0).open(at).unwrap();
        file.write_all(text.as_bytes()).unwrap();
        let open = look();
        drop(file);
        let closed = look();
        let name = at.file_name().unwrap().display();
        writeln!(std::io::stderr(), "{name}: {open:?} while it is open, and {closed:?} after that").unwrap()
    }
    std::fs::remove_dir_all(&folder).unwrap()
}
