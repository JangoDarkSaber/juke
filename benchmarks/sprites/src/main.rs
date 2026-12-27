//! `cargo run --release -p engine_lab` measures every painter with 100,000 sprites, in four kinds of scenes. Every
//! picture of every painter is compared with the right answer before it counts. The program starts itself seven times,
//! because where the memory lies makes a difference, and says how far these runs are apart. `-- 10000` takes another
//! number of sprites, `alone` in front of it lets each painter do all its pictures in a row instead of taking turns, and
//! `-- 100000 painter.jk other.jk` measures other versions in Juke. `-- edits` measures only the live edits.
use engine_lab::{Instance, Painter, Scene, answer, count, everyone, in_cpp::*, in_juke::*, in_rust::Columns};
use std::process::Command;
use std::time::Instant;

const RUNS: usize = 7;
const PICTURES: usize = 240;
/// These are not measured. By then, everyone has the memory that it needs.
const WARM: usize = 10;

/// How a scene is called, which part of the sprites is seen, and how many images there are in each layer.
const SCENES: [(&str, f32, u32); 4] =
    [("All seen", 1.0, 16), ("Half seen", 0.5, 16), ("A tenth seen", 0.1, 16), ("All seen, 1,024 groups", 1.0, 256)];

/// Every run writes down its values like this. The program that has started them collects them.
fn found(table: &str, who: &str, what: &str, value: f64) {
    println!("=\t{table}\t{who}\t{what}\t{value}")
}
/// In milliseconds.
fn timed(f: impl FnOnce()) -> f64 {
    let start = Instant::now();
    f();
    start.elapsed().as_nanos() as f64 / 1e6
}
/// The one in the middle, and the one that only one in twenty is slower than.
fn middle(mut all: Vec<f64>) -> (f64, f64) {
    all.sort_by(f64::total_cmp);
    (all[all.len() / 2], all[all.len() * 95 / 100])
}
fn same(a: &[Instance], b: &[Instance]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.bits() == b.bits())
}

const PARTS: [&str; 4] = ["Hand over", "Prepare", "Pack", "Everything"];
fn speed((title, seen, images): (&str, f32, u32), count: usize, alone: bool, sources: &[(String, String)]) {
    let mut all = everyone(sources, true);
    let mut times = vec![<[Vec<f64>; 4]>::default(); all.len()];
    // stands for memory that the graphics card reads
    let mut card = vec![Instance::default(); count];
    let turns: Vec<Vec<usize>> =
        if alone { (0..all.len()).map(|i| vec![i]).collect() } else { vec![(0..all.len()).collect()] };
    for turn in turns {
        let mut scene = Scene::new(count, seen, images);
        for picture in 0..WARM + PICTURES {
            let (rows, draws) = answer(&scene.sprites, &scene.view);
            // another one goes first in every picture
            for i in 0..turn.len() {
                let i = turn[(picture + i) % turn.len()];
                let (name, painter) = &mut all[i];
                let load = timed(|| painter.load(&scene.sprites));
                let mut fine = false;
                let draw = timed(|| fine = painter.draw(&scene.sprites, &scene.view));
                let mut n = 0;
                let pack = timed(|| n = painter.pack(&mut card));
                assert!(fine && same(&card[..n], &rows), "{name}: other instances in picture {picture}");
                assert!(painter.draws() == draws, "{name}: other orders in picture {picture}");
                if picture >= WARM {
                    for (to, t) in times[i].iter_mut().zip([load, draw, pack, load + draw + pack]) {
                        to.push(t)
                    }
                }
            }
            scene.next()
        }
    }
    let times: Vec<[(f64, f64); 4]> = times.into_iter().map(|t| t.map(middle)).collect();
    for part in [1, 3] {
        let native = &times[..all.len() - sources.len()];
        let best = native.iter().map(|t| t[part].0).fold(f64::MAX, f64::min);
        for ((name, _), t) in all.iter().zip(&times) {
            found(title, name, &format!("{} against the fastest", PARTS[part]), t[part].0 / best)
        }
    }
    for ((name, _), t) in all.iter().zip(&times) {
        for (part, (m, slow)) in PARTS.iter().zip(t) {
            found(title, name, part, *m);
            found(title, name, &format!("{part}, 95%"), *slow)
        }
    }
}
/// What everyone holds and asks for, in the scene that needs the most, in bytes for each sprite.
fn memory(count: usize, sources: &[(String, String)]) {
    if !count::begin() {
        return;
    }
    count::end();
    for (name, painter) in &mut everyone(sources, true) {
        let mut scene = Scene::new(count, 1.0, 256);
        let each = |b: i64| b as f64 / count as f64;
        count::begin();
        painter.load(&scene.sprites);
        let sprites = count::so_far().held;
        for _ in 0..WARM {
            painter.load(&scene.sprites);
            assert!(painter.draw(&scene.sprites, &scene.view));
            count::end();
            scene.next();
            count::go_on();
        }
        let (mut calls, mut most) = (0, 0);
        for _ in 0..10 {
            count::again();
            painter.load(&scene.sprites);
            assert!(painter.draw(&scene.sprites, &scene.view));
            let now = count::so_far();
            (calls, most) = (calls + now.calls, most.max(now.most));
            count::end();
            scene.next();
            count::go_on();
        }
        let held = count::so_far().held;
        count::end();
        found("Memory", name, "Own copy of the sprites", each(sprites));
        found("Memory", name, "Everything else", each(held - sprites));
        found("Memory", name, "Most in use", each(most));
        found("Memory", name, "Requests in a picture", calls as f64 / 10.0)
    }
}
/// Where the time goes with an array for each field, in nanoseconds for each sprite: finding who is seen, and writing them
/// down. Nobody else runs in between.
fn steps((title, seen, images): (&str, f32, u32), count: usize, sources: &[(String, String)]) {
    let scene = Scene::new(count, seen, images);
    let line = |name: &str, one: &mut dyn FnMut() -> [f64; 2]| {
        let mut all: [Vec<f64>; 2] = Default::default();
        for _ in 0..60 {
            for (to, t) in all.iter_mut().zip(one()) {
                to.push(t * 1e6 / count as f64)
            }
        }
        for (what, all) in ["Find", "Write"].iter().zip(all) {
            found(&format!("The steps: {title}"), name, what, middle(all).0)
        }
    };
    let mut p = Columns::default();
    p.load(&scene.sprites);
    line("Rust, Juke's layout", &mut || [timed(|| _ = p.find(&scene.view)), timed(|| p.write())]);
    const REST: &str = "        count()\n        write()\n";
    for (name, text) in sources.iter().filter(|(_, text)| text.matches(REST).count() == 1) {
        // the same painter with only its first step
        let [mut find, mut all] = [text.replace(REST, ""), text.clone()].map(|text| {
            let mut p = InJuke::new(&text, true);
            p.load(&scene.sprites);
            p.view(&scene.view);
            p
        });
        line(name, &mut || {
            let first = timed(|| find.tick());
            [first, timed(|| all.tick()) - first]
        })
    }
}
/// What it costs to reach Juke through C, without any sprites in it.
fn interface(source: &str) {
    let mut p = InJuke::new(source, true);
    let scene = Scene::new(10, 1.0, 16);
    let mut nothing = InJuke::new("object Painter {\n    n = 0\n}", true);
    let each = |what: &str, f: &mut dyn FnMut()| {
        let all = (0..102).map(|_| timed(|| (0..1000).for_each(|_| f())) * 1e3).skip(1).collect();
        found("The C interface", what, "Nanoseconds", middle(all).0)
    };
    each("One tick in which nothing happens", &mut || nothing.tick());
    each("Setting the four edges of the view", &mut || p.view(&scene.view));
    each("Asking where one list is", &mut || _ = p.list("instances.x"))
}
/// What somebody changes in painter.jk. The number is another one every time, so that no text comes twice.
fn changed(source: &str, kind: &str, i: usize) -> String {
    let change = |all: &[(&str, String)]| {
        all.iter().fold(source.to_string(), |s, (from, to)| {
            assert!(s.contains(from), "{from:?} is not in the painter");
            s.replacen(from, to, 1)
        })
    };
    match kind {
        "a comment" => format!("{source}\n// {i}"),
        "a number" => change(&[("resize(4 * 256 + 1)", format!("resize(4 * 256 + {})", i + 2))]),
        "logic" => change(&[("return x + reach > left", format!("return reach > -{}m and x + reach > left", i + 1))]),
        // a new field for every sprite, and for every instance
        _ => change(&[
            ("part Sprite {", format!("part Sprite {{\n    glow = {}", i + 1)),
            ("part Instance {", "part Instance {\n    glow = 0".into()),
            ("tint: sprite.tint", "tint: sprite.tint\n                glow: sprite.glow".into()),
        ]),
    }
}
/// From a change in the code to the next right picture, in milliseconds. Every change is made to the same text, and then
/// taken back. That compiles nothing, because the code from before is still loaded, so it shows what it costs to take
/// code into the world. A comment changes nothing that runs, so it shows what the tools cost by themselves.
fn edits(count: usize, source: &str) {
    const TIMES: usize = 7;
    let scene = Scene::new(count, 0.5, 16);
    let (rows, _) = answer(&scene.sprites, &scene.view);
    let mut card = vec![Instance::default(); count];
    let mut hold = |p: &mut dyn Painter| {
        assert!(p.draw(&scene.sprites, &scene.view));
        let n = p.pack(&mut card);
        assert!(same(&card[..n], &rows))
    };
    let edit = "From a change to the next picture, in milliseconds";
    for (what, fast) in [("Juke, for editing", false), ("Juke, for playing", true)] {
        let mut p = InJuke::new(source, fast);
        p.load(&scene.sprites);
        hold(&mut p);
        for kind in ["a comment", "a number", "logic", "a new field"] {
            let (mut there, mut back) = (vec![], vec![]);
            for i in 0..TIMES {
                let text = changed(source, kind, i);
                there.push(timed(|| {
                    p.reload(&text);
                    hold(&mut p)
                }));
                if kind == "a new field" {
                    let glow = p.list("instances.glow");
                    assert!(glow.len() == rows.len() && glow.iter().all(|g| *g == (i + 1) as f32))
                }
                back.push(timed(|| p.reload(source)));
                hold(&mut p)
            }
            let who = format!("{what}: {kind}");
            found(edit, &who, "All of it", middle(there).0);
            found(edit, &who, "Of that, into the world", middle(back).0)
        }
    }
    for (what, fast) in [("C++, level 0, begins anew", false), ("C++, level 2, begins anew", true)] {
        let make = || Some(Box::new(Cpp::new(fast)?.painter(Which::Fast)) as Box<dyn Painter>);
        let mut first = |p: &mut dyn Painter| {
            p.load(&scene.sprites);
            hold(p)
        };
        if let Some(ms) = anew(&make, &mut first) {
            found(edit, what, "All of it", ms)
        }
    }
}
/// From nothing to the first right picture, in milliseconds. A version that cannot be made here has no figure: finding
/// that out takes time as well, and that would look like a very quick version.
fn anew(make: &dyn Fn() -> Option<Box<dyn Painter>>, first: &mut dyn FnMut(&mut dyn Painter)) -> Option<f64> {
    let mut all = vec![];
    for _ in 0..3 {
        let from = Instant::now();
        let mut p = make()?;
        first(&mut *p);
        all.push(from.elapsed().as_nanos() as f64 / 1e6)
    }
    Some(middle(all).0)
}

fn run(args: Vec<String>) {
    let mut args = args.into_iter().peekable();
    let (alone, edited) = (args.next_if_eq("alone").is_some(), args.next_if_eq("edits").is_some());
    let sprites: usize = args.next().map_or(100_000, |n| n.parse().expect("how many sprites"));
    let mut sources: Vec<(String, String)> =
        args.map(|file| (file.clone(), std::fs::read_to_string(&file).expect("a file"))).collect();
    if sources.is_empty() {
        sources = vec![("Juke".into(), SOURCE.into()), ("Juke, data-oriented".into(), FAST.into())]
    }
    if edited {
        return edits(sprites, &sources[0].1);
    }
    for scene in SCENES {
        speed(scene, sprites, alone, &sources)
    }
    if !alone {
        steps(SCENES[0], sprites, &sources);
        steps(SCENES[2], sprites, &sources);
        memory(sprites, &sources);
        interface(&sources[0].1);
        edits(sprites, &sources[0].1)
    }
}

/// Everything about one table: who, what, and one value from each run.
type Found = Vec<(String, String, Vec<f64>)>;
fn collect(text: &str, all: &mut Vec<(String, Found)>) {
    for line in text.lines().filter_map(|l| l.strip_prefix("=\t")) {
        let [table, who, what, value] = line.split('\t').collect::<Vec<_>>()[..] else { panic!("{line}") };
        let at = all.iter().position(|t| t.0 == table).unwrap_or_else(|| {
            all.push((table.into(), vec![]));
            all.len() - 1
        });
        let (rows, value) = (&mut all[at].1, value.parse().unwrap());
        match rows.iter_mut().find(|r| r.0 == who && r.1 == what) {
            Some(r) => r.2.push(value),
            None => rows.push((who.into(), what.into(), vec![value])),
        }
    }
}
/// The one in the middle of all runs, the smallest and the largest.
fn of_all(rows: &Found, who: &str, what: &str) -> [String; 3] {
    let mut all = rows.iter().find(|r| r.0 == who && r.1 == what).map_or(vec![], |r| r.2.clone());
    all.sort_by(f64::total_cmp);
    [all.get(all.len() / 2), all.first(), all.last()].map(|v| match v {
        Some(v) if *v >= 100.0 => format!("{v:.0}"),
        Some(v) if *v >= 10.0 => format!("{v:.1}"),
        Some(v) => format!("{v:.2}"),
        None => String::new(),
    })
}
fn table(title: &str, columns: &[&str], names: &[&str], cell: impl Fn(&str, usize) -> String) {
    if names.is_empty() {
        return;
    }
    println!("\n**{title}**\n\n| |{}", columns.iter().map(|c| format!(" {c} |")).collect::<String>());
    println!("| --- |{}", " --- |".repeat(columns.len()));
    for who in names {
        println!("| {who} |{}", (0..columns.len()).map(|c| format!(" {} |", cell(who, c))).collect::<String>())
    }
}
/// Everything that is there, once each, in the order in which it came.
fn once<'a>(all: impl Iterator<Item = &'a String>) -> Vec<&'a str> {
    let mut out: Vec<&str> = vec![];
    for s in all {
        if !out.contains(&s.as_str()) {
            out.push(s)
        }
    }
    out
}
fn show(all: &[(String, Found)]) {
    let (scenes, rest): (Vec<_>, Vec<_>) = all.iter().partition(|t| SCENES.iter().any(|s| s.0 == t.0));
    let columns = SCENES.map(|s| s.0);
    let names = scenes.first().map_or(vec![], |s| once(s.1.iter().map(|r| &r.0)));
    for (part, what) in
        [("Prepare", "Preparing the picture"), ("Everything", "From the engine's sprites to the graphics card")]
    {
        let title = format!("{what}, in milliseconds: the median, and what 95% of the pictures stay under");
        table(&title, &columns, &names, |who, c| {
            let [m, slow] =
                [part.to_string(), format!("{part}, 95%")].map(|p| of_all(&scenes[c].1, who, &p)[0].clone());
            format!("{m}, {slow}")
        });
        let title = format!("{what}, as a multiple of the fastest native version: the median, and all runs");
        table(&title, &columns, &names, |who, c| {
            let [m, least, most] = of_all(&scenes[c].1, who, &format!("{part} against the fastest"));
            format!("{m} ({least} to {most})")
        })
    }
    table("Handing over + preparing + packing, in milliseconds", &columns, &names, |who, c| {
        PARTS[..3].iter().map(|p| of_all(&scenes[c].1, who, p)[0].clone()).collect::<Vec<_>>().join(" + ")
    });
    for (title, rows) in rest {
        let columns = once(rows.iter().map(|r| &r.1));
        table(title, &columns, &once(rows.iter().map(|r| &r.0)), |who, c| of_all(rows, who, columns[c])[0].clone())
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if std::env::var("ENGINE_LAB_RUN").is_ok() {
        return run(args);
    }
    let counting = count::Counting::new();
    let version = |c: String| {
        let out = Command::new(&c).arg("--version").output().unwrap().stdout;
        String::from_utf8_lossy(&out).lines().next().unwrap_or_default().to_string()
    };
    println!("Juke's C: {}", version(juke::toolchain::compiler().unwrap().into()));
    println!("C++: {}", compiler().map_or("no compiler was found, so it is left out".into(), version));
    println!("{RUNS} runs of {PICTURES} pictures. Nothing is measured well while something else runs.");
    let mut all = vec![];
    for _ in 0..RUNS {
        let mut run = Command::new(std::env::current_exe().unwrap());
        counting.add_to(&mut run);
        let out = run.args(&args).env("ENGINE_LAB_RUN", "1").output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        collect(&String::from_utf8_lossy(&out.stdout), &mut all)
    }
    show(&all)
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_lab::in_rust::{InRust, Plain};
    use std::cell::Cell;

    /// An independent review found that C++ got a figure on a computer without a C++ compiler.
    #[test]
    fn a_version_that_is_not_there_has_no_figure() {
        let scene = Scene::new(50, 0.5, 16);
        let mut pictures = 0;
        let mut first = |p: &mut dyn Painter| {
            p.load(&scene.sprites);
            assert!(p.draw(&scene.sprites, &scene.view));
            pictures += 1
        };
        let there = || Some(Box::new(InRust::<Plain>::default()) as Box<dyn Painter>);
        assert_eq!(anew(&|| None, &mut first), None);
        // and neither has one that is gone after the first time
        let left = Cell::new(1);
        let once = || if left.replace(0) > 0 { there() } else { None };
        assert_eq!(anew(&once, &mut first), None);
        assert!(anew(&there, &mut first).is_some_and(|ms| ms > 0.0));
        assert_eq!(pictures, 1 + 3)
    }
}
