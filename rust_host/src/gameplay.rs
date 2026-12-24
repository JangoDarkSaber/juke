//! The player: running, forgiving jumps and a dash. This file is what game/player.vol is compared with.
use bevy::prelude::*;
use lab::{Body, Controls, Limit, Player};
use std::time::Duration;

use crate::tuning::{Overrides, Tuning};

const DASH_TIME: Duration = Duration::from_millis(150);

#[derive(Component, Default)]
#[require(Overrides, Motion, JumpWindow)]
pub struct Velocity(Vec3);

/// Everything that moves the player this tick adds to this.
#[derive(Component, Default)]
struct Motion(Vec3);

/// Time since the player last stood on the ground, and since jump was last pressed. `None` once used.
#[derive(Component, Default)]
struct JumpWindow {
    grounded: Option<Duration>,
    pressed: Option<Duration>,
}

/// Present while the player is dashing. Inserting another replaces it, and removing it or the player stops it.
#[derive(Component)]
struct Dash {
    direction: Vec3,
    distance: f32,
    timer: Timer,
}

pub fn plugin(app: &mut App) {
    app.add_observer(|add: On<Add<Player>>, mut commands: Commands| {
        commands.entity(add.entity).insert(Velocity::default());
    })
    .add_systems(FixedUpdate, (run, jump, fall, start_dash, dash, travel).chain());
}

fn run(controls: Res<Controls>, tuning: Res<Tuning>, mut players: Query<(&Body, &mut Velocity, &mut Motion)>) {
    for (body, mut velocity, mut motion) in &mut players {
        motion.0 = Vec3::ZERO;
        velocity.0.x = controls.direction.x * tuning.run_speed;
        velocity.0.z = controls.direction.y * tuning.run_speed;
        if body.grounded {
            velocity.0.y = velocity.0.y.max(0.0);
        }
    }
}

fn jump(
    time: Res<Time>,
    controls: Res<Controls>,
    tuning: Res<Tuning>,
    mut players: Query<(&Body, &Overrides, &mut Velocity, &mut JumpWindow)>,
) {
    // Half a tick of slack, so rounding cannot cost the player the last tick
    let within = |since: Option<Duration>, limit| since.is_some_and(|t| t <= limit + time.delta() / 2);
    for (body, overrides, mut velocity, mut window) in &mut players {
        let age = |t: Option<Duration>| t.map(|t| t + time.delta());
        window.grounded = if body.grounded { Some(Duration::ZERO) } else { age(window.grounded) };
        window.pressed = if controls.jump { Some(Duration::ZERO) } else { age(window.pressed) };

        if within(window.grounded, tuning.coyote_time) && within(window.pressed, tuning.jump_buffer) {
            velocity.0.y = overrides.jump_speed.unwrap_or(tuning.jump_speed);
            *window = JumpWindow::default();
        }
    }
}

/// Moves at the average of this tick's start and end speeds, so the tick rate cannot change the jump.
fn fall(time: Res<Time>, tuning: Res<Tuning>, mut players: Query<(&mut Velocity, &mut Motion)>) {
    for (mut velocity, mut motion) in &mut players {
        let speed_lost = tuning.gravity * time.delta_secs();
        velocity.0.y -= speed_lost;
        motion.0.y += speed_lost * time.delta_secs() * 0.5;
    }
}

fn start_dash(
    controls: Res<Controls>,
    tuning: Res<Tuning>,
    players: Query<Entity, With<Velocity>>,
    mut commands: Commands,
) {
    let direction = Vec3::new(controls.direction.x, 0.0, controls.direction.y).normalize_or_zero();
    if !controls.dash || direction == Vec3::ZERO {
        return;
    }
    for player in &players {
        commands.entity(player).insert(Dash {
            direction,
            distance: tuning.dash_speed * DASH_TIME.as_secs_f32() * 0.5,
            timer: Timer::new(DASH_TIME, TimerMode::Once),
        });
    }
}

fn dash(time: Res<Time>, mut players: Query<(Entity, &mut Dash, &mut Motion)>, mut commands: Commands) {
    let ease = |t: f32| EaseFunction::QuadraticOut.sample_clamped(t);
    for (player, mut dash, mut motion) in &mut players {
        let before = ease(dash.timer.fraction());
        let after = ease(dash.timer.tick(time.delta()).fraction());
        motion.0 += dash.direction * dash.distance * (after - before);
        if dash.timer.is_finished() {
            commands.entity(player).remove::<Dash>();
        }
    }
}

fn travel(time: Res<Time>, limit: Res<Limit>, mut players: Query<(&Velocity, &Motion, &mut Body)>) {
    for (velocity, motion, mut body) in &mut players {
        body.travel(velocity.0 * time.delta_secs() + motion.0, &limit);
    }
}
