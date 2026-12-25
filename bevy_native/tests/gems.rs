//! The small complete game inside Bevy, without a window. A host may not change how it goes, so whoever only ever presses
//! Space comes to the same lines as in native/tests/gems.txt, which a host in Rust and one in C have to reach as well.
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use lab::{Controls, LabPlugin, Note};
use std::collections::BTreeMap;
use volley_bevy_native::{Cue, First, GamePlugin, Object, Place, ffi::Volley};

const GAME: &str = include_str!("../../game/gems.volley");
const RECORDED: &str = include_str!("../../native/tests/gems.txt");

#[test]
fn a_whole_game_goes_as_it_was_recorded() {
    let path = std::env::temp_dir().join(format!("volley-gems-{}", std::process::id()));
    std::fs::write(&path, GAME).unwrap();
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        LabPlugin { hz: 60 },
        GamePlugin { path: path.clone(), built_in: "", first: "Game" },
    ))
    .insert_resource(TimeUpdateStrategy::FixedTimesteps(1));
    app.update(); // Bevy's clock starts here, and the first tick is in the next frame
    let (mut lines, mut cues) = (String::new(), 0);
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for t in 1..=3000 {
        let get = |app: &App, field: &str| {
            let w = app.world();
            w.non_send::<Volley>().get(w.resource::<First>().0, field).unwrap()
        };
        let jump = get(&app, "playing") == 0.0;
        app.world_mut().resource_mut::<Controls>().jump = jump;
        app.update();
        let w = app.world_mut();
        cues += w.resource_mut::<Messages<Cue>>().drain().count();
        let notes: Vec<_> = w.resource_mut::<Messages<Note>>().drain().map(|n| n.text).collect();
        assert!(notes.is_empty(), "{notes:?}");
        // everyone in the Volley world has exactly one entity, in the right place
        let mut entities: BTreeMap<String, Vec<[f32; 3]>> = BTreeMap::new();
        for (o, p) in w.query::<(&Object, &Place)>().iter(w) {
            entities.entry(o.kind.clone()).or_default().push(p.now.to_array())
        }
        for kind in ["Hero", "Wolf", "Archer", "Bolt", "Arrow", "Gem"] {
            let sorted = |mut v: Vec<[f32; 3]>| {
                v.sort_by(|a, b| a.partial_cmp(b).unwrap());
                v
            };
            let drawn = sorted(entities.remove(kind).unwrap_or_default());
            *seen.entry(kind.into()).or_default() += drawn.len();
            assert_eq!(drawn, sorted(w.non_send::<Volley>().places(kind).unwrap()), "{kind} in tick {t}");
        }
        assert!(entities.is_empty());
        if t % 200 == 0 {
            let [wave, score, best] = ["wave", "score", "best"].map(|f| get(&app, f));
            let hash = app.world().non_send::<Volley>().hash();
            lines += &format!("{t} {hash:016x} wave {wave} score {score} best {best} cues {cues}\n")
        }
    }
    let _ = std::fs::remove_file(path);
    let lazy = RECORDED.split("lazy\n").nth(1).unwrap();
    assert_eq!(lines.lines().collect::<Vec<_>>(), lazy.lines().take(15).collect::<Vec<_>>());
    assert!(seen.len() == 6 && seen.values().all(|n| *n > 0), "{seen:?}");
}

/// The screen repeats no rule of the game: whoever changes one in the game file sees the new one everywhere.
#[test]
fn the_screen_reads_every_rule_from_the_game() {
    use volley_bevy_native::gems::{Heart, Word, Words};
    let path = std::env::temp_dir().join(format!("volley-words-{}", std::process::id()));
    std::fs::write(&path, GAME).unwrap();
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        LabPlugin { hz: 60 },
        GamePlugin { path: path.clone(), built_in: "", first: "Game" },
        Words,
    ))
    .insert_resource(TimeUpdateStrategy::FixedTimesteps(1));
    let look = |app: &mut App, jump: bool| {
        for i in 0..3 {
            app.world_mut().resource_mut::<Controls>().jump = jump && i == 0;
            app.update();
        }
        let w = app.world_mut();
        let words: Vec<(Word, String)> = w.query::<(&Word, &Text)>().iter(w).map(|(k, t)| (*k, t.0.clone())).collect();
        let read = |kind: Word| words.iter().find(|x| x.0 == kind).unwrap().1.clone();
        let read = [Word::Keys, Word::Wave, Word::Gems].map(read);
        (read, w.query::<&Heart>().iter(w).count())
    };
    let ([keys, ..], hearts) = look(&mut app, false);
    assert!(keys.contains("turns 5 gems or more"), "{keys}");
    assert_eq!(hearts, 5);
    // the same game with other rules, saved while it runs
    let other = [("blast_price = 5", "blast_price = 1"), ("most: 5", "most: 7"), ("waves = 5", "waves = 3")]
        .iter()
        .fold(GAME.to_string(), |s, (from, to)| {
            assert_eq!(s.matches(from).count(), 1, "{from}");
            s.replace(from, to)
        });
    std::thread::sleep(std::time::Duration::from_millis(15));
    std::fs::write(&path, other).unwrap();
    look(&mut app, false);
    let ([keys, ..], hearts) = look(&mut app, false);
    assert!(keys.contains("turns 1 gem or more"), "{keys}");
    assert_eq!(hearts, 7);
    let ([keys, wave, gems], hearts) = look(&mut app, true);
    assert_eq!((&keys[..], &wave[..], &gems[..], hearts), ("", "Wave 1 of 3", "0 gems", 7));
    // as soon as the hero has enough for a blast, it is offered
    let hero = {
        let w = app.world_mut();
        w.query::<&Object>().iter(w).find(|o| o.kind == "Hero").unwrap().handle
    };
    assert!(app.world_mut().non_send_mut::<Volley>().set(hero, "gems", 1.0));
    assert_eq!(look(&mut app, false).0[2], "1 gem   Space: blast");
    let _ = std::fs::remove_file(path);
}

/// How far the drawing of an entity goes from its middle, and how far it goes to the right in the level.
fn drawn(app: &mut App, e: Entity) -> (f32, f32) {
    let w = app.world();
    let (mesh, at) = (w.get::<Mesh2d>(e).unwrap(), *w.get::<Transform>(e).unwrap());
    let mesh = w.resource::<Assets<Mesh>>().get(&mesh.0).unwrap();
    let points: Vec<Vec3> =
        mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap().iter().map(|p| Vec3::from(*p)).collect();
    let reach = points.iter().map(|p| (at.scale * *p).truncate().length()).fold(0.0, f32::max);
    // a circle made of corners reaches exactly as far as its radius, whichever way it is turned
    (reach, at.translation.x + reach)
}
/// The circle that is drawn is the circle that touches, and the hero stops where its edge meets the edge of the level.
#[test]
fn everyone_is_drawn_exactly_as_big_as_it_touches() {
    use volley_bevy_native::gems::{Figures, Ground, Look};
    let path = std::env::temp_dir().join(format!("volley-figures-{}", std::process::id()));
    std::fs::write(&path, GAME).unwrap();
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        AssetPlugin::default(),
        LabPlugin { hz: 60 },
        GamePlugin { path: path.clone(), built_in: "", first: "Game" },
        Figures,
    ))
    .init_asset::<Mesh>()
    .init_asset::<ColorMaterial>()
    .insert_resource(TimeUpdateStrategy::FixedTimesteps(1));
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    let mut at_the_edge = 0;
    let mut age: BTreeMap<Entity, usize> = BTreeMap::new();
    for t in 0..1500 {
        app.world_mut().resource_mut::<Controls>().jump = t == 1;
        // straight to the right until the edge of the level stops the hero
        app.world_mut().resource_mut::<Controls>().direction = Vec2::X;
        app.update();
        let w = app.world_mut();
        let all: Vec<(Entity, String, Place)> = w
            .query_filtered::<(Entity, &Object, &Place), With<Look>>()
            .iter(w)
            .map(|(e, o, p)| (e, o.kind.clone(), Place { now: p.now, was: p.was, radius: p.radius }))
            .collect();
        // the ground: its two layers are a line around the level, and the level itself
        let ground: Vec<Entity> = w.query_filtered::<Entity, With<Ground>>().iter(w).collect();
        let width = {
            let w = app.world();
            w.non_send::<Volley>().get(w.resource::<First>().0, "width").unwrap()
        };
        for (e, kind, p) in all {
            let radius = match &kind[..] {
                "Hero" | "Wolf" | "Archer" => 0.7,
                "Gem" => 0.35,
                _ => 0.25,
            };
            assert_eq!(p.radius, radius, "{kind}");
            let (reach, right) = drawn(&mut app, e);
            let old = age.entry(e).or_default();
            *old += 1;
            // newcomers grow for a moment, and whoever is about to attack or was hit swells for a moment, never shrinks
            if *old > 40 {
                assert!(reach > radius * 0.999 && reach < radius * 1.4, "{kind} in tick {t}: {reach}");
                *seen.entry(kind.clone()).or_default() += ((reach - radius).abs() < radius * 0.001) as usize
            }
            if kind == "Hero" && *old > 200 && (reach - radius).abs() < 1e-3 {
                assert_eq!(p.now.x + p.radius, width / 2.0, "the hero stands exactly at the edge");
                assert!(
                    (right - width / 2.0).abs() < 1e-3,
                    "drawn up to {right}, but the level ends at {}",
                    width / 2.0
                );
                at_the_edge += 1
            }
        }
        if t > 1 {
            let w = app.world();
            let field = w.get::<Mesh2d>(ground[1]).unwrap();
            let field = w.resource::<Assets<Mesh>>().get(&field.0).unwrap();
            let right = field.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap();
            let right = right.iter().map(|p| p[0]).fold(0.0, f32::max);
            assert_eq!(right, width / 2.0, "the level that is drawn is the level that holds the hero")
        }
    }
    let _ = std::fs::remove_file(path);
    assert!(at_the_edge > 30, "{at_the_edge}");
    for kind in ["Hero", "Wolf", "Gem"] {
        assert!(seen.get(kind).is_some_and(|n| *n > 30), "{seen:?}")
    }
}
