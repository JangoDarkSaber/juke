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
