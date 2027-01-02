//! Does what a message of the compiler proposes, like somebody who reads it and changes nothing else.
#![allow(dead_code)]
use juke::syntax::Error;
use juke::{Files, check::check};

/// The same game with what the message proposes. If it says how to keep the order, that is only done if somebody wants it.
pub fn do_what_it_says(f: &Files, keep_the_order: bool) -> Files {
    let Err(Error { file, at, message }) = check(f) else { panic!("this should not compile: {f:?}") };
    let (how, order) = message.split_once(". To keep the order, ").unwrap_or((&message, ""));
    let quoted = |text: &str| text.split('"').skip(1).step_by(2).map(Into::into).collect::<Vec<String>>();
    let mut all: Vec<Vec<String>> = f.0.iter().map(|t| t.1.lines().map(Into::into).collect()).collect();
    let here = f.0.iter().position(|t| t.0 == file).unwrap();
    let lines = &mut all[here];
    let file_of = |line: &str| line.split(" with ").next().unwrap().to_string();
    let place = if let Some((_, name)) = how.split_once("needs another name here, such as ") {
        // another word in the place of the one that it is about
        let name = name.split('.').next().unwrap();
        let (line, col) = (&mut lines[at.line as usize - 1], at.col as usize - 1);
        let end = line[col..].find([' ', ',']).map_or(line.len(), |n| col + n);
        line.replace_range(col..end, name);
        0
    } else {
        let [line, behind @ ..] = &quoted(how)[..] else { panic!("this proposes nothing: {message}") };
        let place = match lines.iter().position(|l| file_of(l) == file_of(line)) {
            Some(i) => {
                lines.remove(i);
                i
            }
            None if how.contains("\" at the end") => lines.len(),
            None if how.contains("\" at the top") => 0,
            None => {
                1 + lines
                    .iter()
                    .position(|l| Some(&file_of(l)) == behind.first())
                    .unwrap_or_else(|| panic!("{message}"))
            }
        };
        lines.insert(place, line.clone());
        place
    };
    if keep_the_order && order.starts_with("also ") {
        // at the end of the main file, or of the `main.jk` of a library
        let (_, main) = order.rsplit_once(" at the end of ").unwrap();
        let of = f.0.iter().position(|t| t.0 == main).filter(|_| main != "the main file").unwrap_or(0);
        assert!(of > 0 || main == "the main file", "{message}");
        all[of].extend(quoted(order))
    } else if keep_the_order {
        all[here].splice(place..place, quoted(order));
    }
    Files(f.0.iter().zip(all).map(|((name, _), lines)| (name.clone(), lines.join("\n") + "\n")).collect())
}
