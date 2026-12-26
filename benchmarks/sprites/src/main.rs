//! `cargo run --release -p engine_lab` measures every painter with 100,000 sprites, in four kinds of scenes. Every
//! picture of every painter is compared with the right answer before it counts. `-- 10000` takes another number of
//! sprites, and `-- 100000 painter.jk other.jk` other versions of the painter in Juke.
use engine_lab::{Instance, Painter, Scene, answer, count, in_juke::*, in_rust::*};
use std::time::Instant;

/// How long a picture may take at 60 pictures a second, in nanoseconds.
const PICTURE: f64 = 1e9 / 60.0;
const PICTURES: usize = 240;
/// These are not measured. By then, everyone has the memory that it needs.
const WARM: usize = 10;

struct Row {
    name: String,
    painter: Box<dyn Painter>,
    draw: Vec<f64>,
    rows: Vec<f64>,
}
fn everyone(sources: &[(String, String)]) -> Vec<Row> {
    let row = |name: &str, painter: Box<dyn Painter>| Row { name: name.into(), painter, draw: vec![], rows: vec![] };
    let mut all = vec![
        row("Rust, plain", Box::new(Plain::default())),
        row("Rust, tuned", Box::new(Tuned::default())),
        row("Rust, Juke's layout", Box::new(Columns::default())),
    ];
    all.extend(sources.iter().map(|(name, text)| row(name, Box::new(InJuke::new(text, true)))));
    all
}
fn timed(f: impl FnOnce()) -> f64 {
    let start = Instant::now();
    f();
    start.elapsed().as_nanos() as f64
}
/// The one in the middle, and the one that only one in twenty is slower than.
fn middle(all: &mut [f64]) -> (f64, f64) {
    all.sort_by(f64::total_cmp);
    (all[all.len() / 2], all[all.len() * 95 / 100])
}
fn same(a: &[Instance], b: &[Instance]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.bits() == b.bits())
}

fn speed(title: &str, mut scene: Scene, sources: &[(String, String)]) {
    let mut all = everyone(sources);
    let (mut seen, mut orders) = (0, 0);
    for picture in 0..WARM + PICTURES {
        let (rows, draws) = answer(&scene.sprites, &scene.view);
        (seen, orders) = (rows.len(), draws.len());
        let n = all.len();
        // another one goes first in every picture
        for i in 0..n {
            let r = &mut all[(picture + i) % n];
            r.painter.load(&scene.sprites);
            let draw = timed(|| r.painter.draw(&scene.view));
            let mut got = &[][..];
            let interleave = timed(|| got = r.painter.rows());
            assert!(same(got, &rows), "{}: other instances in picture {picture}", r.name);
            assert!(r.painter.draws() == draws, "{}: other orders in picture {picture}", r.name);
            if picture >= WARM {
                r.draw.push(draw);
                r.rows.push(draw + interleave)
            }
        }
        scene.next()
    }
    println!("\n### {title}: {} sprites, {seen} seen, {orders} orders\n", scene.sprites.len());
    println!(
        "| | Median | 95% are faster than | Of a picture | Against the faster Rust | In rows for the graphics card |"
    );
    println!("| --- | --- | --- | --- | --- | --- |");
    let of: Vec<_> = all.iter_mut().map(|r| (r.name.clone(), middle(&mut r.draw), middle(&mut r.rows))).collect();
    let best = of[1].1.0.min(of[2].1.0);
    for (name, (m, slow), (rows, _)) in of {
        println!(
            "| {name} | {:.3} ms | {:.3} ms | {:.1}% | {:.2} | {:.3} ms |",
            m / 1e6,
            slow / 1e6,
            m / PICTURE * 100.0,
            m / best,
            rows / 1e6
        )
    }
}
/// What everyone holds and asks for, in the scene that needs the most.
fn memory(count: usize, sources: &[(String, String)]) {
    if !count::begin() {
        return println!("\nMemory is only counted on Linux.");
    }
    count::end();
    println!("\n### Memory: {count} sprites, all seen, bytes for each sprite\n");
    println!(
        "| | The sprites | Everything else, after a picture | At most, during a picture | Asked for memory in the 11th picture and later |"
    );
    println!("| --- | --- | --- | --- | --- |");
    for i in 0..everyone(sources).len() {
        let mut r = everyone(sources).swap_remove(i);
        let mut scene = Scene::new(count, 1.0, 256);
        let each = |b: i64| b as f64 / count as f64;
        count::begin();
        r.painter.load(&scene.sprites);
        let sprites = count::so_far().held;
        for _ in 0..WARM {
            r.painter.load(&scene.sprites);
            r.painter.draw(&scene.view);
            count::end();
            scene.next();
            count::go_on();
        }
        let (mut calls, mut most) = (0, 0);
        for _ in 0..10 {
            r.painter.load(&scene.sprites);
            count::again();
            r.painter.draw(&scene.view);
            let now = count::so_far();
            (calls, most) = (calls + now.calls, most.max(now.most));
            count::end();
            scene.next();
            count::go_on();
        }
        let held = count::so_far().held;
        count::end();
        println!(
            "| {} | {:.0} | {:.0} | {:.0} | {:.1} times |",
            r.name,
            each(sprites),
            each(held - sprites),
            each(most - sprites),
            calls as f64 / 10.0
        )
    }
}
/// Where the time goes: the three steps one by one, with nothing else in between.
fn steps(count: usize, seen: f32, sources: &[(String, String)]) {
    let scene = Scene::new(count, seen, 16);
    let each = |t: f64| t / count as f64;
    println!("\n### The steps: {count} sprites, {:.0}% seen, nanoseconds for each sprite\n", seen * 100.0);
    println!("| | Find | Count | Write | One array to rows |\n| --- | --- | --- | --- | --- |");
    let line = |name: &str, one: &mut dyn FnMut() -> [f64; 4]| {
        let mut all: [Vec<f64>; 4] = Default::default();
        for _ in 0..60 {
            for (to, t) in all.iter_mut().zip(one()) {
                to.push(t)
            }
        }
        let [a, b, c, d] = all.map(|mut a| each(middle(&mut a).0));
        println!("| {name} | {a:.2} | {b:.2} | {c:.2} | {d:.2} |")
    };
    let mut p = Tuned::default();
    p.load(&scene.sprites);
    line("Rust, tuned", &mut || {
        let find = timed(|| p.find(&scene.view));
        let count = timed(|| p.count());
        [find, count, timed(|| p.write()), 0.0]
    });
    let mut p = Columns::default();
    p.load(&scene.sprites);
    line("Rust, Juke's layout", &mut || {
        let find = timed(|| p.find(&scene.view));
        let count = timed(|| p.count());
        let write = timed(|| p.write());
        [find, count, write, timed(|| _ = p.rows())]
    });
    for (name, text) in sources {
        // the same painter without its last step, and without its last two
        let less = |n: usize| {
            let short = ["        write()\n", "        count()\n"][..n].iter().fold(text.clone(), |s, line| {
                assert_eq!(s.matches(line).count(), 1);
                s.replace(line, "")
            });
            let mut p = InJuke::new(&short, true);
            p.load(&scene.sprites);
            p.view(&scene.view);
            p
        };
        let (mut one, mut two, mut all) = (less(2), less(1), less(0));
        line(name, &mut || {
            let find = timed(|| one.tick());
            let count = timed(|| two.tick()) - find;
            let write = timed(|| all.tick()) - find - count;
            [find, count, write, timed(|| _ = all.rows())]
        });
    }
}
/// What it costs to reach Juke through C, without any sprites in it.
fn interface(source: &str) {
    let mut p = InJuke::new(source, true);
    let scene = Scene::new(100_000, 1.0, 16);
    let mut nothing = InJuke::new("object Painter {\n    n = 0\n}", true);
    let each = |n: usize, f: &mut dyn FnMut()| {
        f();
        middle(&mut (0..101).map(|_| timed(|| (0..n).for_each(|_| f())) / n as f64).collect::<Vec<_>>()).0
    };
    println!("\n### The C interface\n\n| | Time |\n| --- | --- |");
    println!("| One tick in which nothing happens | {:.0} ns |", each(1000, &mut || nothing.tick()));
    println!("| Setting the four edges of the view | {:.0} ns |", each(1000, &mut || p.view(&scene.view)));
    println!("| Asking where one list is | {:.0} ns |", each(1000, &mut || _ = p.list("instances.x")));
    let load = each(5, &mut || p.load(&scene.sprites));
    println!("| Handing over 100,000 sprites, ten numbers each | {:.3} ms |", load / 1e6);
}

fn main() {
    if let Some(done) = count::start_again() {
        std::process::exit(done.code().unwrap_or(1))
    }
    let mut args = std::env::args().skip(1);
    let sprites: usize = args.next().map_or(100_000, |n| n.parse().expect("how many sprites"));
    let mut sources: Vec<(String, String)> =
        args.map(|file| (file.clone(), std::fs::read_to_string(&file).expect("a file"))).collect();
    if sources.is_empty() {
        sources.push(("Juke".into(), SOURCE.into()))
    }
    println!("Nothing is measured well while something else runs. {PICTURES} pictures for each line.");
    speed("All of them are seen", Scene::new(sprites, 1.0, 16), &sources);
    speed("Half of them are seen", Scene::new(sprites, 0.5, 16), &sources);
    speed("Most of them are left out", Scene::new(sprites, 0.1, 16), &sources);
    speed("Another image or layer from sprite to sprite, 1,024 of them", Scene::new(sprites, 1.0, 256), &sources);
    steps(sprites, 1.0, &sources);
    steps(sprites, 0.1, &sources);
    memory(sprites, &sources);
    interface(&sources[0].1)
}
