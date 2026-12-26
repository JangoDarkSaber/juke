//! Every painter has to come to the one right answer, in every scene, in every one of a row of pictures.
use engine_lab::*;

type Make = (&'static str, fn() -> Box<dyn Painter>);
const ALL: [Make; 5] = [
    ("Rust, plain", || Box::new(in_rust::Plain::default())),
    ("Rust, tuned", || Box::new(in_rust::Tuned::default())),
    ("Rust, an array for each field", || Box::new(in_rust::Columns::default())),
    ("Juke", || Box::new(in_juke::InJuke::new(in_juke::SOURCE, true))),
    ("Juke, compiled for editing", || Box::new(in_juke::InJuke::new(in_juke::SOURCE, false))),
];

fn hold(name: &str, p: &mut dyn Painter, sprites: &[Sprite], view: &View) {
    p.load(sprites);
    p.draw(view);
    let draws = p.draws();
    check(sprites, view, p.rows(), &draws).unwrap_or_else(|e| panic!("{name}: {e}"))
}

#[test]
fn random_pictures_come_out_right() {
    for (name, make) in ALL {
        let mut p = make();
        for (count, seen, images) in [(2000, 0.1, 16), (2000, 0.5, 16), (2000, 1.0, 16), (3000, 1.0, 256), (7, 0.5, 3)]
        {
            let mut s = Scene::new(count, seen, images);
            for _ in 0..12 {
                hold(name, &mut *p, &s.sprites, &s.view);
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
    for sprites in [vec![], vec![one], vec![at(99.0, 99.0)], vec![one; 100], edge, strange, vec![last, one, last]] {
        for (name, make) in ALL {
            let mut p = make();
            // twice, with a full picture in between, so that nothing is left over
            hold(name, &mut *p, &sprites, &view);
            hold(name, &mut *p, &vec![one; 300], &view);
            hold(name, &mut *p, &sprites, &view)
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

/// An error in the middle of a picture leaves the picture before as it was, and the one after is right again.
#[test]
fn an_error_in_the_middle_of_a_picture_leaves_the_last_one() {
    // the last sprites have an image that is not there, so their group has no place in `starts`
    let mut p = in_juke::InJuke::new(in_juke::SOURCE, true);
    let mut s = Scene::new(3000, 0.7, 16);
    for round in 0..4 {
        hold("before", &mut p, &s.sprites, &s.view);
        let (rows, draws) = (p.rows().to_vec(), p.draws());
        let mut wrong = s.sprites.clone();
        let seen = wrong.iter().rposition(|x| s.view.sees(x)).unwrap();
        wrong[seen].layer = 9;
        p.load(&wrong);
        p.draw(&s.view);
        let why = p.error();
        if round == 0 {
            let why = why.expect("an error");
            assert!(why.contains("There is no item 2") && why.contains("It has 1025"), "{why}")
        }
        assert!(p.rows() == rows && p.draws() == draws, "half of a picture was left");
        s.next();
        (0..70).for_each(|_| p.tick()) // so that the next error is news again, and spare memory is given back
    }
    hold("after", &mut p, &s.sprites, &s.view)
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
    p.draw(&many.view);
    assert_eq!(p.error().unwrap(), "Painter.update stopped at line 95: This ran too long and was stopped");
    assert_eq!(p.rows().len(), 100_000)
}
