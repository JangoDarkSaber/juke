//! Volley jump lab, in Bevy. Open game/player.vol in any editor, change a number and save.
mod ffi;
mod plugin;
use bevy::{
    asset::RenderAssetUsages,
    camera::ScalingMode,
    input_focus::InputFocus,
    mesh::{Indices, PrimitiveTopology},
    picking::Pickable,
    prelude::*,
    ui_widgets::{Activate, Button},
    window::WindowResizeConstraints,
};
use ffi::Volley;
use plugin::*;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const BUILT_IN: &str = include_str!("../../game/player.vol");
const HZ: u32 = 60;
const VIEW: f32 = 9.6; // metres from top to bottom of the window
const LANE: f32 = 3.744;
const STAR: f32 = 1.8; // feet must reach this height
const R: f32 = 0.4;
const PLAYERS: [(&str, Color, Color, Option<f32>); 2] = [("Ada", YELLOW, WHITE, None), ("Bo", WHITE, CORAL, Some(7.5))];
const INK: Color = Color::srgb_u8(13, 21, 51);
const YELLOW: Color = Color::srgb_u8(255, 212, 42);
const WHITE: Color = Color::WHITE;
const CORAL: Color = Color::srgb_u8(255, 90, 60);
const RED: Color = Color::srgb_u8(196, 42, 20);
const BLUE: Color = Color::srgb_u8(23, 70, 209);
const WALLS: [(Color, Color); 2] =
    [(Color::srgb_u8(31, 85, 230), BLUE), (Color::srgb_u8(16, 58, 168), Color::srgb_u8(12, 45, 134))];

fn floor(lane: usize) -> f32 {
    VIEW * 0.4 - LANE * (lane + 1) as f32 + 0.35
}
fn from_top(y: f32) -> Val {
    vh((VIEW / 2.0 - y) / VIEW * 100.0)
}

#[derive(Component)]
struct Jumper {
    lane: usize,
    top: f32,
    peak: f32,
    squash: f32,
    hit: f32,
    reached: bool,
}
#[derive(Component)]
struct Art(Entity);
#[derive(Component)]
struct Shadow(Entity);
#[derive(Component)]
struct Star(Entity);
#[derive(Component)]
struct Peak(Entity);
#[derive(Component)]
struct PeakLabel(Entity);
#[derive(Component)]
struct SpeedLabel(Entity);
#[derive(Component)]
struct BoButton;
#[derive(Component)]
struct Status;
#[derive(Component)]
struct StatusText;
#[derive(Resource)]
struct Auto {
    on: bool,
    clock: Timer,
}
#[derive(Resource)]
struct Facing(f32);
#[derive(Resource)]
struct Log(Option<fs::File>);

fn main() -> AppExit {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let path = args.iter().find(|a| !a.starts_with("--")).map(PathBuf::from).unwrap_or_else(|| {
        let here = PathBuf::from("game/player.vol");
        if here.exists() { here } else { Path::new(env!("CARGO_MANIFEST_DIR")).join("../game/player.vol") }
    });
    let log = args.iter().any(|a| a == "--log").then(|| {
        let p = path.with_file_name("session-log.csv");
        let fresh = !p.exists();
        let mut f = fs::File::options().create(true).append(true).open(&p).expect("could not write session-log.csv");
        if fresh {
            let _ = writeln!(f, "unix_ms,event,ms_from_save,detail");
        }
        f
    });
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Volley jump lab".into(),
                resolution: (960, 720).into(),
                resize_constraints: WindowResizeConstraints { min_width: 720.0, min_height: 560.0, ..default() },
                ..default()
            }),
            ..default()
        }))
        .add_plugins(VolleyPlugin { path, fallback: BUILT_IN, hz: HZ })
        .insert_resource(ClearColor(BLUE))
        .insert_resource(Auto { on: true, clock: Timer::from_seconds(1.6, TimerMode::Repeating) })
        .insert_resource(Facing(1.0))
        .insert_resource(Log(log))
        .add_systems(Startup, (scene, panel))
        .add_systems(PreUpdate, controls.after(bevy::input::InputSystems))
        .add_systems(FixedPostUpdate, judge)
        .add_systems(Update, (fit, pose, labels, report))
        .run()
}

/* ---------- scene ---------- */
fn star_mesh(r: f32) -> Mesh {
    let mut p = vec![[0.0, 0.0, 0.0]];
    p.extend((0..10).map(|i| {
        let a = std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
        let q = if i % 2 == 1 { r * 0.46 } else { r };
        [a.cos() * q, a.sin() * q, 0.0]
    }));
    let n = p.len();
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, p)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; n])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0, 0.0]; n])
        .with_inserted_indices(Indices::U32((0..10).flat_map(|i| [0, i + 1, (i + 1) % 10 + 1]).collect()))
}
fn scene(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut paints: ResMut<Assets<ColorMaterial>>,
    mut volley: NonSendMut<Volley>,
) {
    commands.spawn((
        Camera2d,
        Projection::Orthographic(OrthographicProjection {
            scaling_mode: ScalingMode::FixedVertical { viewport_height: VIEW },
            ..OrthographicProjection::default_2d()
        }),
    ));
    let mut part = |m: Mesh, c: Color, x: f32, y: f32, z: f32| {
        (Mesh2d(meshes.add(m)), MeshMaterial2d(paints.add(c)), Transform::from_xyz(x, y, z))
    };
    for (lane, (name, main, trim, own)) in PLAYERS.into_iter().enumerate() {
        let y = floor(lane);
        let wide = 60.0;
        commands.spawn(part(Rectangle::new(wide, LANE).into(), WALLS[lane].0, 0.0, y - 0.35 + LANE / 2.0, 0.0));
        commands.spawn(part(Rectangle::new(wide, 0.35).into(), WALLS[lane].1, 0.0, y - 0.175, 1.0));
        commands.spawn(part(Rectangle::new(wide, 0.05).into(), WHITE, 0.0, y, 1.1));
        for m in [1.0, 2.0] {
            commands.spawn(part(Rectangle::new(wide, 0.015).into(), WHITE.with_alpha(0.25), 0.0, y + m, 1.2));
        }
        let hang = y + STAR + 2.3 * R;
        let top = y - 0.35 + LANE;
        commands.spawn(part(
            Rectangle::new(0.015, top - hang).into(),
            WHITE.with_alpha(0.45),
            0.0,
            (top + hang) / 2.0,
            1.3,
        ));

        let jumper = commands
            .spawn((
                Jumper { lane, top: 0.0, peak: 0.0, squash: 0.0, hit: 0.0, reached: false },
                Body { grounded: true, ..default() },
            ))
            .id();
        let h = volley.spawn("Player", name, jumper.to_bits()).expect("the gameplay code defines Player");
        if own.is_some() {
            volley.set_own(h, "jump_speed", own);
        }
        commands.entity(jumper).insert(VolleyObject(h));
        commands.spawn((Star(jumper), part(star_mesh(0.26), YELLOW, 0.0, hang, 1.4)));
        commands.spawn((
            Peak(jumper),
            Visibility::Hidden,
            part(Rectangle::new(wide, 0.035).into(), YELLOW, 0.0, y, 1.5),
        ));
        commands.spawn((Shadow(jumper), part(Ellipse::new(R, 0.06).into(), INK.with_alpha(0.35), 0.0, y - 0.08, 1.6)));
        commands.spawn((Art(jumper), Transform::from_xyz(0.0, y, 2.0), Visibility::default())).with_children(|p| {
            for s in [-1.0, 1.0] {
                p.spawn(part(Capsule2d::new(0.035, 0.22).into(), INK, s * 0.14, 0.14, 0.0));
                p.spawn(part(Capsule2d::new(0.035, 0.08).into(), INK, s * 0.14 + 0.03, 0.035, 0.0))
                    .entry::<Transform>()
                    .and_modify(|mut t| t.rotation = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2));
            }
            p.spawn(part(Circle::new(R).into(), main, 0.0, R * 1.3, 0.1));
            // two panels cut from the same circle, like the seams of a volleyball
            for (turn, half) in [(1.25, 0.95), (-1.9, 0.85)] {
                p.spawn(part(CircularSegment::new(R, half).into(), trim, 0.0, R * 1.3, 0.2))
                    .entry::<Transform>()
                    .and_modify(move |mut t| t.rotation = Quat::from_rotation_z(turn));
            }
            for s in [-1.0, 1.0] {
                let x = 0.08 + s * 0.11;
                p.spawn(part(Ellipse::new(0.09, 0.115).into(), INK, x, R * 1.5, 0.3));
                p.spawn(part(Ellipse::new(0.075, 0.1).into(), WHITE, x, R * 1.5, 0.4));
                p.spawn(part(Circle::new(0.042).into(), INK, x + 0.025, R * 1.5, 0.5));
            }
            p.spawn(part(Ellipse::new(0.06, 0.035).into(), INK, 0.08, R * 1.08, 0.3));
        });
        // text sits in the interface layer so it stays sharp at any window size
        let small = TextFont { font_size: 15.0.into(), ..default() };
        let at = |top: Val| Node { position_type: PositionType::Absolute, top, left: px(20), ..default() };
        commands.spawn((
            Text::new(name),
            TextFont { font_size: 22.0.into(), ..default() },
            TextColor(WHITE),
            Node { margin: UiRect::top(px(8)), ..at(from_top(top)) },
            Pickable::IGNORE,
        ));
        commands.spawn((
            SpeedLabel(jumper),
            Text::default(),
            small.clone(),
            TextColor(WHITE),
            Node { margin: UiRect::top(px(36)), ..at(from_top(top)) },
            Pickable::IGNORE,
        ));
        for m in [1.0, 2.0] {
            commands.spawn((
                Text::new(format!("{m} m")),
                small.clone(),
                TextColor(WHITE),
                Node { margin: UiRect::top(px(-20)), ..at(from_top(y + m)) },
                Pickable::IGNORE,
            ));
        }
        commands.spawn((
            PeakLabel(jumper),
            Text::default(),
            small,
            TextColor(YELLOW),
            Node {
                position_type: PositionType::Absolute,
                right: px(20),
                top: from_top(y),
                margin: UiRect::top(px(-22)),
                ..default()
            },
            Pickable::IGNORE,
        ));
    }
}
fn panel(mut commands: Commands) {
    let font = |s: f32| TextFont { font_size: s.into(), ..default() };
    let bar = |top: Val, height: Val| Node {
        position_type: PositionType::Absolute,
        left: px(0),
        top,
        width: percent(100),
        height,
        padding: UiRect::horizontal(px(20)),
        column_gap: px(12),
        align_items: AlignItems::Center,
        ..default()
    };
    let key = |w: f32| Node {
        min_width: px(w),
        height: px(40),
        padding: UiRect::horizontal(px(14)),
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        border_radius: BorderRadius::all(px(8)),
        ..default()
    };
    commands.spawn((bar(vh(0), vh(10)), BackgroundColor(YELLOW))).with_children(|p| {
        p.spawn((Text::new("Jump speed"), font(20.0), TextColor(INK)));
        for (sign, by) in [("-", -0.5), ("+", 0.5)] {
            p.spawn((Button, key(48.0), BackgroundColor(INK)))
                .with_child((Text::new(sign), font(24.0), TextColor(WHITE), Pickable::IGNORE))
                .observe(
                    move |_: On<Activate>, source: Res<Source>, mut status: Query<&mut Text, With<StatusText>>| {
                        if let Err(e) = nudge(&source.path, "jump_speed", by)
                            && let Ok(mut t) = status.single_mut()
                        {
                            t.0 = e
                        }
                    },
                );
        }
        p.spawn((Button, BoButton, key(150.0), BackgroundColor(WHITE)))
            .with_child((Text::new(""), font(15.0), TextColor(INK), Pickable::IGNORE))
            .observe(|_: On<Activate>, mut volley: NonSendMut<Volley>, q: Query<(&Jumper, &VolleyObject)>| {
                for (j, o) in &q {
                    if j.lane == 1
                        && let Some((v, own)) = volley.tuned(o.0, "jump_speed")
                    {
                        volley.set_own(o.0, "jump_speed", (!own).then_some(v));
                    }
                }
            });
        p.spawn((
            Text::new("Arrows move   Space jumps   Shift dashes   A auto jump"),
            font(14.0),
            TextColor(INK),
            Node { margin: UiRect::left(auto()), flex_shrink: 1.0, ..default() },
        ));
    });
    commands.spawn((Status, bar(vh(88), vh(12)), BackgroundColor(INK))).with_child((StatusText, Text::new("Running. Open game/player.vol in any text editor, change jump_speed and save. Bo has his own value, so only Ada should change."), font(17.0), TextColor(WHITE)));
}

/* ---------- playing ---------- */
fn controls(
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    mut c: ResMut<Controls>,
    mut auto: ResMut<Auto>,
    mut facing: ResMut<Facing>,
    focus: Option<ResMut<InputFocus>>,
) {
    if let Some(mut f) = focus {
        f.clear()
    } // a clicked button must not take the next press of Space
    let x = keys.pressed(KeyCode::ArrowRight) as i32 as f32 - keys.pressed(KeyCode::ArrowLeft) as i32 as f32;
    let (jump, dash) = (
        keys.any_just_pressed([KeyCode::Space, KeyCode::ArrowUp]),
        keys.any_just_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]),
    );
    if x != 0.0 {
        facing.0 = x
    }
    if x != 0.0 || jump || dash {
        auto.on = false
    }
    if keys.just_pressed(KeyCode::KeyA) {
        auto.on = !auto.on
    }
    c.dash |= dash;
    c.jump |= jump || auto.clock.tick(time.delta()).just_finished() && auto.on;
    c.direction.x = if c.dash && x == 0.0 { facing.0 } else { x }; // a dash with no arrow held goes the way they face
}
/// After each tick: record how high each jump went, and whether it reached the star.
fn judge(mut q: Query<(&mut Jumper, &Body)>) {
    for (mut j, b) in &mut q {
        if b.pos.y > 0.0 {
            j.top = if b.was.y > 0.0 { j.top.max(b.pos.y) } else { b.pos.y };
            if b.pos.y >= STAR && !j.reached {
                (j.reached, j.hit) = (true, 1.0)
            }
        } else if b.was.y > 0.0 {
            (j.peak, j.squash, j.reached) = (j.top, 1.0, false)
        }
        j.squash *= 0.86;
        j.hit *= 0.95;
    }
}
fn fit(windows: Query<&Window>, mut limit: ResMut<Limit>) {
    if let Ok(w) = windows.single() {
        limit.0 = (w.width() / w.height() * VIEW / 2.0 - 0.7).max(1.0)
    }
}
fn pose(
    time: Res<Time<Fixed>>,
    facing: Res<Facing>,
    q: Query<(&Jumper, &Body)>,
    mut art: Query<(&Art, &mut Transform), (Without<Shadow>, Without<Star>, Without<Peak>)>,
    mut shadows: Query<(&Shadow, &mut Transform), (Without<Star>, Without<Peak>)>,
    mut stars: Query<(&Star, &mut Transform), Without<Peak>>,
    mut peaks: Query<(&Peak, &mut Transform, &mut Visibility)>,
) {
    let k = time.overstep_fraction();
    for (a, mut t) in &mut art {
        let Ok((j, b)) = q.get(a.0) else { continue };
        let p = b.was.lerp(b.pos, k);
        let v = (b.pos - b.was) * HZ as f32;
        let sq = j.squash * 0.22 - (v.y.abs() * 0.014).min(0.14);
        t.translation = Vec3::new(p.x, floor(j.lane) + p.y, 2.0);
        t.scale = Vec3::new((1.0 + sq) * facing.0, 1.0 - sq, 1.0);
        t.rotation = Quat::from_rotation_z((-v.x * 0.03).clamp(-0.35, 0.35));
    }
    for (s, mut t) in &mut shadows {
        let Ok((_, b)) = q.get(s.0) else { continue };
        let p = b.was.lerp(b.pos, k);
        t.translation.x = p.x;
        t.scale = Vec3::splat((1.0 - p.y / 3.4).max(0.35));
    }
    for (s, mut t) in &mut stars {
        if let Ok((j, _)) = q.get(s.0) {
            t.scale = Vec3::splat(1.0 + j.hit * 0.9);
            t.rotation = Quat::from_rotation_z(j.hit * 1.2)
        }
    }
    for (s, mut t, mut v) in &mut peaks {
        if let Ok((j, _)) = q.get(s.0)
            && j.peak > 0.0
        {
            t.translation.y = floor(j.lane) + j.peak;
            *v = Visibility::Visible
        }
    }
}
fn labels(
    volley: NonSend<Volley>,
    q: Query<(&Jumper, &VolleyObject)>,
    mut speeds: Query<(&SpeedLabel, &mut Text), Without<PeakLabel>>,
    mut peaks: Query<(&PeakLabel, &mut Text, &mut Node), Without<SpeedLabel>>,
    bo: Query<&Children, With<BoButton>>,
    mut texts: Query<&mut Text, (Without<SpeedLabel>, Without<PeakLabel>)>,
) {
    let set = |t: &mut Mut<Text>, s: String| {
        if t.0 != s {
            t.0 = s
        }
    };
    for (l, mut t) in &mut speeds {
        if let Ok((_, o)) = q.get(l.0)
            && let Some((v, own)) = volley.tuned(o.0, "jump_speed")
        {
            set(&mut t, format!("{} {v} mps", if own { "own" } else { "default" }))
        }
    }
    for (l, mut t, mut n) in &mut peaks {
        if let Ok((j, _)) = q.get(l.0)
            && j.peak > 0.0
        {
            set(&mut t, format!("jumped {:.2} m", j.peak));
            let y = from_top(floor(j.lane) + j.peak);
            if n.top != y {
                n.top = y
            }
        }
    }
    for (j, o) in &q {
        if j.lane == 1
            && let (Some((_, own)), Ok(kids)) = (volley.tuned(o.0, "jump_speed"), bo.single())
        {
            for k in kids {
                if let Ok(mut t) = texts.get_mut(*k) {
                    set(&mut t, if own { "Give Bo the default".into() } else { "Let Bo keep his".into() })
                }
            }
        }
    }
}

/* ---------- saving ---------- */
/// The buttons do what a designer does: edit the number in the file and save it.
fn nudge(path: &Path, field: &str, by: f32) -> Result<(), String> {
    let text = fs::read_to_string(path).map_err(|e| format!("Could not read {}: {e}", path.display()))?;
    let lost = || format!("Could not find a number for {field} in {}", path.display());
    let start = text
        .split_inclusive('\n')
        .scan(0, |at, l| {
            let s = *at;
            *at += l.len();
            Some((s, l))
        })
        .find(|(_, l)| l.trim_start().strip_prefix(field).is_some_and(|r| r.trim_start().starts_with(':')))
        .and_then(|(s, l)| l.find('=').map(|e| s + e + 1))
        .ok_or_else(lost)?;
    let from = start + text[start..].len() - text[start..].trim_start().len();
    let len = text[from..].find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(0);
    let v: f32 = text[from..from + len].parse().map_err(|_| lost())?;
    fs::write(path, format!("{}{}{}", &text[..from], (v + by).max(0.0), &text[from + len..]))
        .map_err(|e| format!("Could not save {}: {e}", path.display()))
}
fn report(
    mut saved: MessageReader<Saved>,
    mut notes: MessageReader<Note>,
    mut log: ResMut<Log>,
    mut bar: Query<&mut BackgroundColor, With<Status>>,
    mut text: Query<&mut Text, With<StatusText>>,
) {
    let (Ok(mut bar), Ok(mut text)) = (bar.single_mut(), text.single_mut()) else { return };
    let mut show = |event: &str, ms: Option<f64>, s: String, color: Color| {
        if let Some(f) = &mut log.0 {
            let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
            let _ = writeln!(
                f,
                "{now},{event},{},\"{}\"",
                ms.map(|m| format!("{m:.1}")).unwrap_or_default(),
                s.replace('"', "\"\"")
            );
        }
        text.0 = s;
        bar.0 = color;
    };
    for s in saved.read() {
        match s {
            Saved::Live { ms, changes } => {
                let what: Vec<_> =
                    changes.iter().map(|c| format!("{} went from {} to {}", c.name, c.from, c.to)).collect();
                show(
                    "live",
                    Some(*ms),
                    format!(
                        "Live {ms:.0} ms after the save. {}. Nobody restarted or lost their place.",
                        if what.is_empty() { "The new code is running".into() } else { what.join(", ") }
                    ),
                    INK,
                )
            }
            Saved::Waiting(w) => show(
                "waiting",
                None,
                format!(
                    "Waiting to save. {}",
                    w.message.replace("Save again when it finishes", "This will go in when it finishes.")
                ),
                RED,
            ),
            Saved::Refused { ms, why } => show(
                "refused",
                Some(*ms),
                format!(
                    "Not saved. {}{}. The game is still running the last good version.",
                    if why.line > 0 { format!("Line {}: ", why.line) } else { String::new() },
                    why.message
                ),
                RED,
            ),
        }
    }
    for n in notes.read() {
        if n.fault {
            show("fault", None, format!("The code hit a fault. {}. Everything else kept running.", n.text), RED)
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_buttons_edit_only_the_number() {
        let p = std::env::temp_dir().join(format!("volley-nudge-{}.vol", std::process::id()));
        std::fs::write(&p, super::BUILT_IN).unwrap();
        super::nudge(&p, "jump_speed", 0.5).unwrap();
        assert_eq!(
            std::fs::read_to_string(&p).unwrap(),
            super::BUILT_IN.replace("jump_speed: Speed = 7.5mps", "jump_speed: Speed = 8mps")
        );
        // Windows editors end lines with two characters
        let windows = super::BUILT_IN.replace('\n', "\r\n");
        std::fs::write(&p, &windows).unwrap();
        super::nudge(&p, "gravity", -1.0).unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), windows.replace("20mps2", "19mps2"));
        assert!(crate::ffi::Volley::new(&windows, 60, 8).is_ok());
        std::fs::remove_file(p).unwrap();
    }
}
