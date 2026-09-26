use crate::state::AppState;
use bevy::color::LinearRgba;
use bevy::prelude::*;
use bevy::render::mesh::{Indices, VertexAttributeValues};
use bevy::render::render_asset::RenderAssetUsages;
use bevy::render::render_resource::PrimitiveTopology;
use bevy::render::view::NoFrustumCulling;
use bevy::sprite::{ColorMaterial, MaterialMesh2dBundle};
use rand::Rng;

pub struct ParticlePlugin;

/// Confetti is simulated after the wheel publishes [`ParticleEvent`]s.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct ParticleUpdateSet;

impl Plugin for ParticlePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ParticleSim>()
            .add_event::<ParticleEvent>()
            .configure_sets(Update, ParticleUpdateSet)
            .add_systems(Startup, setup_confetti)
            .add_systems(
                Update,
                update_particles.in_set(ParticleUpdateSet).run_if(
                    in_state(AppState::SpinningNormal)
                        .or_else(in_state(AppState::SpinningParty))
                        .or_else(in_state(AppState::ResultNormal))
                        .or_else(in_state(AppState::ResultParty)),
                ),
            )
            .add_systems(OnExit(AppState::ResultNormal), cleanup_particles)
            .add_systems(OnExit(AppState::ResultParty), cleanup_particles)
            .add_systems(OnEnter(AppState::Menu), cleanup_particles);
    }
}

#[derive(Event)]
pub struct ParticleEvent;

const BURST_COUNT: usize = 450;
const MAX_PARTICLES: usize = 4096;
const GRAVITY: f32 = 600.0;
const DRAG_X: f32 = 0.25;
const DRAG_Y_UP: f32 = 0.25;
const DRAG_Y_DOWN: f32 = 1.5;
const SPAWN_X: f32 = 0.0;
const SPAWN_Y: f32 = -350.0;
/// A hitch (tab resume, shader compile) must not integrate a multi-second step.
const MAX_STEP: f32 = 1.0 / 20.0;

struct Confetti {
    pos: Vec2,
    vel: Vec2,
    rotation: f32,
    rotation_speed: f32,
    flip_speed: f32,
    half_width: f32,
    half_height: f32,
    color: [f32; 4],
}

/// All confetti lives in one mesh. Per-sprite entities were the Android hitch:
/// spawning, transforming, and despawning hundreds of them in a single frame.
#[derive(Resource, Default)]
struct ParticleSim {
    particles: Vec<Confetti>,
    mesh: Handle<Mesh>,
    entity: Option<Entity>,
    visible: bool,
}

fn setup_confetti(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
    mut sim: ResMut<ParticleSim>,
) {
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    // Degenerate quad so the asset is a valid, invisible mesh until the first burst.
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0, 0.0, 0.0]; 4]);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![[0.0, 0.0, 0.0, 0.0]; 4]);
    mesh.insert_indices(Indices::U32(vec![0, 0, 0, 0, 0, 0]));

    let mesh = meshes.add(mesh);
    let entity = commands
        .spawn((
            MaterialMesh2dBundle {
                mesh: mesh.clone().into(),
                material: materials.add(ColorMaterial::from(Color::WHITE)),
                transform: Transform::from_xyz(0.0, 0.0, 20.0),
                visibility: Visibility::Hidden,
                ..default()
            },
            // Bounds change every frame; Bevy does not refresh Aabbs after a mesh edit.
            NoFrustumCulling,
        ))
        .id();

    sim.mesh = mesh;
    sim.entity = Some(entity);
    sim.visible = false;
    sim.particles.reserve(BURST_COUNT * 2);
}

fn update_particles(
    time: Res<Time>,
    mut events: EventReader<ParticleEvent>,
    mut sim: ResMut<ParticleSim>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut visibility: Query<&mut Visibility>,
    cameras: Query<&OrthographicProjection, With<Camera2d>>,
) {
    if events.is_empty() && sim.particles.is_empty() {
        return;
    }

    for _ in events.read() {
        spawn_burst(&mut sim.particles);
    }

    if sim.particles.is_empty() {
        set_confetti_visible(false, &mut sim, &mut visibility);
        return;
    }

    let dt = time.delta_seconds().clamp(0.0, MAX_STEP);
    let elapsed = time.elapsed_seconds();
    let view = cameras
        .get_single()
        .map(|projection| projection.area)
        .unwrap_or(Rect::from_center_size(Vec2::ZERO, Vec2::splat(20_000.0)));

    sim.particles.retain_mut(|particle| {
        step_confetti(particle, dt);
        still_visible(particle, view)
    });

    if sim.particles.is_empty() {
        set_confetti_visible(false, &mut sim, &mut visibility);
        return;
    }

    let mesh_handle = sim.mesh.clone();
    if let Some(mesh) = meshes.get_mut(&mesh_handle) {
        write_confetti_mesh(mesh, &sim.particles, elapsed);
    }
    set_confetti_visible(true, &mut sim, &mut visibility);
}

fn spawn_burst(particles: &mut Vec<Confetti>) {
    reserve_burst_room(particles, BURST_COUNT, MAX_PARTICLES);
    let mut rng = rand::thread_rng();
    for _ in 0..BURST_COUNT {
        let color = Color::hsl(rng.gen_range(0.0..360.0), 1.0, 0.6);
        let linear = LinearRgba::from(color);
        let width = rng.gen_range(6.0..14.0);
        let height = rng.gen_range(18.0..36.0);
        particles.push(Confetti {
            pos: Vec2::new(SPAWN_X, SPAWN_Y),
            vel: Vec2::new(rng.gen_range(-300.0..300.0), rng.gen_range(800.0..2500.0)),
            rotation: 0.0,
            rotation_speed: rng.gen_range(-15.0..15.0),
            flip_speed: rng.gen_range(1.5..8.0),
            half_width: width * 0.5,
            half_height: height * 0.5,
            color: [linear.red, linear.green, linear.blue, linear.alpha],
        });
    }
}

fn reserve_burst_room(particles: &mut Vec<Confetti>, incoming: usize, max: usize) {
    let overflow = particles.len().saturating_add(incoming).saturating_sub(max);
    if overflow > 0 {
        let drop_n = overflow.min(particles.len());
        particles.drain(0..drop_n);
    }
}

fn step_confetti(particle: &mut Confetti, dt: f32) {
    let drag_y = if particle.vel.y > 0.0 {
        DRAG_Y_UP
    } else {
        DRAG_Y_DOWN
    };
    particle.vel.x -= particle.vel.x * DRAG_X * dt;
    particle.vel.y -= particle.vel.y * drag_y * dt;
    particle.vel.y -= GRAVITY * dt;
    particle.pos.x += particle.vel.x * dt;
    particle.pos.y += particle.vel.y * dt;
    particle.rotation += particle.rotation_speed * dt;
}

fn still_visible(particle: &Confetti, view: Rect) -> bool {
    let extent = particle.half_width.hypot(particle.half_height);
    let on_x = particle.pos.x > view.min.x - extent && particle.pos.x < view.max.x + extent;
    // Rising pieces spawn near the bottom and must be allowed to enter the view.
    let on_y = particle.pos.y > view.min.y - extent || particle.vel.y > 0.0;
    on_x && on_y
}

fn write_confetti_mesh(mesh: &mut Mesh, particles: &[Confetti], elapsed: f32) {
    let vert_count = particles.len() * 4;
    let index_count = particles.len() * 6;

    {
        let positions = position_buf(mesh);
        if positions.len() != vert_count {
            positions.resize(vert_count, [0.0; 3]);
        }
        for (i, particle) in particles.iter().enumerate() {
            let flip = (elapsed * particle.flip_speed).sin();
            let hw = particle.half_width * flip;
            let hh = particle.half_height;
            let (s, c) = particle.rotation.sin_cos();
            let corners = [(-hw, -hh), (hw, -hh), (-hw, hh), (hw, hh)];
            let base = i * 4;
            for (k, (lx, ly)) in corners.into_iter().enumerate() {
                positions[base + k] = [
                    particle.pos.x + c * lx - s * ly,
                    particle.pos.y + s * lx + c * ly,
                    0.0,
                ];
            }
        }
    }

    {
        let colors = color_buf(mesh);
        if colors.len() != vert_count {
            colors.resize(vert_count, [0.0; 4]);
        }
        for (i, particle) in particles.iter().enumerate() {
            let base = i * 4;
            for slot in &mut colors[base..base + 4] {
                *slot = particle.color;
            }
        }
    }

    {
        let indices = index_buf(mesh);
        if indices.len() != index_count {
            indices.resize(index_count, 0);
        }
        for i in 0..particles.len() as u32 {
            let b = i * 4;
            let o = (i as usize) * 6;
            // Same corner order the sprite pipeline used: TL, BL, BR / BR, TR, TL.
            indices[o] = b + 2;
            indices[o + 1] = b;
            indices[o + 2] = b + 1;
            indices[o + 3] = b + 1;
            indices[o + 4] = b + 3;
            indices[o + 5] = b + 2;
        }
    }
}

fn position_buf(mesh: &mut Mesh) -> &mut Vec<[f32; 3]> {
    match mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION) {
        Some(VertexAttributeValues::Float32x3(values)) => values,
        _ => panic!("confetti mesh is missing positions"),
    }
}

fn color_buf(mesh: &mut Mesh) -> &mut Vec<[f32; 4]> {
    match mesh.attribute_mut(Mesh::ATTRIBUTE_COLOR) {
        Some(VertexAttributeValues::Float32x4(values)) => values,
        _ => panic!("confetti mesh is missing colors"),
    }
}

fn index_buf(mesh: &mut Mesh) -> &mut Vec<u32> {
    match mesh.indices_mut() {
        Some(Indices::U32(values)) => values,
        _ => panic!("confetti mesh is missing indices"),
    }
}

fn set_confetti_visible(
    visible: bool,
    sim: &mut ParticleSim,
    visibility: &mut Query<&mut Visibility>,
) {
    if sim.visible == visible {
        return;
    }
    let Some(entity) = sim.entity else {
        return;
    };
    let Ok(mut current) = visibility.get_mut(entity) else {
        return;
    };
    *current = if visible {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
    sim.visible = visible;
}

fn cleanup_particles(mut sim: ResMut<ParticleSim>, mut visibility: Query<&mut Visibility>) {
    sim.particles.clear();
    set_confetti_visible(false, &mut sim, &mut visibility);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece(pos: Vec2, vel: Vec2) -> Confetti {
        Confetti {
            pos,
            vel,
            rotation: 0.0,
            rotation_speed: 2.0,
            flip_speed: 3.0,
            half_width: 5.0,
            half_height: 12.0,
            color: [1.0, 0.0, 0.0, 1.0],
        }
    }

    #[test]
    fn step_matches_the_old_sprite_integrator() {
        let mut particle = piece(Vec2::new(0.0, -350.0), Vec2::new(100.0, 1000.0));
        let dt = 0.016;
        step_confetti(&mut particle, dt);

        let mut vel_x = 100.0;
        let mut vel_y = 1000.0;
        vel_x -= vel_x * DRAG_X * dt;
        vel_y -= vel_y * DRAG_Y_UP * dt;
        vel_y -= GRAVITY * dt;
        let pos_y = -350.0 + vel_y * dt;

        assert!((particle.vel.x - vel_x).abs() < 1e-4);
        assert!((particle.vel.y - vel_y).abs() < 1e-4);
        assert!((particle.pos.y - pos_y).abs() < 1e-4);
        assert!((particle.rotation - 2.0 * dt).abs() < 1e-5);
    }

    #[test]
    fn falling_drag_is_stronger_than_rising_drag() {
        let mut rising = piece(Vec2::ZERO, Vec2::new(0.0, 100.0));
        let mut falling = piece(Vec2::ZERO, Vec2::new(0.0, -100.0));
        step_confetti(&mut rising, 0.05);
        step_confetti(&mut falling, 0.05);
        let rising_loss = 100.0 - (rising.vel.y + GRAVITY * 0.05);
        let falling_loss = -100.0 - (falling.vel.y + GRAVITY * 0.05);
        assert!(falling_loss.abs() > rising_loss.abs());
    }

    #[test]
    fn rising_particle_below_the_view_is_kept() {
        let particle = piece(Vec2::new(0.0, -800.0), Vec2::new(0.0, 400.0));
        let view = Rect::from_center_size(Vec2::ZERO, Vec2::new(400.0, 800.0));
        assert!(still_visible(&particle, view));
    }

    #[test]
    fn falling_particle_below_the_view_is_removed() {
        let particle = piece(Vec2::new(0.0, -800.0), Vec2::new(0.0, -50.0));
        let view = Rect::from_center_size(Vec2::ZERO, Vec2::new(400.0, 800.0));
        assert!(!still_visible(&particle, view));
    }

    #[test]
    fn particle_past_the_side_of_the_view_is_removed() {
        let particle = piece(Vec2::new(5_000.0, 0.0), Vec2::new(10.0, 100.0));
        let view = Rect::from_center_size(Vec2::ZERO, Vec2::new(400.0, 800.0));
        assert!(!still_visible(&particle, view));
    }

    #[test]
    fn flat_confetti_quad_is_centered_on_its_position() {
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, Vec::<[f32; 3]>::new());
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, Vec::<[f32; 4]>::new());
        mesh.insert_indices(Indices::U32(Vec::new()));

        let mut particle = piece(Vec2::new(10.0, 20.0), Vec2::ZERO);
        particle.flip_speed = std::f32::consts::FRAC_PI_2;
        particle.half_width = 5.0;
        particle.half_height = 12.0;
        write_confetti_mesh(&mut mesh, &[particle], 1.0);

        let VertexAttributeValues::Float32x3(positions) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION).expect("positions")
        else {
            panic!("expected vec3 positions");
        };
        let expected = [
            [5.0, 8.0, 0.0],
            [15.0, 8.0, 0.0],
            [5.0, 32.0, 0.0],
            [15.0, 32.0, 0.0],
        ];
        for (actual, expected) in positions.iter().zip(expected) {
            for (got, want) in actual.iter().zip(expected) {
                assert!((got - want).abs() < 1e-4, "{got} != {want}");
            }
        }
    }

    #[test]
    fn burst_room_drops_the_oldest_pieces_first() {
        let mut particles = vec![
            piece(Vec2::ZERO, Vec2::ZERO),
            piece(Vec2::X, Vec2::ZERO),
            piece(Vec2::Y, Vec2::ZERO),
        ];
        reserve_burst_room(&mut particles, 3, 4);
        assert_eq!(particles.len(), 1);
        assert_eq!(particles[0].pos, Vec2::Y);
    }
}
