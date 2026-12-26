//! `volley_native check FILE` says what is wrong with a file, and `volley_native c FILE` prints the C that it becomes.
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [what, file] = &args[..] else {
        eprintln!("volley_native check FILE\nvolley_native c FILE\nvolley_native steps FILE");
        return ExitCode::from(2);
    };
    let src = match std::fs::read_to_string(file) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("cannot read {file}: {e}");
            return ExitCode::from(2);
        }
    };
    match volley_native::check::check(&src) {
        Err(e) => {
            eprintln!("{file}:{}:{}: {}", e.at.line, e.at.col, e.message);
            return ExitCode::FAILURE;
        }
        Ok(p) if what == "c" => print!("{}", volley_native::c::write(&p, file)),
        Ok(p) if what == "steps" => println!("{p:#?}"),
        Ok(_) => println!("{file} is fine"),
    }
    ExitCode::SUCCESS
}
