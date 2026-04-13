use crate::player::{PlayerList, Winner};
use crate::state::AppState;
use bevy::prelude::*;
use bevy::render::render_asset::RenderAssetUsages;
use bevy::render::render_resource::PrimitiveTopology;
use bevy::sprite::MaterialMesh2dBundle;
use rand::Rng;
use std::f32::consts::PI;

pub struct WheelPlugin;

impl Plugin for WheelPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CurrentPlayer>()
            .add_systems(OnEnter(AppState::SpinningNormal), spawn_wheel)
            .add_systems(OnEnter(AppState::SpinningParty), spawn_wheel)
            .add_systems(
                Update,
                rotate_wheel.run_if(in_state(AppState::SpinningNormal)),
            )
            .add_systems(
                Update,
                (rotate_wheel, party_pulse)
                    .chain()
                    .run_if(in_state(AppState::SpinningParty)),
            )
            .add_systems(OnExit(AppState::Result), cleanup_wheel);
    }
}

#[derive(Resource, Default)]
pub struct CurrentPlayer(pub String);

#[derive(Component)]
pub struct WheelState {
    pub velocity: f32,
    pub rotation: f32,
    pub is_party_mode: bool,
}

#[derive(Component)]
pub struct WheelSlice {
    pub player_name: String,
    pub base_angle: f32,
    pub current_angle: f32,
    pub start_offset: f32,
    pub phase_offset: f32,
}

// Builds a perfect, gapless pie slice starting exactly at angle 0
fn build_slice_mesh(angle: f32) -> Mesh {
    let radius = 300.0;
    let mut positions = vec![[0.0, 0.0, 0.0]];
    let mut normals = vec![[0.0, 0.0, 1.0]];
    let mut uvs = vec![[0.5, 0.5]];

    // Resolution based on arc size for smooth edges at 120fps
    let resolution = (angle * 30.0).max(3.0) as u32;
    let step = angle / resolution as f32;

    for i in 0..=resolution {
        let a = i as f32 * step;
        positions.push([a.cos() * radius, a.sin() * radius, 0.0]);
        normals.push([0.0, 0.0, 1.0]);
        uvs.push([0.5 + a.cos() * 0.5, 0.5 + a.sin() * 0.5]);
    }

    let mut indices = Vec::new();
    for i in 1..=resolution {
        indices.extend_from_slice(&[0, i, i + 1]);
    }

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_indices(bevy::render::mesh::Indices::U32(indices));
    mesh
}

fn spawn_wheel(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
    player_list: Res<PlayerList>,
    state: Res<State<AppState>>,
) {
    let active_players: Vec<_> = player_list.players.iter().filter(|p| p.is_active).collect();
    if active_players.is_empty() {
        return;
    }

    let mut rng = rand::thread_rng();
    let chunks_per_player = 2; // Keep it clean, not too many slivers
    let base_prob = 1.0 / active_players.len() as f32;

    let mut all_slices = Vec::new();
    for player in &active_players {
        let mut divisions: Vec<f32> = (0..chunks_per_player)
            .map(|_| rng.gen_range(0.1..1.0))
            .collect();
        let sum: f32 = divisions.iter().sum();

        for div in divisions {
            let slice_angle = ((div / sum) * base_prob) * PI * 2.0;
            all_slices.push((player.name.clone(), player.color_seed, slice_angle));
        }
    }

    use rand::seq::SliceRandom;
    all_slices.shuffle(&mut rng);

    let is_party = *state.get() == AppState::SpinningParty;
    let wheel_entity = commands
        .spawn((
            WheelState {
                velocity: rng.gen_range(18.0..28.0),
                rotation: 0.0,
                is_party_mode: is_party,
            },
            SpatialBundle::default(),
        ))
        .id();

    let mut current_angle = 0.0;
    for (name, color_seed, angle) in all_slices {
        // Nice pastel colors to avoid eye strain
        let color = Color::hsl(color_seed * 360.0, 0.7, 0.6);
        let mesh = meshes.add(build_slice_mesh(angle));

        let slice_entity = commands
            .spawn((
                WheelSlice {
                    player_name: name,
                    base_angle: angle,
                    current_angle: angle,
                    start_offset: current_angle,
                    phase_offset: rng.gen_range(0.0..10.0),
                },
                MaterialMesh2dBundle {
                    mesh: mesh.into(),
                    material: materials.add(color),
                    transform: Transform::from_rotation(Quat::from_rotation_z(current_angle)),
                    ..default()
                },
            ))
            .id();

        commands.entity(wheel_entity).add_child(slice_entity);
        current_angle += angle;
    }

    // Static Pointer at the top (PI/2 or 90 degrees)
    commands.spawn((
        MaterialMesh2dBundle {
            mesh: meshes.add(RegularPolygon::new(25.0, 3)).into(),
            material: materials.add(Color::srgb(0.9, 0.1, 0.1)),
            transform: Transform::from_xyz(0.0, 320.0, 10.0)
                .with_rotation(Quat::from_rotation_z(PI)),
            ..default()
        },
        WheelPointer,
    ));
}

#[derive(Component)]
struct WheelPointer;

fn rotate_wheel(
    time: Res<Time>,
    mut query: Query<(&mut Transform, &mut WheelState)>,
    slice_query: Query<&WheelSlice>,
    mut next_state: ResMut<NextState<AppState>>,
    mut winner: ResMut<Winner>,
    mut current_player: ResMut<CurrentPlayer>,
) {
    let Ok((mut transform, mut wheel)) = query.get_single_mut() else {
        return;
    };

    // Constant smooth friction
    wheel.velocity -= 3.5 * time.delta_seconds();
    if wheel.velocity < 0.0 {
        wheel.velocity = 0.0;
    }

    let delta = wheel.velocity * time.delta_seconds();
    wheel.rotation = (wheel.rotation + delta) % (PI * 2.0);
    transform.rotation = Quat::from_rotation_z(wheel.rotation);

    // Exact Mathematical Hit Detection
    // The pointer is visually at PI / 2. Map this into the wheel's local reverse rotation.
    let mut local_ptr = (PI / 2.0 - wheel.rotation) % (PI * 2.0);
    if local_ptr < 0.0 {
        local_ptr += PI * 2.0;
    }

    for slice in slice_query.iter() {
        if local_ptr >= slice.start_offset && local_ptr < slice.start_offset + slice.current_angle {
            current_player.0 = slice.player_name.clone();

            if wheel.velocity <= 0.0 {
                winner.0 = Some(slice.player_name.clone());
                next_state.set(AppState::Result);
            }
            break;
        }
    }

    // Party Mode Respin trigger
    if wheel.is_party_mode && wheel.velocity > 0.0 {
        let mut rng = rand::thread_rng();
        if rng.gen_range(0.0..1.0) < (0.005 * time.delta_seconds()) {
            wheel.velocity += rng.gen_range(10.0..20.0); // SURPRISE RESPIN!
        }
    }
}

fn party_pulse(
    time: Res<Time>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut query: Query<(&mut WheelSlice, &mut Transform, &Handle<Mesh>)>,
) {
    let t = time.elapsed_seconds();
    let mut total_target = 0.0;

    // Pass 1: Calculate target sizes using Sine waves
    let mut targets = Vec::new();
    for (slice, _, _) in query.iter() {
        let modifier = 1.0 + 0.7 * (t * 4.0 + slice.phase_offset).sin();
        let target_angle = slice.base_angle * modifier;
        targets.push(target_angle);
        total_target += target_angle;
    }

    // Pass 2: Normalize sizes to equal exactly 2 PI and update
    let mut current_offset = 0.0;
    for (i, (mut slice, mut transform, mesh_handle)) in query.iter_mut().enumerate() {
        let actual_angle = (targets[i] / total_target) * PI * 2.0;

        slice.current_angle = actual_angle;
        slice.start_offset = current_offset;
        transform.rotation = Quat::from_rotation_z(current_offset);
        current_offset += actual_angle;

        // Mutate the mesh vertices live (Super fast for 120 FPS)
        if let Some(mesh) = meshes.get_mut(mesh_handle) {
            *mesh = build_slice_mesh(actual_angle);
        }
    }
}

fn cleanup_wheel(
    mut commands: Commands,
    query: Query<Entity, With<WheelState>>,
    pointer: Query<Entity, With<WheelPointer>>,
) {
    if let Ok(ent) = query.get_single() {
        commands.entity(ent).despawn_recursive();
    }
    if let Ok(ent) = pointer.get_single() {
        commands.entity(ent).despawn_recursive();
    }
}
