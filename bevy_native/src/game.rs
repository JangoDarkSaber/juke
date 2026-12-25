//! Runs a whole Volley game inside Bevy. Gameplay code makes, moves and destroys its own objects, and this plugin
//! gives each of them an entity to draw. It knows nothing about any one game.
use crate::ffi::{self, Handle, Volley};
use crate::jump_lab::{Held, watch};
use crate::objects::Event;
use bevy::prelude::*;
use lab::{Controls, GameFile, Note};
use std::{collections::BTreeSet, path::PathBuf};

pub struct GamePlugin {
    /// The file to play, and what to play if there is a mistake in it at the start.
    pub path: PathBuf,
    pub built_in: &'static str,
    /// The kind of the one object that the game starts with. It gets the player's input.
    pub first: &'static str,
}
/// Somebody in the Volley world. Its entity comes and goes with it.
#[derive(Component, Clone)]
pub struct Object {
    pub kind: String,
    pub handle: Handle,
}
/// Where it is, now and one tick ago, and its radius, from the middle to the edge, in meters.
#[derive(Component, Clone, Copy, Default, Debug)]
pub struct Place {
    pub now: Vec3,
    pub was: Vec3,
    pub radius: f32,
}
/// `cue("coin")`, and where it happened.
#[derive(Message, Clone)]
pub struct Cue {
    pub name: String,
    pub from: Option<Entity>,
    pub at: Vec3,
}
/// The object that the game started with.
#[derive(Resource)]
pub struct First(pub Handle);
#[derive(Resource, Default)]
struct Kinds(BTreeSet<String>);

impl Plugin for GamePlugin {
    fn build(&self, app: &mut App) {
        let hz = app.world().resource::<Time<Fixed>>().timestep().as_secs_f64().recip().round() as u32;
        let (file, text) = GameFile::open(&self.path);
        let open = |text: &str| {
            let mut v = Volley::open(text, hz, false).map_err(|e| format!("line {}: {}", e.line, e.message))?;
            let first = v.spawn(self.first, self.first, 0).ok_or(format!("there is no {}", self.first))?;
            Ok::<_, String>((v, first))
        };
        let ((volley, first), file) = match text.map(|t| open(&t)) {
            Some(Ok(v)) => (v, file),
            // without a C compiler, for one, nothing can run
            _ => (open(self.built_in).unwrap_or_else(|e| panic!("the game cannot start: {e}")), file.retry()),
        };
        app.insert_non_send(volley)
            .insert_resource(file)
            .insert_resource(First(first))
            .init_resource::<Held>()
            .init_resource::<Kinds>()
            .add_message::<Cue>()
            .add_systems(PreUpdate, watch) // never during a tick
            .add_systems(FixedUpdate, step);
    }
}

fn step(
    mut commands: Commands,
    mut volley: NonSendMut<Volley>,
    mut kinds: ResMut<Kinds>,
    controls: Res<Controls>,
    first: Res<First>,
    mut places: Query<&mut Place>,
    mut cues: MessageWriter<Cue>,
    mut notes: MessageWriter<Note>,
) {
    let flags = if controls.jump { ffi::JUMP } else { 0 } | if controls.dash { ffi::DASH } else { 0 };
    let way = controls.direction;
    if volley.tick(&[ffi::Input { object: first.0, move_x: way.x, move_y: way.y, flags }]).is_none() {
        notes.write(Note { fault: true, undone: false, text: "Volley could not run this tick".into() });
        return;
    }
    let entity = |host_id| Entity::try_from_bits(host_id).filter(|_| host_id != 0);
    for e in volley.events() {
        match e {
            Event::Made { object, kind } => {
                let new = commands.spawn_empty().id();
                if volley.set_host_id(object, new.to_bits()) {
                    kinds.0.insert(kind.clone());
                    commands.entity(new).insert(Object { kind, handle: object });
                } else {
                    // made and destroyed in the same step, so nobody has to see it
                    commands.entity(new).despawn()
                }
            }
            Event::Gone { host_id } => {
                if let Some(e) = entity(host_id) {
                    commands.entity(e).despawn()
                }
            }
            Event::Cue { host_id, name } => {
                let from = entity(host_id);
                let at = from.and_then(|e| places.get(e).ok()).map_or(Vec3::ZERO, |p| p.now);
                cues.write(Cue { name, from, at });
            }
        }
    }
    for kind in &kinds.0 {
        let (Some(now), Some(radii)) = (volley.places(kind), volley.radii(kind)) else { continue };
        for ((o, now), radius) in volley.objects(kind).into_iter().zip(now).zip(radii) {
            let (Some(e), now) = (entity(o.host_id), Vec3::from(now)) else { continue };
            match places.get_mut(e) {
                Ok(mut p) => *p = Place { now, was: p.now, radius },
                Err(_) => {
                    commands.entity(e).insert(Place { now, was: now, radius });
                }
            }
        }
    }
    for m in volley.messages() {
        notes.write(Note { fault: m.fault, undone: m.undone, text: m.text });
    }
}
