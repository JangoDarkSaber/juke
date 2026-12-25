//! Gems and wolves, the small complete game in game/gems.volley. Everything that happens is decided there. This file
//! only draws it, passes on the keys, and shows a cue as a flash, a ring or a word.
//!
//! Open game/gems.volley in any editor, change it and save: the game goes on with the new version.
use bevy::{camera::ScalingMode, prelude::*, window::WindowResolution};
use lab::{Controls, LabPlugin, Note, Saved};
use std::path::{Path, PathBuf};
use volley_bevy_native::{Cue, First, GamePlugin, Object, Place, ffi::Volley};

const BUILT_IN: &str = include_str!("../../../game/gems.volley");
const NIGHT: Color = Color::srgb_u8(13, 21, 51);
const FIELD: Color = Color::srgb_u8(23, 38, 96);
const LINE: Color = Color::srgb_u8(44, 66, 148);
const YELLOW: Color = Color::srgb_u8(255, 212, 42);
const CORAL: Color = Color::srgb_u8(255, 90, 60);
const MINT: Color = Color::srgb_u8(120, 240, 200);
const WHITE: Color = Color::WHITE;
/// The level, in meters. The same as in the game file.
const LEVEL: Vec2 = Vec2::new(16.0, 9.0);

fn main() -> AppExit {
    let path = std::env::args().nth(1).map(PathBuf::from).unwrap_or_else(|| {
        let here = PathBuf::from("game/gems.volley");
        if here.exists() { here } else { Path::new(env!("CARGO_MANIFEST_DIR")).join("../game/gems.volley") }
    });
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Gems and wolves".into(),
                resolution: WindowResolution::new(1120, 760),
                ..default()
            }),
            ..default()
        }))
        .add_plugins((LabPlugin { hz: 60 }, GamePlugin { path, built_in: BUILT_IN, first: "Game" }))
        .insert_resource(ClearColor(NIGHT))
        .insert_resource(Say { text: "".into(), left: 0.0 })
        .add_systems(Startup, (scene, words))
        .add_systems(PreUpdate, keys.after(bevy::input::InputSystems))
        .add_systems(Update, (dress, (turn, show_cues, fade, count, tell)).chain())
        .run()
}

/// Which of a body's looks this is, and how much of the last hit is left.
#[derive(Component)]
struct Look {
    size: f32,
    paint: Handle<ColorMaterial>,
    color: Color,
    flash: f32,
    /// Grows before a bite or a shot, so that it can be seen coming.
    swell: f32,
    way: f32,
}
/// A ring that grows and fades.
#[derive(Component)]
struct Ring {
    age: f32,
    lasts: f32,
    size: f32,
}
#[derive(Component)]
struct Heart(usize);
/// Darkens the level behind the title.
#[derive(Component)]
struct Shade;
#[derive(Component, PartialEq, Clone, Copy)]
enum Word {
    Title,
    Below,
    Keys,
    Wave,
    Score,
    Gems,
    File,
}
/// What the line at the bottom says about the last save, and for how long.
#[derive(Resource)]
struct Say {
    text: String,
    left: f32,
}

fn scene(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut paints: ResMut<Assets<ColorMaterial>>) {
    commands.spawn((
        Camera2d,
        Projection::Orthographic(OrthographicProjection {
            scaling_mode: ScalingMode::AutoMin { min_width: LEVEL.x + 1.0, min_height: LEVEL.y + 2.6 },
            ..OrthographicProjection::default_2d()
        }),
    ));
    let mut part = |m: Mesh, c: Color, at: Vec3| {
        (Mesh2d(meshes.add(m)), MeshMaterial2d(paints.add(c)), Transform::from_translation(at))
    };
    commands.spawn(part(Rectangle::new(LEVEL.x + 0.1, LEVEL.y + 0.1).into(), LINE, Vec3::ZERO));
    commands.spawn(part(Rectangle::from_size(LEVEL).into(), FIELD, Vec3::Z * 0.1));
    for x in -7..=7 {
        for y in -4..=4 {
            commands.spawn(part(Circle::new(0.025).into(), LINE, Vec3::new(x as f32, y as f32, 0.2)));
        }
    }
}
fn words(mut commands: Commands) {
    let font = |s: f32| TextFont { font_size: s.into(), ..default() };
    let bar = |top: Option<Val>, bottom: Option<Val>| Node {
        position_type: PositionType::Absolute,
        left: px(0),
        width: percent(100),
        top: top.unwrap_or_default(),
        bottom: bottom.unwrap_or_default(),
        padding: UiRect::axes(px(28), px(14)),
        align_items: AlignItems::Center,
        justify_content: JustifyContent::SpaceBetween,
        ..default()
    };
    commands.spawn(bar(Some(px(0)), None)).with_children(|p| {
        p.spawn(Node { width: px(260), column_gap: px(8), ..default() }).with_children(|p| {
            for i in 0..5 {
                p.spawn((
                    Heart(i),
                    Node { width: px(20), height: px(20), border_radius: BorderRadius::MAX, ..default() },
                    BackgroundColor(LINE),
                ));
            }
        });
        p.spawn((Word::Wave, Text::new(""), font(24.0), TextColor(WHITE)));
        p.spawn(Node { width: px(260), justify_content: JustifyContent::FlexEnd, ..default() }).with_child((
            Word::Score,
            Text::new(""),
            font(20.0),
            TextColor(WHITE),
        ));
    });
    commands.spawn(bar(None, Some(px(0)))).with_children(|p| {
        p.spawn((Word::Gems, Text::new(""), font(20.0), TextColor(MINT), Node { flex_shrink: 0.0, ..default() }));
        p.spawn((
            Word::File,
            Text::new(""),
            font(15.0),
            TextColor(WHITE),
            Node { max_width: percent(65), ..default() },
        ));
    });
    commands
        .spawn((
            Shade,
            BackgroundColor(NIGHT.with_alpha(0.6)),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                row_gap: px(10),
                ..default()
            },
        ))
        .with_children(|p| {
            p.spawn((Word::Title, Text::new(""), font(64.0), TextColor(YELLOW)));
            p.spawn((Word::Below, Text::new(""), font(24.0), TextColor(WHITE)));
            p.spawn((Word::Keys, Text::new(""), font(16.0), TextColor(MINT)));
        });
}

fn keys(keys: Res<ButtonInput<KeyCode>>, mut c: ResMut<Controls>) {
    let held = |a, b| keys.any_pressed([a, b]) as i32 as f32;
    c.direction = Vec2::new(
        held(KeyCode::ArrowRight, KeyCode::KeyD) - held(KeyCode::ArrowLeft, KeyCode::KeyA),
        held(KeyCode::ArrowUp, KeyCode::KeyW) - held(KeyCode::ArrowDown, KeyCode::KeyS),
    )
    .normalize_or_zero();
    // these stay on until a tick has seen them
    c.jump |= keys.just_pressed(KeyCode::Space);
    c.dash |= keys.any_just_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
}

/// Gives everyone who is new something to be seen by.
fn dress(
    new: Query<(Entity, &Object, &Place), Without<Look>>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut paints: ResMut<Assets<ColorMaterial>>,
) {
    for (e, o, p) in &new {
        let (size, color, z) = match &o.kind[..] {
            "Hero" => (0.35, YELLOW, 5.0),
            "Wolf" => (0.35, CORAL, 4.0),
            "Archer" => (0.35, WHITE, 4.0),
            "Bolt" => (0.12, YELLOW, 3.0),
            "Arrow" => (0.1, WHITE, 3.0),
            "Gem" => (0.17, MINT, 2.0),
            _ => (0.2, LINE, 2.0),
        };
        let shape: Mesh = match &o.kind[..] {
            "Bolt" | "Arrow" => Capsule2d::new(size, size * 3.0).into(),
            "Gem" => RegularPolygon::new(size, 4).into(),
            _ => Circle::new(size).into(),
        };
        let paint = paints.add(color);
        let mut at = Transform::from_xyz(p.now.x, p.now.z, z);
        at.scale = Vec3::splat(0.01);
        commands
            .entity(e)
            .insert((
                Mesh2d(meshes.add(shape)),
                MeshMaterial2d(paint.clone()),
                at,
                Look { size, paint: paint.clone(), color, flash: 0.0, swell: 0.0, way: 0.0 },
            ))
            .with_children(|c| {
                // everything looks up, and is turned from there
                let mut part = |m: Mesh, color: Color, x: f32, y: f32| {
                    c.spawn((Mesh2d(meshes.add(m)), MeshMaterial2d(paints.add(color)), Transform::from_xyz(x, y, 0.1)));
                };
                match &o.kind[..] {
                    "Hero" => {
                        for x in [-0.12, 0.12] {
                            part(Circle::new(0.06).into(), NIGHT, x, 0.14)
                        }
                    }
                    "Wolf" => {
                        for side in [-1.0, 1.0] {
                            let ear = [(0.08, 0.28), (0.32, 0.12), (0.27, 0.46)].map(|p| Vec2::new(p.0 * side, p.1));
                            part(Triangle2d::new(ear[0], ear[1], ear[2]).into(), CORAL, 0.0, 0.0);
                            part(Circle::new(0.045).into(), NIGHT, 0.11 * side, 0.15)
                        }
                    }
                    "Archer" => {
                        part(Circle::new(0.2).into(), CORAL, 0.0, 0.0);
                        part(Rectangle::new(0.62, 0.06).into(), WHITE, 0.0, 0.42)
                    }
                    _ => {}
                }
            });
    }
}

/// Between two ticks everyone is drawn between the two places.
fn turn(
    time: Res<Time>,
    fixed: Res<Time<Fixed>>,
    mut all: Query<(&Object, &Place, &mut Look, &mut Transform)>,
    mut paints: ResMut<Assets<ColorMaterial>>,
) {
    let (k, dt) = (fixed.overstep_fraction(), time.delta_secs());
    let hero = all.iter().find(|x| x.0.kind == "Hero").map(|x| x.1.now);
    for (o, p, mut look, mut t) in &mut all {
        let at = p.was.lerp(p.now, k);
        (t.translation.x, t.translation.y) = (at.x, at.z);
        let mut way = p.now - p.was;
        if way.length_squared() < 1e-6 && matches!(&o.kind[..], "Wolf" | "Archer") {
            way = hero.map_or(Vec3::ZERO, |h| h - p.now)
        }
        if o.kind == "Gem" {
            look.way += dt * 2.0
        } else if way.length_squared() > 1e-6 {
            let want = (-way.x).atan2(way.z);
            let turn =
                (want - look.way + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
            look.way += if look.size < 0.2 { turn } else { turn * (dt * 14.0).min(1.0) }
        }
        t.rotation = Quat::from_rotation_z(look.way);
        look.flash = (look.flash - dt * 5.0).max(0.0);
        look.swell = (look.swell - dt * 1.6).max(0.0);
        let full = 1.0 + look.flash * 0.25 + (look.swell * 9.0).sin().abs() * look.swell * 0.3;
        t.scale = Vec3::splat(t.scale.x + (full - t.scale.x) * (dt * 18.0).min(1.0));
        if let Some(mut paint) = paints.get_mut(&look.paint) {
            let bright = if look.color == WHITE { CORAL } else { WHITE };
            paint.color = look.color.mix(&bright, look.flash)
        }
    }
}

fn show_cues(
    mut cues: MessageReader<Cue>,
    mut looks: Query<&mut Look>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut paints: ResMut<Assets<ColorMaterial>>,
) {
    for c in cues.read() {
        let mut ring = |color: Color, size: f32, lasts: f32| {
            commands.spawn((
                Ring { age: 0.0, lasts, size },
                Mesh2d(meshes.add(Annulus::new(0.86, 1.0))),
                MeshMaterial2d(paints.add(color)),
                Transform::from_xyz(c.at.x, c.at.z, 6.0).with_scale(Vec3::splat(0.05)),
            ));
        };
        match &c.name[..] {
            "gem" => ring(MINT, 0.6, 0.25),
            "fell" => ring(CORAL, 0.9, 0.35),
            "dash" => ring(YELLOW, 0.7, 0.3),
            "blast" => ring(MINT, 4.0, 0.5),
            _ => {}
        }
        if let Some(mut look) = c.from.and_then(|e| looks.get_mut(e).ok()) {
            match &c.name[..] {
                "hurt" => look.flash = 1.0,
                "growl" | "aim" => look.swell = 1.0,
                _ => {}
            }
        }
    }
}
fn fade(
    time: Res<Time>,
    mut rings: Query<(Entity, &mut Ring, &mut Transform, &MeshMaterial2d<ColorMaterial>)>,
    mut paints: ResMut<Assets<ColorMaterial>>,
    mut commands: Commands,
) {
    for (e, mut r, mut t, paint) in &mut rings {
        r.age += time.delta_secs() / r.lasts;
        if r.age >= 1.0 {
            commands.entity(e).despawn();
            continue;
        }
        t.scale = Vec3::splat(r.size * (1.0 - (1.0 - r.age).powi(3)));
        if let Some(mut p) = paints.get_mut(&paint.0) {
            p.color.set_alpha(1.0 - r.age)
        }
    }
}

/// The words and the hearts. They are read from the game's own fields.
fn count(
    volley: NonSend<Volley>,
    first: Res<First>,
    say: Res<Say>,
    heroes: Query<&Object>,
    mut words: Query<(&Word, &mut Text)>,
    mut hearts: Query<(&Heart, &mut BackgroundColor)>,
    mut shade: Query<&mut Visibility, With<Shade>>,
) {
    let game = |field: &str| volley.get(first.0, field).unwrap_or(0.0);
    let hero = heroes.iter().find(|o| o.kind == "Hero").map(|o| o.handle);
    let hero = |field: &str| hero.and_then(|h| volley.get(h, field)).unwrap_or(0.0);
    let (playing, won, wave) = (game("playing") > 0.0, game("won") > 0.0, game("wave"));
    let waves = volley.tuned(first.0, "waves").map_or(0.0, |t| t.0);
    for (w, mut t) in &mut words {
        let new = match w {
            _ if playing && matches!(w, Word::Title | Word::Below | Word::Keys) => String::new(),
            Word::Title if wave == 0.0 => "Gems and wolves".into(),
            Word::Title if won => "You made it".into(),
            Word::Title => "The wolves got you".into(),
            Word::Below => "Press Space to play".into(),
            Word::Keys => "Arrows run    Shift dashes    Space turns five gems or more into a blast".into(),
            Word::Wave if wave > 0.0 => format!("Wave {wave} of {waves}"),
            Word::Wave => String::new(),
            Word::Score => format!("{}   best {}", game("score"), game("best")),
            Word::Gems if !playing => String::new(),
            Word::Gems => match hero("gems") {
                1.0 => "1 gem".into(),
                n if n < 5.0 => format!("{n} gems"),
                n => format!("{n} gems   Space: blast"),
            },
            Word::File => say.text.clone(),
        };
        if t.0 != new {
            t.0 = new
        }
    }
    for mut v in &mut shade {
        v.set_if_neq(if playing { Visibility::Hidden } else { Visibility::Visible });
    }
    for (h, mut c) in &mut hearts {
        c.set_if_neq(BackgroundColor(if (h.0 as f32) < hero("health.left") { YELLOW } else { LINE }));
    }
}

/// What became of the last save, and errors of the game's code.
fn tell(time: Res<Time>, mut say: ResMut<Say>, mut saved: MessageReader<Saved>, mut notes: MessageReader<Note>) {
    let mut new = vec![];
    for s in saved.read() {
        new.push(match s {
            Saved::Live { ms, changes } if changes.is_empty() => {
                format!("The new version runs, {ms:.0} ms after the save")
            }
            Saved::Live { ms, changes } => {
                let all: Vec<_> =
                    changes.iter().map(|c| format!("{} went from {} to {}", c.name, c.from, c.to)).collect();
                format!("{}, {ms:.0} ms after the save", all.join(", "))
            }
            Saved::Waiting(why) => why.clone(),
            Saved::Refused { line, message, .. } => format!("Not taken. Line {line}: {message}"),
        })
    }
    new.extend(notes.read().map(|n| n.text.clone()));
    if let Some(text) = new.pop() {
        *say = Say { text, left: 8.0 }
    }
    if say.left > 0.0 {
        say.left -= time.delta_secs();
        if say.left <= 0.0 {
            say.text.clear()
        }
    }
}
