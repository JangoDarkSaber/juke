//! The command `juke`: `juke check FILE` says what is wrong with a file, and `juke c FILE` prints the C that it becomes.
use std::process::ExitCode;

const USE: &str = "juke check FILE    says whether the file is fine, or what is wrong with it and where
juke c FILE        prints the C that it becomes
juke steps FILE    prints the form between the language and C";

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
    match juke::check::check(&src) {
        Err(e) => {
            eprintln!("{file}:{}:{}: {}", e.at.line, e.at.col, e.message);
            return ExitCode::FAILURE;
        }
        Ok(p) if what == "c" => print!("{}", juke::c::write(&p, file)),
        Ok(p) if what == "steps" => println!("{p:#?}"),
        Ok(_) => println!("{file} is fine"),
    }
    ExitCode::SUCCESS
}
