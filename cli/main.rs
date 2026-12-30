//! The command `juke`: `juke check FILE` says what is wrong with a game, and `juke c FILE` prints the C that it becomes. FILE is
//! its main file. The others are found from there.
use juke::Files;
use std::io::{ErrorKind, Write, stdout};
use std::path::Path;
use std::process::ExitCode;

const USE: &str = "juke check FILE    says whether the game is fine, or what is wrong with it and where
juke c FILE        prints the C that it becomes
juke steps FILE    prints the form between the language and C, and which shortcuts were taken in it";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (what, file) = match &args[..] {
        [what, file] if ["check", "c", "steps"].contains(&&what[..]) => (&what[..], file),
        _ => {
            eprintln!("{USE}");
            return ExitCode::from(2);
        }
    };
    let files = match Files::read(Path::new(file)) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };
    // a file that a game is still to use needs no object, and it can be looked at by itself
    let look = if what == "check" { juke::check::library } else { juke::check::check };
    let text = match look(&files) {
        Err(e) => {
            // the others are in the folder of the main file
            let of = if e.file == files.0[0].0 { file.into() } else { Path::new(file).with_file_name(&e.file) };
            eprintln!("{}:{}:{}: {}", of.display(), e.at.line, e.at.col, e.message);
            return ExitCode::FAILURE;
        }
        Ok(p) if what == "check" => {
            let others = match files.0.len() {
                1 => String::new(),
                n => format!(", with {} more file{}", n - 1, if n > 2 { "s" } else { "" }),
            };
            let game = if p.kinds.is_empty() { ". It has no object, so it is no game by itself" } else { "" };
            format!("{file} is fine{others}{game}\n")
        }
        Ok(mut p) => {
            let loops = juke::shortcuts::take(&mut p, juke::shortcuts::MANY);
            match what {
                "c" => juke::c::write(&p, file),
                _ => {
                    let updates = juke::shortcuts::updates(&p).into_iter().map(|u| format!("{u}\n"));
                    let loops = loops.iter().map(|l| format!("{l}\n"));
                    updates.chain(loops).fold(format!("{p:#?}\n"), |all, line| all + &line)
                }
            }
        }
    };
    let mut out = stdout().lock();
    match out.write_all(text.as_bytes()).and_then(|()| out.flush()) {
        // whoever reads this has seen enough, as in `juke c FILE | head`
        Err(e) if e.kind() != ErrorKind::BrokenPipe => {
            eprintln!("cannot write what comes out: {e}");
            ExitCode::from(2)
        }
        _ => ExitCode::SUCCESS,
    }
}
