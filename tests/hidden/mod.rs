//! Puts `private` in front of names in a game, and knows which of them another file uses.
use juke::Files;
use std::collections::BTreeMap;

/// Who else uses what in a game. The two text files in this folder say where that comes from.
pub struct Uses(BTreeMap<String, Vec<String>>);
impl Uses {
    pub fn read(text: &str) -> Uses {
        let lines = text.lines().filter(|l| !l.starts_with('#') && !l.is_empty());
        let one =
            |l: &str| l.split_once(": ").map(|(what, who)| (what.into(), who.split(' ').map(Into::into).collect()));
        Uses(lines.map(|l| one(l).unwrap()).collect())
    }
    /// Whether this is used in another file than the one that it is in. Everything in an object or a part goes with it.
    pub fn elsewhere(&self, f: &Files, what: &str) -> bool {
        let here = home(f, what);
        let is_in = |name: &str| name == what || name.split_once('.').is_some_and(|n| n.0 == what);
        self.0.iter().filter(|u| is_in(u.0)).any(|u| u.1.iter().any(|who| home(f, who) != here))
    }
}
/// The file with the object or the part that this is, or is in.
pub fn home<'f>(f: &'f Files, what: &str) -> &'f str {
    let thing = what.split('.').next().unwrap();
    &f.0.iter().find(|(_, text)| declared(text).iter().any(|d| d.1 == thing)).unwrap_or_else(|| panic!("{thing}")).0
}
/// Every object and part with its name, and `Game.width` for a field, a tuning value, a function or a task in one.
pub fn names(f: &Files) -> Vec<String> {
    f.0.iter().flat_map(|(_, text)| declared(text)).map(|d| d.1).collect()
}
/// The same game, and these are private.
pub fn hide(f: &Files, what: &[String]) -> Files {
    let one = |(name, text): &(String, String)| {
        let mut out = text.clone();
        declared(text).iter().rev().filter(|d| what.contains(&d.1)).for_each(|d| out.insert_str(d.0, "private "));
        (name.clone(), out)
    };
    Files(f.0.iter().map(one).collect())
}
/// Where each of these names is given, in a text that is written as cleanly as those in this repository.
fn declared(text: &str) -> Vec<(usize, String)> {
    let word = |s: &str| s.split(|c: char| !c.is_ascii_alphanumeric() && c != '_').next().unwrap().to_string();
    let (mut out, mut thing, mut in_tuning, mut line_at) = (vec![], String::new(), false, 0);
    for line in text.split_inclusive('\n') {
        let code = line.trim_start();
        let (depth, at) = (line.len() - code.len(), line_at + line.len() - code.len());
        line_at += line.len();
        if depth == 0 {
            if let Some(rest) = ["object ", "part "].iter().find_map(|w| code.strip_prefix(w)) {
                thing = word(rest);
                out.push((at, thing.clone()))
            }
            continue;
        }
        let (at, code) = match code.strip_prefix("tuning {") {
            Some(rest) if rest.trim().is_empty() => {
                in_tuning = true;
                continue;
            }
            Some(rest) => (at + 9, rest.trim_start()),
            None => (at, code),
        };
        if depth == 4 && code.starts_with('}') {
            in_tuning = false
        }
        if depth == 4 || depth == 8 && in_tuning {
            let name = word(["function ", "task "].iter().find_map(|w| code.strip_prefix(w)).unwrap_or(code));
            if !name.is_empty() && !code.starts_with("//") && !code.starts_with("on ") {
                out.push((at, format!("{thing}.{name}")))
            }
        }
    }
    out
}
