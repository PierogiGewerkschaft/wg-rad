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
}

pub fn spawn_particles(
    mut events: EventReader<ParticleEvent>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
) {
    for _ in events.read() {
        let mut rng = rand::thread_rng();
        let mesh = meshes.add(RegularPolygon::new(12.0, 4));

        for _ in 0..200 {
            let color = Color::hsl(rng.gen_range(0.0..360.0), 1.0, 0.6);
            commands.spawn((
                Particle {
                    velocity: Vec2::new(rng.gen_range(-300.0..300.0), rng.gen_range(300.0..1700.0)),
                    rotation_speed: rng.gen_range(-15.0..15.0),
                },
                MaterialMesh2dBundle {
                    mesh: mesh.clone().into(),
                    material: materials.add(color),
                    transform: Transform::from_xyz(0.0, -350.0, 20.0),
                    ..default()
                },
            ));
        }
    }
}

fn update_particles(time: Res<Time>, mut query: Query<(&mut Transform, &mut Particle)>) {
    for (mut tf, mut p) in query.iter_mut() {
        tf.translation.x += p.velocity.x * time.delta_seconds();
        tf.translation.y += p.velocity.y * time.delta_seconds();
        tf.rotate_z(p.rotation_speed * time.delta_seconds());
        p.velocity.y -= 1500.0 * time.delta_seconds();
    }
}

fn cleanup_particles(mut commands: Commands, query: Query<Entity, With<Particle>>) {
    for ent in &query {
        commands.entity(ent).despawn();
    }
}
