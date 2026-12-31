//! Divides a game at random into several files, so that it stays the same game.
#![allow(dead_code)] // not every test needs all of it
use juke::{Files, check::check};

pub struct Rng(pub u64);
impl Rng {
    pub fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % n
    }
}
/// The text of every object and part, with the comments in front of it.
pub fn things(src: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    for line in src.lines() {
        let last = out.last_mut().unwrap();
        *last += line;
        *last += "\n";
        if line.starts_with('}') || line.starts_with("part") && line.ends_with('}') {
            out.push(String::new())
        }
    }
    let rest = out.pop().unwrap();
    *out.last_mut().unwrap() += &rest;
    out
}
/// The same game in up to eight files. The things in a file stay together, and in their order. The main file names some of the
/// files where their things have been. Files at the end are only named by others.
pub fn divided(src: &str, rng: &mut Rng) -> Files {
    let all = things(src);
    let mut runs: Vec<Vec<String>> = vec![];
    for t in all {
        if runs.is_empty() || runs.len() < 7 && rng.below(3) > 0 {
            runs.push(vec![t])
        } else {
            runs.last_mut().unwrap().push(t)
        }
    }
    // the first run that has a file of its own is always named by the main file, so that the others can be found
    let last = if rng.below(2) == 0 { runs.len() } else { runs.len() - rng.below(runs.len()).min(2) };
    let (mut main, mut others, mut named) = (String::new(), vec![], vec![]);
    for (i, run) in runs.iter().enumerate() {
        let (name, text) = (if i % 2 == 0 { format!("f{i}") } else { format!("more/f{i}") }, run.concat());
        if i >= last && !named.is_empty() {
            others.push((name, text))
        } else if rng.below(4) == 0 {
            main += &text
        } else {
            main += &format!("use {name}\n");
            named.push(name.clone());
            others.push((name, text))
        }
    }
    // Everybody knows everybody. In a file that is not the main file, that decides nothing.
    let names: Vec<String> = others.iter().map(|o| o.0.clone()).collect();
    let uses = |but: &str| -> String {
        names.iter().chain([&"main".to_string()]).filter(|n| *n != but).map(|n| format!("use {n}\n")).collect()
    };
    let missing: String = names.iter().filter(|n| !named.contains(n)).map(|n| format!("{NOT_NAMED}{n}\n")).collect();
    let mut out = vec![("main.jk".to_string(), main + &missing)];
    for (name, text) in others {
        let at = rng.below(out.len()) + 1;
        out.insert(
            at,
            (format!("{name}.jk"), if rng.below(2) == 0 { uses(&name) + &text } else { text + &uses(&name) }),
        )
    }
    advised(Files(out))
}
/// What the main file needs and does not name is told by the compiler, so its advice is taken. Files that come before that one
/// are named as well then, because the order has to stay.
fn advised(mut f: Files) -> Files {
    for _ in 0..8 {
        let Err(e) = check(&f) else { return f };
        let to = e.message.split("Write \"use ").nth(1).and_then(|m| m.split('"').next());
        let to = format!("{NOT_NAMED}{}\n", to.unwrap_or_else(|| panic!("{e:?}")));
        assert_eq!(e.file, "main.jk", "{e:?}");
        let main = &mut f.0[0].1;
        let end = main.find(&to).unwrap_or_else(|| panic!("{e:?}")) + to.len();
        *main = main[..end].replace(NOT_NAMED, "use ") + &main[end..]
    }
    panic!("no end of advice")
}
pub const NOT_NAMED: &str = "// not named here: ";
