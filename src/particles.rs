use crate::state::AppState;
use bevy::prelude::*;
use bevy::sprite::MaterialMesh2dBundle;
use rand::Rng;

pub struct ParticlePlugin;

impl Plugin for ParticlePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(AppState::ResultNormal), spawn_particles)
            .add_systems(OnEnter(AppState::ResultParty), spawn_particles)
            .add_systems(
                Update,
                update_particles.run_if(in_state(AppState::SpinningNormal)),
            )
            .add_systems(
                Update,
                update_particles.run_if(in_state(AppState::SpinningParty)),
            )
            .add_systems(
                Update,
                update_particles.run_if(in_state(AppState::ResultNormal)),
            )
            .add_systems(
                Update,
                update_particles.run_if(in_state(AppState::ResultParty)),
            )
            .add_systems(OnExit(AppState::ResultNormal), cleanup_particles)
            .add_systems(OnExit(AppState::ResultParty), cleanup_particles)
            .add_systems(OnEnter(AppState::Menu), cleanup_particles);
    }
}

#[derive(Event)]
pub struct ParticleEvent;

#[derive(Component)]
struct Particle {
    velocity: Vec2,
    rotation_speed: f32,
    flip_speed: f32,
}

pub fn spawn_particles(mut events: EventReader<ParticleEvent>, mut commands: Commands) {
    for _ in events.read() {
        let mut rng = rand::thread_rng();

        for _ in 0..400 {
            let color = Color::hsl(rng.gen_range(0.0..360.0), 1.0, 0.6);
            let confetti_width = rng.gen_range(6.0..14.0);
            let confetti_height = rng.gen_range(18.0..36.0);
            commands.spawn((
                Particle {
                    velocity: Vec2::new(rng.gen_range(-400.0..400.0), rng.gen_range(800.0..2500.0)),
                    rotation_speed: rng.gen_range(-15.0..15.0),
                    flip_speed: rng.gen_range(1.5..8.0),
                },
                SpriteBundle {
                    sprite: Sprite {
                        color,
                        custom_size: Some(Vec2::new(confetti_width, confetti_height)),
                        ..default()
                    },
                    transform: Transform::from_xyz(0.0, -350.0, 20.0),
                    ..default()
                },
            ));
        }
    }
}

fn update_particles(time: Res<Time>, mut query: Query<(&mut Transform, &mut Particle)>) {
    let delta = time.delta_seconds();

    let gravity = 600.0;
    let drag_x = 0.25;

    for (mut tf, mut p) in query.iter_mut() {
        tf.scale.x = (time.elapsed_seconds() * p.flip_speed).sin();

        let drag_y = if p.velocity.y > 0.0 { 0.25 } else { 1.5 };

        p.velocity.x -= p.velocity.x * drag_x * delta;
        p.velocity.y -= p.velocity.y * drag_y * delta;

        p.velocity.y -= gravity * delta;

        tf.translation.x += p.velocity.x * delta;
        tf.translation.y += p.velocity.y * delta;
        tf.rotate_z(p.rotation_speed * delta);
    }
}

fn cleanup_particles(mut commands: Commands, query: Query<Entity, With<Particle>>) {
    for ent in &query {
        commands.entity(ent).despawn();
    }
}
