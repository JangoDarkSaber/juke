//! The command `juke`: `juke check FILE` says what is wrong with a file, and `juke c FILE` prints the C that it becomes.
use std::io::{ErrorKind, Write, stdout};
use std::process::ExitCode;

const USE: &str = "juke check FILE    says whether the file is fine, or what is wrong with it and where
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
    let src = match std::fs::read_to_string(file) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("cannot read {file}: {e}");
            return ExitCode::from(2);
        }
    };
    let text = match juke::check::check(&src) {
        Err(e) => {
            eprintln!("{file}:{}:{}: {}", e.at.line, e.at.col, e.message);
            return ExitCode::FAILURE;
        }
        Ok(_) if what == "check" => format!("{file} is fine\n"),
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
