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
        let mut took: Vec<_> = (0..7)
            .map(|n| {
                // at another point of a frame every time
                let part = frame * n / 7;
                std::thread::sleep(part);
                std::fs::write(&main, format!("object Nest {{ n = {} }}\n", n + 2)).unwrap();
                let written = Instant::now();
                std::thread::sleep(frame - part);
                while files.new_files().is_none() {
                    std::thread::sleep(frame)
                }
                written.elapsed()
            })
            .collect();
        took.sort();
        let [middle, most] = [3, 6].map(|n| took[n].as_secs_f64() * 1000.0);
        writeln!(std::io::stderr(), "a save, {fps} frames in a second: {middle:.0} ms, {most:.0} at most").unwrap()
    }
    std::fs::remove_dir_all(&folder).unwrap()
}

/// On Windows, a program can keep all others out of a file for as long as it has it open. Whatever the plugin makes of that in the
/// meantime, it gets the new text once the file is closed.
#[cfg(windows)]
#[test]
fn a_file_that_somebody_keeps_to_himself_gets_in_later() {
    use std::os::windows::fs::OpenOptionsExt;
    let folder = folder("locked");
    let (main, other) = (folder.join("nest.jk"), folder.join("strong.jk"));
    std::fs::write(&main, "use strong\nobject Nest { n = 1 }\n").unwrap();
    std::fs::write(&other, "part Strong { n = 1 }\n").unwrap();
    let (mut files, _) = GameFile::open(&main);
    let mut wrong = vec![];
    for (at, text) in [(&main, "use strong\nobject Nest { n = 2 }\n"), (&other, "part Strong { n = 2 }\n")] {
        let mut looks = |n: usize| -> Vec<Vec<(String, String)>> {
            let look = |_| {
                std::thread::sleep(Duration::from_millis(20));
                files.new_files().map(|f| f.0)
            };
            (0..n).filter_map(look).collect()
        };
        let mut file = std::fs::File::options().write(true).truncate(true).share_mode(0).open(at).unwrap();
        file.write_all(text.as_bytes()).unwrap();
        let open = looks(10);
        drop(file);
        let closed = looks(10);
        let said = format!("{}: {open:?} while it is open, {closed:?} after that", at.display());
        writeln!(std::io::stderr(), "{said}").unwrap();
        if open.iter().chain(&closed).last().is_none_or(|all| all.iter().all(|f| f.1 != text)) {
            wrong.push(said)
        }
    }
    assert!(wrong.is_empty(), "the new text never got in:\n{}", wrong.join("\n"));
    std::fs::remove_dir_all(&folder).unwrap()
}
