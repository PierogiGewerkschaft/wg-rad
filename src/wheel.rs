use crate::config::WheelConfig;
use crate::player::{Player, PlayerList, Winner};
use crate::state::AppState;
use bevy::prelude::*;
use bevy::render::render_asset::RenderAssetUsages;
use bevy::render::render_resource::PrimitiveTopology;
use bevy::render::view::NoFrustumCulling; // Fixes the invisible pulse bug
use bevy::sprite::MaterialMesh2dBundle;
use rand::Rng;
use std::collections::HashMap;
use std::f32::consts::PI;

const WHEEL_RADIUS: f32 = 300.0;
const GAP_ANGLE: f32 = 0.005;
const VISUAL_Y_OFFSET: f32 = -30.0;

pub struct WheelPlugin;

impl Plugin for WheelPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CurrentPlayer>()
            .init_resource::<WheelDebugInfo>()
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
pub struct CurrentPlayer {
    pub name: String,
    pub color: Color,
}

#[derive(Resource, Default)]
pub struct WheelDebugInfo {
    pub equations: Vec<(String, f32, Vec<f32>)>,
}

#[derive(Component)]
pub struct WheelState {
    pub velocity: f32,
    pub rotation: f32,
    pub is_party_mode: bool,
}

#[derive(Component)]
pub struct WheelSlice {
    pub index: usize,
    pub player: Player,
    pub base_angle: f32,
    pub player_total_angle: f32,
    pub current_angle: f32,
    pub start_offset: f32,
    pub phase_offset: f32,
    pub color: Color,
}

fn build_slice_mesh(angle: f32) -> Mesh {
    let mut positions = vec![[0.0, 0.0, 0.0]];
    let mut normals = vec![[0.0, 0.0, 1.0]];
    let mut uvs = vec![[0.5, 0.5]];

    let start_angle = GAP_ANGLE / 2.0;
    let end_angle = angle - (GAP_ANGLE / 2.0);
    let effective_angle = (end_angle - start_angle).max(0.001);
    let resolution = (effective_angle * 30.0).max(3.0) as u32;
    let step = effective_angle / resolution as f32;

    for i in 0..=resolution {
        let a = start_angle + (i as f32 * step);
        positions.push([a.cos() * WHEEL_RADIUS, a.sin() * WHEEL_RADIUS, 0.0]);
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
    mut debug_info: ResMut<WheelDebugInfo>,
    config: Res<WheelConfig>,
) {
    let active_players: Vec<_> = player_list
        .players
        .iter()
        .filter(|p| p.is_active)
        .cloned()
        .collect();
    if active_players.is_empty() {
        return;
    }

    let mut rng = rand::thread_rng();
    let hue_step = 360.0 / active_players.len() as f32;
    let base_hue = rng.gen_range(0.0..360.0);
    let mut hues: Vec<f32> = (0..active_players.len())
        .map(|i| (base_hue + i as f32 * hue_step) % 360.0)
        .collect();
    use rand::seq::SliceRandom;
    hues.shuffle(&mut rng);

    let mut spin_colors = HashMap::new();
    for (i, player) in active_players.iter().enumerate() {
        spin_colors.insert(player.name.clone(), Color::hsl(hues[i], 0.85, 0.6));
    }

    let base_prob = 1.0 / active_players.len() as f32;
    let player_total_angle = base_prob * PI * 2.0;
    let chunks_per_player = 4;
    let min_chunk = 0.035;

    let mut all_slices = Vec::new();
    debug_info.equations.clear();

    for player in &active_players {
        let mut chunks = Vec::new();
        let mut rem = base_prob;
        for i in 0..(chunks_per_player - 1) {
            let max_alloc = rem - (chunks_per_player - 1 - i) as f32 * min_chunk;
            if max_alloc <= min_chunk {
                break;
            }
            let val = rng.gen_range(min_chunk..max_alloc);
            chunks.push(val);
            rem -= val;
        }
        chunks.push(rem);

        debug_info
            .equations
            .push((player.name.clone(), base_prob, chunks.clone()));
        for chunk_prob in chunks {
            all_slices.push((player.clone(), chunk_prob * PI * 2.0));
        }
    }

    if active_players.len() > 1 {
        let mut attempts = 0;
        loop {
            all_slices.shuffle(&mut rng);
            let mut valid = true;
            for i in 0..all_slices.len() {
                if all_slices[i].0.name == all_slices[(i + 1) % all_slices.len()].0.name {
                    valid = false;
                    break;
                }
            }
            if valid || attempts > 2000 {
                break;
            }
            attempts += 1;
        }
    }

    let is_party = *state.get() == AppState::SpinningParty;
    let wheel_entity = commands
        .spawn((
            WheelState {
                velocity: rng.gen_range(config.initial_velocity_min..config.initial_velocity_max),
                rotation: 0.0,
                is_party_mode: is_party,
            },
            SpatialBundle {
                transform: Transform::from_xyz(0.0, VISUAL_Y_OFFSET, 0.0),
                ..default()
            },
        ))
        .id();

    let mut current_angle = 0.0;
    for (idx, (player, angle)) in all_slices.into_iter().enumerate() {
        let color = *spin_colors.get(&player.name).unwrap();
        let mesh = meshes.add(build_slice_mesh(angle));

        let slice_entity = commands
            .spawn((
                WheelSlice {
                    index: idx,
                    player,
                    base_angle: angle,
                    player_total_angle,
                    current_angle: angle,
                    start_offset: current_angle,
                    phase_offset: rng.gen_range(0.0..10.0),
                    color,
                },
                MaterialMesh2dBundle {
                    mesh: mesh.into(),
                    material: materials.add(color),
                    transform: Transform::from_rotation(Quat::from_rotation_z(current_angle)),
                    ..default()
                },
                NoFrustumCulling, // FIX: Prevents GPU from hiding the mesh when it pulses larger than its original size!
            ))
            .id();

        commands.entity(wheel_entity).add_child(slice_entity);
        current_angle += angle;
    }

    commands.spawn((
        MaterialMesh2dBundle {
            mesh: meshes.add(RegularPolygon::new(20.0, 3)).into(),
            material: materials.add(Color::srgb(1.0, 1.0, 1.0)),
            transform: Transform::from_xyz(0.0, WHEEL_RADIUS + 20.0 + VISUAL_Y_OFFSET, 10.0)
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
    config: Res<WheelConfig>,
) {
    let Ok((mut transform, mut wheel)) = query.get_single_mut() else {
        return;
    };

    let mut current_friction = config.base_friction;
    let mut is_dramatic_finish = false;

    if wheel.is_party_mode && wheel.velocity < config.dramatic_finish_threshold {
        current_friction *= config.dramatic_friction_multiplier;
        is_dramatic_finish = true;
    }

    wheel.velocity -= current_friction * time.delta_seconds();
    if wheel.velocity < 0.0 {
        wheel.velocity = 0.0;
    }

    let delta = wheel.velocity * time.delta_seconds();
    wheel.rotation = (wheel.rotation + delta) % (PI * 2.0);
    transform.rotation = Quat::from_rotation_z(wheel.rotation);

    let mut local_ptr = (PI / 2.0 - wheel.rotation) % (PI * 2.0);
    if local_ptr < 0.0 {
        local_ptr += PI * 2.0;
    }

    for slice in slice_query.iter() {
        if local_ptr >= slice.start_offset && local_ptr < slice.start_offset + slice.current_angle {
            current_player.name = slice.player.name.clone();
            current_player.color = slice.color;

            if wheel.velocity <= 0.0 {
                winner.player = Some(slice.player.clone());
                let srgba = slice.color.to_srgba();
                winner.spin_color = [
                    (srgba.red * 255.0) as u8,
                    (srgba.green * 255.0) as u8,
                    (srgba.blue * 255.0) as u8,
                ];
                next_state.set(AppState::Result);
            }
            break;
        }
    }

    if wheel.is_party_mode && wheel.velocity > 0.0 {
        let mut rng = rand::thread_rng();
        let mut chance = config.respin_base_chance_per_sec * time.delta_seconds() as f64;

        if is_dramatic_finish {
            chance *= config.respin_dramatic_chance_multiplier;
        }

        if rng.gen_bool(chance.clamp(0.0, 1.0)) {
            wheel.velocity += rng.gen_range(config.respin_boost_min..config.respin_boost_max);
        }
    }
}

fn party_pulse(
    time: Res<Time>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut query: Query<(&mut WheelSlice, &mut Transform, &Handle<Mesh>)>,
    config: Res<WheelConfig>,
    mut debug_info: ResMut<WheelDebugInfo>,
) {
    let t = time.elapsed_seconds();

    let mut slices: Vec<_> = query.iter_mut().collect();
    slices.sort_by_key(|(slice, _, _)| slice.index);

    let mut player_perturbed_sums: HashMap<String, f32> = HashMap::new();
    let mut perturbed_sizes = Vec::new();

    for (slice, _, _) in slices.iter() {
        let modifier =
            (config.pulse_amplitude * (t * config.pulse_speed + slice.phase_offset).sin()).exp();
        let perturbed_angle = slice.base_angle * modifier;
        perturbed_sizes.push(perturbed_angle);

        *player_perturbed_sums
            .entry(slice.player.name.clone())
            .or_insert(0.0) += perturbed_angle;
    }

    let mut current_offset = 0.0;
    let mut live_chunks: HashMap<String, Vec<f32>> = HashMap::new();

    for (i, (slice, transform, mesh_handle)) in slices.iter_mut().enumerate() {
        let player_sum = player_perturbed_sums[&slice.player.name];
        let actual_angle = (perturbed_sizes[i] / player_sum) * slice.player_total_angle;

        slice.current_angle = actual_angle;
        slice.start_offset = current_offset;
        transform.rotation = Quat::from_rotation_z(current_offset);
        current_offset += actual_angle;

        if let Some(mesh) = meshes.get_mut(*mesh_handle) {
            *mesh = build_slice_mesh(actual_angle);
        }

        live_chunks
            .entry(slice.player.name.clone())
            .or_default()
            .push(actual_angle / (PI * 2.0));
    }

    // FIX: Safely mutate the Debug UI State every frame so the overlay numbers breathe!
    for (name, _, chunks) in debug_info.equations.iter_mut() {
        if let Some(new_chunks) = live_chunks.get(name) {
            *chunks = new_chunks.clone();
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
