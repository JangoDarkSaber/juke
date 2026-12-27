//! Every painter has to come to the one right answer, in every scene, in every one of a row of pictures.
use engine_lab::*;

/// All of them, and Juke compiled for editing as well.
fn all() -> Vec<(String, Box<dyn Painter>)> {
    let juke = |more: &str| {
        [("Juke", in_juke::SOURCE), ("Juke, data-oriented", in_juke::FAST)]
            .map(|(n, s)| (format!("{n}{more}"), s.into()))
    };
    let mut all = everyone(&juke(""), true);
    all.extend(everyone(&juke(", for editing"), false).into_iter().filter(|p| p.0.contains("editing")));
    all
}
/// What the graphics card would get.
fn rows(p: &dyn Painter) -> Vec<Instance> {
    let mut card = vec![Instance::default(); 200_000];
    let n = p.pack(&mut card);
    card.truncate(n);
    card
}
fn hold(name: &str, p: &mut dyn Painter, sprites: &[Sprite], view: &View) {
    p.load(sprites);
    assert!(p.draw(sprites, view), "{name}");
    check(sprites, view, &rows(p), &p.draws()).unwrap_or_else(|e| panic!("{name}: {e}"))
}

#[test]
fn random_pictures_come_out_right() {
    for (name, mut p) in all() {
        for (count, seen, images) in [(2000, 0.1, 16), (2000, 0.5, 16), (2000, 1.0, 16), (3000, 1.0, 256), (7, 0.5, 3)]
        {
            let mut s = Scene::new(count, seen, images);
            for _ in 0..12 {
                hold(&name, &mut *p, &s.sprites, &s.view);
                s.next()
            }
        }
    }
}
/// The scenes are what they say they are, so that nobody measures something else.
#[test]
fn as_many_are_seen_as_the_scene_promises() {
    for (seen, from, to) in [(0.1, 0.09, 0.13), (0.5, 0.49, 0.53), (1.0, 1.0, 1.0)] {
        let mut s = Scene::new(20_000, seen, 16);
        for _ in 0..30 {
            let part = s.sprites.iter().filter(|x| s.view.sees(x)).count() as f32 / s.sprites.len() as f32;
            assert!((from..=to).contains(&part), "{part} instead of {seen}");
            s.next()
        }
        assert_eq!(s.sprites.len(), 20_000)
    }
    let changes = |images| {
        let s = Scene::new(20_000, 1.0, images);
        s.sprites.windows(2).filter(|w| w[0].group() != w[1].group()).count() as f32 / 20_000.0
    };
    assert!(changes(16) > 0.98 && changes(256) > 0.998, "layer or image change from one sprite to the next");
}
/// Nobody has to have a C++ compiler. But every system that GitHub tests on has one, so there nobody may be left out
/// without a word.
#[test]
fn on_github_all_painters_take_part() {
    if std::env::var_os("GITHUB_ACTIONS").is_some() {
        let names: Vec<String> = all().into_iter().map(|(name, _)| name).collect();
        assert_eq!(names.iter().filter(|n| n.starts_with("C++")).count(), 5, "{names:?}")
    }
}
/// Nobody, one, everyone in one group, on the edge, and places that are not numbers.
#[test]
fn corners_come_out_right() {
    let view = View { left: 0.0, right: 10.0, bottom: 0.0, top: 10.0 };
    let one = Sprite { x: 5.0, y: 5.0, half_width: 0.5, half_height: 0.5, ..Default::default() };
    let at = |x, y| Sprite { x, y, ..one };
    let edge = vec![
        at(-1.0, 5.0),
        at((-1.0f32).next_up(), 5.0),
        at(11.0, 5.0),
        at(11.0f32.next_down(), 5.0),
        at(5.0, -1.0),
        at(5.0, (-1.0f32).next_up()),
        at(5.0, 11.0),
        at(5.0, 11.0f32.next_down()),
    ];
    assert_eq!(edge.iter().filter(|s| view.sees(s)).count(), 4);
    let strange = vec![at(f32::NAN, 5.0), one, at(5.0, f32::NAN), at(f32::INFINITY, 5.0), at(5.0, f32::NEG_INFINITY)];
    assert_eq!(strange.iter().filter(|s| view.sees(s)).count(), 1);
    let last = Sprite { layer: LAYERS - 1, image: IMAGES - 1, ..one };
    let all_of_them = [vec![], vec![one], vec![at(99.0, 99.0)], vec![one; 700], edge, strange, vec![last, one, last]];
    for (name, mut p) in all() {
        for sprites in &all_of_them {
            // twice, with a full picture in between, so that nothing is left over
            hold(&name, &mut *p, sprites, &view);
            hold(&name, &mut *p, &vec![one; 1300], &view);
            hold(&name, &mut *p, sprites, &view)
        }
    }
}
/// The checker itself notices every kind of wrong answer.
#[test]
fn a_wrong_answer_is_noticed() {
    let s = Scene::new(500, 0.5, 4);
    let (rows, draws) = answer(&s.sprites, &s.view);
    let fine = |r: &[Instance], d: &[Draw]| check(&s.sprites, &s.view, r, d).is_ok();
    assert!(fine(&rows, &draws));
    let changed = |how: &dyn Fn(&mut Vec<Instance>, &mut Vec<Draw>)| {
        let (mut r, mut d) = (rows.clone(), draws.clone());
        how(&mut r, &mut d);
        fine(&r, &d)
    };
    let in_one = draws.iter().find(|d| d.count > 1).unwrap().first as usize;
    assert!(!changed(&|r, _| r.swap(in_one, in_one + 1)), "the order within an image");
    assert!(!changed(&|r, _| r.truncate(rows.len() - 1)));
    assert!(!changed(&|r, _| r.push(rows[0])));
    assert!(!changed(&|r, _| r[7].tint = r[7].tint.next_up()));
    assert!(!changed(&|_, d| d.swap(0, 1)));
    assert!(!changed(&|_, d| d[3].count += 1));
    assert!(!changed(&|_, d| d[3].first += 1));
    assert!(!changed(&|_, d| d[3].layer ^= 1));
    assert!(!changed(&|_, d| d.truncate(draws.len() - 1)));
    assert!(!changed(&|_, d| d.push(draws[0])));
}

/// Layers and images that are not there. Most of them would be another image if somebody only looked at both together.
const NOT_THERE: [(u32, u32); 12] = [
    (0, IMAGES),                  // like layer 1, image 0
    (1, 300),                     // like layer 2, image 44
    (LAYERS - 2, 2 * IMAGES - 1), // like the last one
    (LAYERS - 1, IMAGES),
    (LAYERS, 0),
    (9, 0),
    (0, LAYERS * IMAGES),
    (0, u32::MAX),
    (u32::MAX, 0),
    (1 << 24, 0), // 32 bits are not enough for these, and what is left of them is layer 0, image 0
    (u32::MAX, IMAGES),
    (0x0100_0001, 3), // and here layer 1, image 3
];
/// A sprite with an image that is not there leaves the picture before as it was, in every version and every time, and the
/// one after is right again. It is the first one that is seen, or the last one, so that most of the work is done by then.
#[test]
fn an_image_that_is_not_there_leaves_the_last_picture() {
    for (name, mut p) in all() {
        let mut s = Scene::new(3000, 0.7, 256);
        for (i, (layer, image)) in NOT_THERE.into_iter().enumerate() {
            hold(&name, &mut *p, &s.sprites, &s.view);
            let (rows_before, draws) = (rows(&*p), p.draws());
            let sees = |x: &Sprite| s.view.sees(x);
            let (first, last) = (s.sprites.iter().position(sees).unwrap(), s.sprites.iter().rposition(sees).unwrap());
            for at in [first, last] {
                let mut wrong = s.sprites.clone();
                (wrong[at].layer, wrong[at].image) = (layer, image);
                p.load(&wrong);
                // twice, because the second time is not the same for somebody who remembers things
                for _ in 0..2 {
                    assert!(!p.draw(&wrong, &s.view), "{name} takes layer {layer}, image {image}");
                    assert!(rows(&*p) == rows_before && p.draws() == draws, "{name}: half of picture {i} was left")
                }
            }
            s.next()
        }
        hold(&name, &mut *p, &s.sprites, &s.view)
    }
}
/// Everybody agrees on which pictures there are, whatever the numbers are. Whoever is not seen does not matter.
#[test]
fn everybody_refuses_the_same_pictures() {
    let mut r = Rng(5);
    let mut all = all();
    let (mut fine, mut wrong) = (0, 0);
    for _ in 0..300 {
        let mut s = Scene::new(40, 0.5, 256);
        for _ in 0..1 + r.below(2) {
            let near = |r: &mut Rng, n: u32| match r.below(4) {
                0 => r.below(n),
                1 => n - 1 + r.below(3),
                2 => n * r.below(6),
                _ => u32::MAX - r.below(n),
            };
            let at = r.below(40) as usize;
            (s.sprites[at].layer, s.sprites[at].image) = (near(&mut r, LAYERS), near(&mut r, IMAGES))
        }
        let there = s.sprites.iter().filter(|x| s.view.sees(x)).all(|x| x.layer < LAYERS && x.image < IMAGES);
        *if there { &mut fine } else { &mut wrong } += 1;
        for (name, p) in &mut all {
            p.load(&s.sprites);
            assert_eq!(p.draw(&s.sprites, &s.view), there, "{name}: {:?}", s.sprites);
            if there {
                check(&s.sprites, &s.view, &rows(&**p), &p.draws()).unwrap_or_else(|e| panic!("{name}: {e}"))
            }
        }
    }
    assert!(fine > 100 && wrong > 100, "{fine} and {wrong}")
}
/// The painter can be changed between two pictures, together with what it writes for each sprite.
#[test]
fn the_painter_can_be_changed_between_two_pictures() {
    let mut p = in_juke::InJuke::new(in_juke::SOURCE, true);
    let mut s = Scene::new(2000, 0.5, 16);
    hold("before", &mut p, &s.sprites, &s.view);
    let other = in_juke::SOURCE
        .replacen("part Instance {", "part Instance {\n    glow = 0.5", 1)
        .replace("tint: sprite.tint", "tint: sprite.tint\n                glow: sprite.tint / 2");
    p.reload(&other);
    s.next();
    hold("changed", &mut p, &s.sprites, &s.view);
    let (tint, glow) = (p.list("instances.tint"), p.list("instances.glow"));
    assert!(!tint.is_empty() && tint.iter().zip(glow).all(|(t, g)| t / 2.0 == *g));
    p.reload(in_juke::SOURCE);
    s.next();
    hold("changed back", &mut p, &s.sprites, &s.view)
}
/// As many as the measurements use, and where the limit is: a step may have a million turns of loops, and a picture
/// takes two for each sprite that is seen.
#[test]
fn a_hundred_thousand_fit_into_one_step() {
    let s = Scene::new(100_000, 1.0, 256);
    let mut p = in_juke::InJuke::new(in_juke::SOURCE, true);
    hold("Juke", &mut p, &s.sprites, &s.view);
    let many = Scene::new(520_000, 1.0, 16);
    p.load(&many.sprites);
    p.view(&many.view);
    p.tick();
    assert_eq!(p.error().unwrap(), "Painter.update stopped at line 103: This ran too long and was stopped");
    assert_eq!(rows(&p).len(), 100_000)
}
