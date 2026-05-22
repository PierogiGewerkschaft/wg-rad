use crate::audio::{AudioData, AudioEngine, play_respin, play_tick};
use crate::config::WheelConfig;
use crate::particles::ParticleEvent;
use crate::player::{Player, PlayerList, Winner};
use crate::state::AppState;
use crate::ui::TOP_PANEL_HEIGHT;
use bevy::prelude::*;
use bevy::render::render_asset::RenderAssetUsages;
use bevy::render::render_resource::PrimitiveTopology;
use bevy::render::view::NoFrustumCulling;
use bevy::sprite::{MaterialMesh2dBundle, Mesh2dHandle};
use rand::Rng;
use std::collections::HashMap;
use std::f32::consts::PI;

pub const WHEEL_RADIUS: f32 = 300.0;
const GAP_ANGLE: f32 = 0.000;
const VISUAL_Y_OFFSET: f32 = -30.0;

pub struct WheelPlugin;

impl Plugin for WheelPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CurrentPlayer>()
            .init_resource::<WheelDebugInfo>()
            .add_systems(OnEnter(AppState::IdleNormal), spawn_wheel)
            .add_systems(OnEnter(AppState::IdleParty), spawn_wheel)
            .add_systems(
                Update,
                (
                    rotate_wheel.run_if(in_state(AppState::SpinningNormal)),
                    (party_pulse, rotate_wheel)
                        .chain()
                        .run_if(in_state(AppState::SpinningParty)),
                    resize_wheel,
                ),
            )
            .add_systems(OnExit(AppState::ResultNormal), cleanup_wheel)
            .add_systems(OnExit(AppState::ResultParty), cleanup_wheel)
            .add_systems(OnEnter(AppState::Menu), cleanup_wheel);
    }
}

#[derive(Component)]
pub struct ResponsiveContainer;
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
    pub last_slice_idx: Option<usize>,
}

#[derive(Component)]
pub struct WheelSlice {
    pub index: usize,
    pub player: Player,
    pub base_angle: f32,
    pub player_total_angle: f32,
    pub current_angle: f32,
    pub start_offset: f32,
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

fn resize_wheel(
    windows: Query<&Window>,
    config: Res<WheelConfig>,
    mut query: Query<&mut Transform, With<ResponsiveContainer>>,
) {
    let window = windows.single();
    let available_height = window.height() - TOP_PANEL_HEIGHT;
    let min_dim = window.width().min(available_height);
    let target_diameter = min_dim * config.wheel_screen_ratio;
    let scale_factor = target_diameter / (WHEEL_RADIUS * 2.0);
    let center_y = -(TOP_PANEL_HEIGHT / 2.0);
    for mut transform in query.iter_mut() {
        transform.scale = Vec3::splat(scale_factor);
        transform.translation.y = center_y;
    }
}

fn spawn_wheel(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
    player_list: Res<PlayerList>,
    state: Res<State<AppState>>,
    mut debug_info: ResMut<WheelDebugInfo>,
    _config: Res<WheelConfig>,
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
    let mut all_slices = Vec::new();
    debug_info.equations.clear();
    let num_players = active_players.len() as f32;
    let max_chunk_prob = (0.15 / num_players.sqrt()).clamp(0.04, 0.12);
    let min_chunk_prob = 0.02;

    for player in &active_players {
        let mut chunks = Vec::new();
        let mut rem = base_prob;

        while rem > 0.0 {
            if rem <= max_chunk_prob * 1.25 {
                if rem > max_chunk_prob {
                    chunks.extend([rem / 2.0, rem / 2.0]);
                } else {
                    chunks.push(rem);
                }
                break;
            }

            let upper_bound = max_chunk_prob.min(rem - min_chunk_prob);
            let safe_upper = upper_bound.max(min_chunk_prob + f32::EPSILON);

            let val = rng.gen_range(min_chunk_prob..safe_upper);
            chunks.push(val);
            rem -= val;
        }

        let chunk_sum: f32 = chunks.iter().sum();
        debug_info
            .equations
            .push((player.name.clone(), chunk_sum, chunks.clone()));

        all_slices.extend(
            chunks
                .into_iter()
                .map(|prob| (player.clone(), prob * std::f32::consts::PI * 2.0)),
        );
    }
    if active_players.len() > 1 {
        let mut rng = rand::thread_rng();
        let mut player_groups: HashMap<String, Vec<_>> = HashMap::new();

        for slice in std::mem::take(&mut all_slices) {
            player_groups
                .entry(slice.0.name.clone())
                .or_default()
                .push(slice);
        }

        let mut positioned_slices: Vec<_> = player_groups
            .into_values()
            .flat_map(|slices| {
                let stride = 1.0 / slices.len() as f32;
                let offset: f32 = rng.gen_range(0.0..stride);

                slices
                    .into_iter()
                    .enumerate()
                    .map(move |(i, slice)| (offset + (i as f32) * stride, slice))
            })
            .collect();

        positioned_slices.sort_by(|a, b| a.0.total_cmp(&b.0));

        all_slices = positioned_slices
            .into_iter()
            .map(|(_, slice)| slice)
            .collect();
    }
    let root = commands
        .spawn((
            ResponsiveContainer,
            SpatialBundle {
                transform: Transform::from_xyz(0.0, VISUAL_Y_OFFSET, 0.0),
                ..default()
            },
        ))
        .id();
    let is_party = *state.get() == AppState::IdleParty;
    let wheel_entity = commands
        .spawn((
            WheelState {
                velocity: 0.0,
                rotation: 0.0,
                is_party_mode: is_party,
                last_slice_idx: None,
            },
            SpatialBundle::default(),
        ))
        .id();
    let mut current_angle = 0.0;
    for (idx, (player, angle)) in all_slices.into_iter().enumerate() {
        let color = *spin_colors.get(&player.name).unwrap();
        let slice_entity = commands
            .spawn((
                WheelSlice {
                    index: idx,
                    player,
                    base_angle: angle,
                    player_total_angle,
                    current_angle: angle,
                    start_offset: current_angle,
                    color,
                },
                MaterialMesh2dBundle {
                    mesh: meshes.add(build_slice_mesh(angle)).into(),
                    material: materials.add(color),
                    transform: Transform::from_rotation(Quat::from_rotation_z(current_angle)),
                    ..default()
                },
                NoFrustumCulling,
            ))
            .id();
        commands.entity(wheel_entity).add_child(slice_entity);
        current_angle += angle;
    }
    let pointer = commands
        .spawn((
            MaterialMesh2dBundle {
                mesh: meshes.add(RegularPolygon::new(20.0, 3)).into(),
                material: materials.add(Color::srgb(1.0, 1.0, 1.0)),
                transform: Transform::from_xyz(0.0, WHEEL_RADIUS + 20.0, 10.0)
                    .with_rotation(Quat::from_rotation_z(PI)),
                ..default()
            },
            WheelPointer,
        ))
        .id();
    commands.entity(root).add_child(wheel_entity);
    commands.entity(root).add_child(pointer);
}

#[derive(Component)]
struct WheelPointer;

fn rotate_wheel(
    time: Res<Time>,
    mut query: Query<(&mut Transform, &mut WheelState)>,
    slice_query: Query<&WheelSlice>,
    state: Res<State<AppState>>,
    mut next_state: ResMut<NextState<AppState>>,
    mut winner: ResMut<Winner>,
    mut current_player: ResMut<CurrentPlayer>,
    mut config: ResMut<WheelConfig>,
    audio_data: Res<AudioData>,
    mut engine: Option<ResMut<AudioEngine>>,
    mut commands: Commands,
    mut respin_events: EventWriter<ParticleEvent>,
) {
    let Ok((mut transform, mut wheel)) = query.get_single_mut() else {
        return;
    };
    if wheel.velocity == 0.0 && transform.rotation == Quat::IDENTITY {
        let mut rng = rand::thread_rng();
        wheel.velocity = rng.gen_range(config.initial_velocity_min..config.initial_velocity_max);
    }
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
    wheel.rotation = (wheel.rotation - delta) % (PI * 2.0);
    if wheel.rotation < 0.0 {
        wheel.rotation += PI * 2.0;
    }
    transform.rotation = Quat::from_rotation_z(wheel.rotation);

    let mut local_ptr = (PI / 2.0 - wheel.rotation) % (PI * 2.0);
    if local_ptr < 0.0 {
        local_ptr += PI * 2.0;
    }

    let mut current_idx = None;
    for slice in slice_query.iter() {
        if local_ptr >= slice.start_offset && local_ptr < slice.start_offset + slice.current_angle {
            current_idx = Some(slice.index);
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
                match *state.get() {
                    AppState::SpinningParty => {
                        respin_events.send(ParticleEvent);
                        next_state.set(AppState::ResultParty)
                    }
                    AppState::SpinningNormal => next_state.set(AppState::ResultNormal),
                    _ => panic!("Weird state in rotate_wheel"),
                }
            }
            break;
        }
    }
    if wheel.last_slice_idx != current_idx {
        if wheel.last_slice_idx.is_some() {
            play_tick(&audio_data, &mut engine, wheel.velocity);
        }
        wheel.last_slice_idx = current_idx;
    }
    if wheel.is_party_mode && wheel.velocity > 0.0 {
        let mut rng = rand::thread_rng();
        let mut chance = config.respin_base_chance_per_sec * time.delta_seconds() as f64;
        if is_dramatic_finish {
            chance *= config.respin_dramatic_chance_multiplier;
        }
        if rng.gen_bool(chance.clamp(0.0, 1.0)) {
            config.respin_base_chance_per_sec /= 2.0;
            wheel.velocity += rng.gen_range(config.respin_boost_min..config.respin_boost_max);
            play_respin(&audio_data, &mut engine);
            respin_events.send(ParticleEvent);
            commands.spawn((
                Text2dBundle {
                    text: Text::from_section(
                        "RESPIN!",
                        TextStyle {
                            font_size: 100.0,
                            color: Color::srgb(1.0, 0.8, 0.1),
                            ..default()
                        },
                    ),
                    transform: Transform::from_xyz(0.0, 0.0, 50.0),
                    ..default()
                },
                crate::ui::FloatingText {
                    timer: Timer::from_seconds(1.5, TimerMode::Once),
                },
            ));
        }
    }
}

fn party_pulse(
    time: Res<Time>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut query: Query<(Entity, &mut WheelSlice, &mut Transform, &Mesh2dHandle)>,
    config: Res<WheelConfig>,
    mut debug_info: ResMut<WheelDebugInfo>,
) {
    let t = time.elapsed_seconds();
    let mut items: Vec<_> = query.iter_mut().collect();
    items.sort_by_key(|(_, s, _, _)| s.index);
    if items.is_empty() {
        return;
    }

    let mut player_sums: HashMap<String, f32> = HashMap::new();
    let mut next_angles = Vec::with_capacity(items.len());
    for (_, slice, _, _) in items.iter() {
        let s = config.pulse_speed;
        let idx_offset = slice.index as f32 * 2.1;
        let wave1 = (t * s + idx_offset).sin();
        let wave2 = (t * s * 2.3 + idx_offset * 1.4).sin() * 0.5;
        let wave3 = (t * s * 5.7 + idx_offset * 0.7).sin() * 0.25;
        let combined_noise = (wave1 + wave2 + wave3) / 1.75;
        let modifier = 1.0 + (config.pulse_amplitude * combined_noise);
        let perturbed = (slice.base_angle * modifier).max(0.01);
        next_angles.push(perturbed);
        *player_sums.entry(slice.player.name.clone()).or_insert(0.0) += perturbed;
    }

    let mut current_offset = 0.0;
    let mut live_chunks: HashMap<String, Vec<f32>> = HashMap::new();

    for (i, item) in items.iter_mut().enumerate() {
        let (_, slice, transform, mesh_handle) = item;
        let sum = player_sums[&slice.player.name];
        let actual = (next_angles[i] / sum) * slice.player_total_angle;
        slice.current_angle = actual;
        slice.start_offset = current_offset;
        transform.rotation = Quat::from_rotation_z(current_offset);
        if let Some(mesh) = meshes.get_mut(&mesh_handle.0) {
            *mesh = build_slice_mesh(actual);
        }
        live_chunks
            .entry(slice.player.name.clone())
            .or_default()
            .push(actual / (PI * 2.0));
        current_offset += actual;
    }

    for (name, total, chunks) in debug_info.equations.iter_mut() {
        if let Some(new_vals) = live_chunks.get(name) {
            *total = new_vals.iter().sum();
            *chunks = new_vals.clone();
        }
    }
}

fn cleanup_wheel(
    mut commands: Commands,
    query: Query<
        Entity,
        Or<(
            With<WheelState>,
            With<WheelPointer>,
            With<ResponsiveContainer>,
        )>,
    >,
) {
    for ent in query.iter() {
        commands.entity(ent).despawn_recursive();
    }
}
