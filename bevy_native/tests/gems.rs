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
