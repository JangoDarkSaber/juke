//! The documents say what is true: every example in Juke compiles, every link leads somewhere, and every file and folder
//! that they name is there.
use std::path::{Path, PathBuf};

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}
/// Every document in the repository, with what is in it.
fn documents() -> Vec<(PathBuf, String)> {
    let (mut folders, mut out) = (vec![root().to_path_buf()], vec![]);
    while let Some(folder) = folders.pop() {
        for f in std::fs::read_dir(folder).unwrap().map(|f| f.unwrap().path()) {
            let name = f.file_name().unwrap().to_string_lossy().into_owned();
            if f.is_dir() && name != "target" && !name.starts_with('.') {
                folders.push(f)
            } else if name.ends_with(".md") {
                let text = std::fs::read_to_string(&f).unwrap().replace("\r\n", "\n");
                out.push((f.strip_prefix(root()).unwrap().to_path_buf(), text))
            }
        }
    }
    out.sort();
    out
}
/// What stands between ``` and ```: where it begins, what the first line says it is, the text, and how many headings there are
/// before it.
fn blocks(text: &str) -> Vec<(usize, &str, String, usize)> {
    let (mut out, mut open): (Vec<_>, Option<(usize, &str, String, usize)>) = (vec![], None);
    let mut headings = 0;
    for (i, line) in text.lines().enumerate() {
        match (line.strip_prefix("```"), &mut open) {
            (Some(what), None) => open = Some((i + 1, what, String::new(), headings)),
            (Some(_), Some(_)) => out.extend(open.take()),
            (None, Some(b)) => b.2 += &format!("{line}\n"),
            (None, None) => headings += line.starts_with('#') as usize,
        }
    }
    assert!(open.is_none(), "a block of code has no end");
    out
}
/// The text without its blocks of code.
fn prose(text: &str) -> String {
    let mut inside = false;
    let lines = text.lines().filter(|l| {
        let fence = l.starts_with("```");
        inside ^= fence;
        !inside && !fence
    });
    lines.collect::<Vec<_>>().join("\n")
}
/// How a heading is called in a link.
fn anchor(heading: &str) -> String {
    let kept = heading.chars().filter(|c| c.is_alphanumeric() || " -_".contains(*c));
    kept.collect::<String>().to_lowercase().replace(' ', "-")
}

/// Examples in Juke that belong together: blocks that begin with the name of a file, as in `// hero.jk`, are the files of one
/// game, if they follow each other under the same heading. The first one is the main file. Every other block is a game by
/// itself.
fn examples(text: &str) -> Vec<Vec<(usize, String, String)>> {
    let (mut out, mut last): (Vec<Vec<(usize, String, String)>>, usize) = (vec![], 0);
    for (line, _, src, heading) in blocks(text).into_iter().filter(|b| b.1 == "juke") {
        let is_together = std::mem::replace(&mut last, heading) == heading;
        let first = src.lines().next().unwrap_or_default();
        let name = first.strip_prefix("// ").filter(|n| n.ends_with(".jk") && !n.contains(' ')).unwrap_or_default();
        let is_next =
            |all: &Vec<(usize, String, String)>| !name.is_empty() && all.iter().all(|f| !f.1.is_empty() && f.1 != name);
        match out.last_mut().filter(|all| is_together && is_next(all)) {
            Some(all) => all.push((line, name.into(), src)),
            None => out.push(vec![(line, name.into(), src)]),
        }
    }
    out
}

#[test]
fn every_example_compiles() {
    let (mut found, mut divided) = (0, 0);
    for (file, text) in documents() {
        for all in examples(&text) {
            let files = juke::Files(all.iter().map(|(_, name, src)| (name.clone(), src.clone())).collect());
            match juke::check::check(&files) {
                Ok(p) => assert_eq!(p.lines.0.len(), all.len(), "{}:{}: a file is left out", file.display(), all[0].0),
                Err(e) => {
                    let line = all.iter().find(|f| f.1 == e.file).unwrap().0;
                    panic!("{}:{}: {}", file.display(), line as u32 + e.at.line, e.message)
                }
            }
            found += 1;
            divided += (all.len() > 1) as u32
        }
    }
    assert!(found >= 5 && divided >= 2, "{found} examples, and {divided} of them in several files")
}

#[test]
fn every_link_leads_somewhere() {
    let mut found = 0;
    for (file, text) in documents() {
        for link in prose(&text).split("](").skip(1).filter_map(|l| l.split(')').next()) {
            if link.contains("://") {
                continue;
            }
            let (path, place) = link.split_once('#').unwrap_or((link, ""));
            let to = if path.is_empty() { file.clone() } else { file.parent().unwrap().join(path) };
            assert!(root().join(&to).exists(), "{}: {link} leads nowhere", file.display());
            if !place.is_empty() {
                let there = prose(&std::fs::read_to_string(root().join(&to)).unwrap());
                let headings =
                    there.lines().filter(|l| l.starts_with('#')).map(|l| anchor(l.trim_start_matches('#').trim()));
                assert!(headings.into_iter().any(|h| h == place), "{}: {link} has no such heading", file.display())
            }
            found += 1
        }
    }
    assert!(found >= 20, "{found} links")
}

/// A name such as `tests/replay.rs` in a document. What is archived in history/ can name what is gone.
#[test]
fn every_file_that_is_named_is_there() {
    let folders = |at: &Path| -> Vec<String> {
        let all = std::fs::read_dir(at).unwrap().map(|f| f.unwrap().path()).filter(|f| f.is_dir());
        all.map(|f| format!("{}/", f.file_name().unwrap().to_string_lossy())).filter(|n| n != "target/").collect()
    };
    let (known, mut found) = (folders(root()), 0);
    for (file, text) in documents() {
        if file.starts_with("history") {
            continue;
        }
        for name in prose(&text).split('`').skip(1).step_by(2) {
            let plain = name.chars().all(|c| c.is_ascii_alphanumeric() || "/._-".contains(c));
            if plain && known.iter().any(|k| name.starts_with(&k[..])) {
                assert!(root().join(name).exists(), "{} names {name}, which is not there", file.display());
                found += 1
            }
        }
    }
    assert!(found >= 20, "{found} names")
}
