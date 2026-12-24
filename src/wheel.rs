use crate::audio::{AudioData, AudioEngine, play_respin, play_tick};
use crate::config::WheelConfig;
use crate::particles::{ParticleEvent, ParticleUpdateSet};
use crate::player::{
    AllOrNothingOutcome, AllOrNothingPhase, Player, PlayerList, RoundAction, Winner, round_action,
    team_joined_names, team_member_label,
};
use crate::state::AppState;
use crate::ui::{LegendLayout, SpinOverlaySet, TOP_PANEL_HEIGHT};
use bevy::color::{Hsla, LinearRgba};
use bevy::prelude::*;
use bevy::render::mesh::{Indices, VertexAttributeValues};
use bevy::render::render_asset::RenderAssetUsages;
use bevy::render::render_resource::PrimitiveTopology;
use bevy::render::view::NoFrustumCulling;
use bevy::sprite::{ColorMaterial, MaterialMesh2dBundle, Mesh2dHandle};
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
            .init_resource::<WheelLegend>()
            .init_resource::<WheelDebugInfo>()
            .init_resource::<PulseScratch>()
            .add_systems(Startup, spawn_pipeline_warmup)
            .add_systems(Update, despawn_pipeline_warmup)
            .add_systems(OnEnter(AppState::IdleNormal), spawn_wheel)
            .add_systems(OnEnter(AppState::IdleParty), spawn_wheel)
            .add_systems(
                Update,
                (
                    rotate_wheel.run_if(in_state(AppState::SpinningNormal)),
                    (party_pulse, rotate_wheel)
                        .chain()
                        .run_if(in_state(AppState::SpinningParty)),
                    resize_wheel.after(SpinOverlaySet),
                )
                    .before(ParticleUpdateSet),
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WheelLegendEntry {
    pub label: String,
    pub color: [u8; 3],
    pub is_team: bool,
}

#[derive(Resource, Default, Clone, Debug)]
pub struct WheelLegend {
    pub entries: Vec<WheelLegendEntry>,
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
    /// Halves after every respin. Lives on the wheel so each new spin starts fresh.
    pub respin_chance_per_sec: f64,
}

#[derive(Clone, Debug)]
pub enum SliceOwner {
    Player(Player),
    TeamMember { display_label: String },
}

impl SliceOwner {
    pub fn display_name(&self) -> &str {
        match self {
            Self::Player(player) => &player.name,
            Self::TeamMember { display_label } => display_label,
        }
    }

    #[cfg(test)]
    pub fn is_team(&self) -> bool {
        matches!(self, Self::TeamMember { .. })
    }
}

pub struct WheelSlice {
    pub index: usize,
    pub group_id: String,
    pub owner: SliceOwner,
    pub base_angle: f32,
    pub player_total_angle: f32,
    pub current_angle: f32,
    pub start_offset: f32,
    pub color: Color,
}

#[derive(Component)]
struct WheelSlices {
    slices: Vec<WheelSlice>,
}

#[derive(Resource, Default)]
struct PulseScratch {
    next_angles: Vec<f32>,
    sums: Vec<f32>,
}

fn color_to_rgb_u8(color: Color) -> [u8; 3] {
    let srgba = color.to_srgba();
    [
        (srgba.red * 255.0) as u8,
        (srgba.green * 255.0) as u8,
        (srgba.blue * 255.0) as u8,
    ]
}

fn slice_tessellation(angle: f32) -> (u32, f32, f32) {
    let start_angle = GAP_ANGLE / 2.0;
    let end_angle = angle - (GAP_ANGLE / 2.0);
    let effective_angle = (end_angle - start_angle).max(0.001);
    let resolution = (effective_angle * 30.0).max(3.0) as u32;
    let step = effective_angle / resolution as f32;
    (resolution, start_angle, step)
}

fn slice_vertex_count(angle: f32) -> usize {
    slice_tessellation(angle).0 as usize + 2
}

fn slice_index_count(angle: f32) -> usize {
    slice_tessellation(angle).0 as usize * 3
}

fn perturbed_angle(base_angle: f32, index: usize, t: f32, speed: f32, amplitude: f32) -> f32 {
    let idx_offset = index as f32 * 2.1;
    let wave1 = (t * speed + idx_offset).sin();
    let wave2 = (t * speed * 2.3 + idx_offset * 1.4).sin() * 0.5;
    let wave3 = (t * speed * 5.7 + idx_offset * 0.7).sin() * 0.25;
    let combined_noise = (wave1 + wave2 + wave3) / 1.75;
    let modifier = 1.0 + (amplitude * combined_noise);
    (base_angle * modifier).max(0.01)
}

fn new_wheel_mesh(slices: &[WheelSlice]) -> Mesh {
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, Vec::<[f32; 3]>::new());
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, Vec::<[f32; 4]>::new());
    mesh.insert_indices(Indices::U32(Vec::new()));
    write_wheel_mesh(&mut mesh, slices);
    mesh
}

fn write_wheel_mesh(mesh: &mut Mesh, slices: &[WheelSlice]) {
    let vert_count: usize = slices
        .iter()
        .map(|slice| slice_vertex_count(slice.current_angle))
        .sum();
    let index_count: usize = slices
        .iter()
        .map(|slice| slice_index_count(slice.current_angle))
        .sum();

    {
        let positions = match mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION) {
            Some(VertexAttributeValues::Float32x3(values)) => values,
            _ => panic!("wheel mesh is missing positions"),
        };
        if positions.len() != vert_count {
            positions.resize(vert_count, [0.0; 3]);
        }
        let mut cursor = 0;
        for slice in slices {
            cursor = write_slice_positions(positions, cursor, slice);
        }
        debug_assert_eq!(cursor, vert_count);
    }

    {
        let colors = match mesh.attribute_mut(Mesh::ATTRIBUTE_COLOR) {
            Some(VertexAttributeValues::Float32x4(values)) => values,
            _ => panic!("wheel mesh is missing colors"),
        };
        if colors.len() != vert_count {
            colors.resize(vert_count, [0.0; 4]);
        }
        let mut cursor = 0;
        for slice in slices {
            let linear = LinearRgba::from(slice.color);
            let rgba = [linear.red, linear.green, linear.blue, linear.alpha];
            let count = slice_vertex_count(slice.current_angle);
            for slot in &mut colors[cursor..cursor + count] {
                *slot = rgba;
            }
            cursor += count;
        }
        debug_assert_eq!(cursor, vert_count);
    }

    {
        let indices = match mesh.indices_mut() {
            Some(Indices::U32(values)) => values,
            _ => panic!("wheel mesh is missing indices"),
        };
        if indices.len() != index_count {
            indices.resize(index_count, 0);
        }
        let mut index_cursor = 0;
        let mut vertex_base = 0u32;
        for slice in slices {
            let resolution = slice_tessellation(slice.current_angle).0;
            for i in 1..=resolution {
                indices[index_cursor] = vertex_base;
                indices[index_cursor + 1] = vertex_base + i;
                indices[index_cursor + 2] = vertex_base + i + 1;
                index_cursor += 3;
            }
            vertex_base += resolution + 2;
        }
        debug_assert_eq!(index_cursor, index_count);
    }
}

fn write_slice_positions(
    positions: &mut [[f32; 3]],
    mut cursor: usize,
    slice: &WheelSlice,
) -> usize {
    let (resolution, start_angle, step) = slice_tessellation(slice.current_angle);
    positions[cursor] = [0.0, 0.0, 0.0];
    cursor += 1;
    for i in 0..=resolution {
        let a = slice.start_offset + start_angle + (i as f32 * step);
        positions[cursor] = [a.cos() * WHEEL_RADIUS, a.sin() * WHEEL_RADIUS, 0.0];
        cursor += 1;
    }
    cursor
}

/// Frames the warm-up entities stay on screen; pipelines are created when first queued.
const WARMUP_FRAMES: u32 = 5;

#[derive(Component)]
struct PipelineWarmup {
    frames_left: u32,
}

fn respin_text(color: Color) -> Text {
    Text::from_section(
        "RESPIN!",
        TextStyle {
            font_size: 100.0,
            color,
            ..default()
        },
    )
}

fn pointer_mesh() -> Mesh {
    RegularPolygon::new(20.0, 3).into()
}

/// Draws one invisible copy of every 2D thing the wheel screens use, during load.
///
/// WebGL compiles a render pipeline the first frame something needs it, and on Android
/// that stalls for a long time. Without this the wheel and pointer pipelines compiled when
/// the wheel appeared, and the sprite pipeline (plus the "RESPIN!" glyphs) on the first respin.
fn spawn_pipeline_warmup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
) {
    let invisible = Color::NONE;
    let warm_slice = WheelSlice {
        index: 0,
        group_id: String::new(),
        owner: SliceOwner::Player(Player {
            name: String::new(),
            is_active: true,
        }),
        base_angle: 0.5,
        player_total_angle: 0.5,
        current_angle: 0.5,
        start_offset: 0.0,
        color: invisible,
    };
    let material = materials.add(ColorMaterial::from(Color::WHITE.with_alpha(0.0)));
    commands.spawn((
        MaterialMesh2dBundle {
            mesh: meshes.add(new_wheel_mesh(&[warm_slice])).into(),
            material: material.clone(),
            ..default()
        },
        PipelineWarmup {
            frames_left: WARMUP_FRAMES,
        },
    ));
    commands.spawn((
        MaterialMesh2dBundle {
            mesh: meshes.add(pointer_mesh()).into(),
            material,
            ..default()
        },
        PipelineWarmup {
            frames_left: WARMUP_FRAMES,
        },
    ));
    commands.spawn((
        Text2dBundle {
            text: respin_text(invisible),
            ..default()
        },
        PipelineWarmup {
            frames_left: WARMUP_FRAMES,
        },
    ));
}

fn despawn_pipeline_warmup(
    mut commands: Commands,
    mut query: Query<(Entity, &mut PipelineWarmup)>,
) {
    // Despawning drops the only strong handles, so the mesh and material assets go too.
    for (entity, mut warmup) in &mut query {
        if warmup.frames_left > 0 {
            warmup.frames_left -= 1;
            continue;
        }
        commands.entity(entity).despawn();
    }
}

fn wheel_viewport_transform(
    window_width: f32,
    window_height: f32,
    top_height: f32,
    bottom_height: f32,
    wheel_screen_ratio: f32,
) -> (f32, f32) {
    let available_height = (window_height - top_height - bottom_height).max(1.0);
    let min_dim = window_width.min(available_height);
    let target_diameter = min_dim * wheel_screen_ratio;
    let scale_factor = target_diameter / (WHEEL_RADIUS * 2.0);
    let center_y = (bottom_height - top_height) / 2.0;
    (scale_factor, center_y)
}

fn resize_wheel(
    windows: Query<&Window>,
    config: Res<WheelConfig>,
    legend_layout: Res<LegendLayout>,
    mut query: Query<&mut Transform, With<ResponsiveContainer>>,
) {
    let window = windows.single();
    let (scale_factor, center_y) = wheel_viewport_transform(
        window.width(),
        window.height(),
        TOP_PANEL_HEIGHT,
        legend_layout.bottom_height,
        config.wheel_screen_ratio,
    );
    let new_scale = Vec3::splat(scale_factor);
    for mut transform in query.iter_mut() {
        if transform.scale != new_scale {
            transform.scale = new_scale;
        }
        if transform.translation.y != center_y {
            transform.translation.y = center_y;
        }
    }
}

fn split_prob_into_chunks(
    total_prob: f32,
    min_chunk_prob: f32,
    max_chunk_prob: f32,
    rng: &mut impl Rng,
) -> Vec<f32> {
    let mut chunks = Vec::new();
    let mut rem = total_prob;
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
    chunks
}

fn split_prob_into_exact_count(total_prob: f32, count: usize, rng: &mut impl Rng) -> Vec<f32> {
    if count == 0 {
        return Vec::new();
    }
    let weights: Vec<f32> = (0..count).map(|_| rng.gen_range(0.65..1.35)).collect();
    let sum: f32 = weights.iter().sum();
    weights
        .into_iter()
        .map(|w| total_prob * (w / sum))
        .collect()
}

struct AllOrNothingWheelLayout {
    slices: Vec<WheelSlice>,
    equations: Vec<(String, f32, Vec<f32>)>,
    legend: Vec<WheelLegendEntry>,
}

fn build_player_legend(
    players: &[Player],
    colors: &HashMap<String, Color>,
) -> Vec<WheelLegendEntry> {
    players
        .iter()
        .filter_map(|player| {
            colors.get(&player.name).map(|color| WheelLegendEntry {
                label: player.name.clone(),
                color: color_to_rgb_u8(*color),
                is_team: false,
            })
        })
        .collect()
}

fn build_all_or_nothing_slices(
    original_winner: &Player,
    teammates: &[Player],
    team_color_u8: [u8; 3],
    remaining_players: &[Player],
    rng: &mut impl Rng,
) -> AllOrNothingWheelLayout {
    use rand::seq::SliceRandom;

    let team_color = Color::srgb_u8(team_color_u8[0], team_color_u8[1], team_color_u8[2]);
    let team_hue = Hsla::from(team_color).hue;

    // Keep remaining players at least 45 degrees away from the team hue for clear visual contrast.
    let available_arc = 270.0;
    let hue_step = available_arc / remaining_players.len() as f32;
    let mut rem_hues: Vec<f32> = (0..remaining_players.len())
        .map(|i| (team_hue + 45.0 + (i as f32 + 0.5) * hue_step) % 360.0)
        .collect();
    rem_hues.shuffle(rng);

    let mut rem_colors = HashMap::new();
    for (i, player) in remaining_players.iter().enumerate() {
        rem_colors.insert(player.name.clone(), Color::hsl(rem_hues[i], 0.82, 0.56));
    }

    let team_members: Vec<Player> = std::iter::once(original_winner.clone())
        .chain(teammates.iter().cloned())
        .collect();
    let team_member_labels: Vec<String> = team_members
        .iter()
        .map(|member| team_member_label(member, original_winner))
        .collect();

    let rem_prob = 0.5 / remaining_players.len() as f32;
    let rem_total_angle = rem_prob * PI * 2.0;
    let team_member_prob = 0.5 / team_members.len() as f32;
    let team_member_total_angle = team_member_prob * PI * 2.0;

    let entry_count = (remaining_players.len() + team_members.len()) as f32;
    let max_chunk_prob = (0.15 / entry_count.sqrt()).clamp(0.04, 0.12);
    let min_chunk_prob = 0.02;

    let mut equations = Vec::new();
    let mut positioned_rem = Vec::new();
    let mut rem_chunk_counts = Vec::with_capacity(remaining_players.len());

    for player in remaining_players {
        let chunks = split_prob_into_chunks(rem_prob, min_chunk_prob, max_chunk_prob, rng);
        rem_chunk_counts.push(chunks.len());
        let chunk_sum: f32 = chunks.iter().sum();
        equations.push((player.name.clone(), chunk_sum, chunks.clone()));

        let stride = 1.0 / chunks.len() as f32;
        let offset: f32 = rng.gen_range(0.0..stride);
        let color = *rem_colors.get(&player.name).unwrap();
        for (i, prob) in chunks.into_iter().enumerate() {
            positioned_rem.push((
                offset + (i as f32) * stride,
                player.clone(),
                prob * PI * 2.0,
                color,
            ));
        }
    }
    positioned_rem.sort_by(|a, b| a.0.total_cmp(&b.0));

    // Give each team member matching chunk counts so total team chunks equal total remaining
    // chunks, then strictly alternate so no two team-colored slices touch.
    let mut positioned_team = Vec::with_capacity(positioned_rem.len());
    let mut team_equations = Vec::with_capacity(team_members.len());
    let mut remaining_team_chunks = positioned_rem.len();
    for (idx, (member, label)) in team_members
        .iter()
        .zip(team_member_labels.iter())
        .enumerate()
    {
        let count = if idx + 1 == team_members.len() {
            remaining_team_chunks.max(1)
        } else {
            let desired = rem_chunk_counts.get(idx).copied().unwrap_or(1).max(1);
            let min_needed_for_rest = team_members.len() - idx - 1;
            let capped = desired.min(
                remaining_team_chunks
                    .saturating_sub(min_needed_for_rest)
                    .max(1),
            );
            remaining_team_chunks = remaining_team_chunks.saturating_sub(capped);
            capped
        };
        let chunks = split_prob_into_exact_count(team_member_prob, count, rng);
        let chunk_sum: f32 = chunks.iter().sum();
        team_equations.push((label.clone(), chunk_sum, chunks.clone()));

        let stride = 1.0 / chunks.len() as f32;
        let offset: f32 = rng.gen_range(0.0..stride);
        for (i, prob) in chunks.into_iter().enumerate() {
            positioned_team.push((
                offset + (i as f32) * stride,
                member.name.clone(),
                label.clone(),
                prob * PI * 2.0,
            ));
        }
    }
    positioned_team.sort_by(|a, b| a.0.total_cmp(&b.0));
    team_equations.extend(equations);
    let equations = team_equations;

    let mut slices = Vec::with_capacity(positioned_rem.len() * 2);
    let mut current_offset = 0.0;
    let mut idx = 0;

    for ((_, member_id, member_label, team_angle), (_, player, rem_angle, rem_color)) in
        positioned_team.into_iter().zip(positioned_rem)
    {
        slices.push(WheelSlice {
            index: idx,
            group_id: member_id,
            owner: SliceOwner::TeamMember {
                display_label: member_label,
            },
            base_angle: team_angle,
            player_total_angle: team_member_total_angle,
            current_angle: team_angle,
            start_offset: current_offset,
            color: team_color,
        });
        current_offset += team_angle;
        idx += 1;

        slices.push(WheelSlice {
            index: idx,
            group_id: player.name.clone(),
            owner: SliceOwner::Player(player),
            base_angle: rem_angle,
            player_total_angle: rem_total_angle,
            current_angle: rem_angle,
            start_offset: current_offset,
            color: rem_color,
        });
        current_offset += rem_angle;
        idx += 1;
    }

    let mut legend = Vec::with_capacity(1 + remaining_players.len());
    legend.push(WheelLegendEntry {
        label: team_joined_names(original_winner, teammates),
        color: team_color_u8,
        is_team: true,
    });
    legend.extend(build_player_legend(remaining_players, &rem_colors));

    AllOrNothingWheelLayout {
        slices,
        equations,
        legend,
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_wheel(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
    player_list: Res<PlayerList>,
    aon_phase: Res<AllOrNothingPhase>,
    state: Res<State<AppState>>,
    mut next_state: ResMut<NextState<AppState>>,
    mut winner: ResMut<Winner>,
    mut current_player: ResMut<CurrentPlayer>,
    mut wheel_legend: ResMut<WheelLegend>,
    mut burst: EventWriter<ParticleEvent>,
    mut debug_info: ResMut<WheelDebugInfo>,
    config: Res<WheelConfig>,
) {
    let active_players: Vec<_> = player_list
        .players
        .iter()
        .filter(|p| p.is_active)
        .cloned()
        .collect();
    if round_action(active_players.len()) == RoundAction::Menu {
        wheel_legend.entries.clear();
        next_state.set(AppState::Menu);
        return;
    }
    current_player.name.clear();

    let mut rng = rand::thread_rng();
    debug_info.equations.clear();

    let (slices, legend_entries, sole_winner) = match &*aon_phase {
        AllOrNothingPhase::ActiveSpin {
            original_winner,
            teammates,
            team_color,
        } => {
            let remaining_players: Vec<_> = active_players
                .iter()
                .filter(|p| p.name != original_winner.name)
                .cloned()
                .collect();
            if remaining_players.is_empty() {
                wheel_legend.entries.clear();
                next_state.set(AppState::Menu);
                return;
            }
            let layout = build_all_or_nothing_slices(
                original_winner,
                teammates,
                *team_color,
                &remaining_players,
                &mut rng,
            );
            debug_info.equations = layout.equations;
            (layout.slices, layout.legend, None)
        }
        _ => {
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
            let legend = build_player_legend(&active_players, &spin_colors);
            let base_prob = 1.0 / active_players.len() as f32;
            let player_total_angle = base_prob * PI * 2.0;
            let mut all_slices = Vec::new();
            let num_players = active_players.len() as f32;
            let max_chunk_prob = (0.15 / num_players.sqrt()).clamp(0.04, 0.12);
            let min_chunk_prob = 0.02;

            for player in &active_players {
                let chunks =
                    split_prob_into_chunks(base_prob, min_chunk_prob, max_chunk_prob, &mut rng);
                let chunk_sum: f32 = chunks.iter().sum();
                debug_info
                    .equations
                    .push((player.name.clone(), chunk_sum, chunks.clone()));

                all_slices.extend(
                    chunks
                        .into_iter()
                        .map(|prob| (player.clone(), prob * PI * 2.0)),
                );
            }
            if active_players.len() > 1 {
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

            let mut slices = Vec::with_capacity(all_slices.len());
            let mut current_angle = 0.0;
            for (idx, (player, angle)) in all_slices.into_iter().enumerate() {
                let color = *spin_colors.get(&player.name).unwrap();
                slices.push(WheelSlice {
                    index: idx,
                    group_id: player.name.clone(),
                    owner: SliceOwner::Player(player),
                    base_angle: angle,
                    player_total_angle,
                    current_angle: angle,
                    start_offset: current_angle,
                    color,
                });
                current_angle += angle;
            }
            let sole_winner = if round_action(active_players.len()) == RoundAction::Award {
                let player = active_players[0].clone();
                let color = slices
                    .first()
                    .map(|slice| slice.color)
                    .unwrap_or_else(|| *spin_colors.get(&player.name).unwrap());
                Some((player, color_to_rgb_u8(color)))
            } else {
                None
            };
            (slices, legend, sole_winner)
        }
    };
    wheel_legend.entries = legend_entries;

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
    // One mesh, one draw. Slice colors are vertex colors; spin is the entity rotation.
    let wheel_mesh = new_wheel_mesh(&slices);
    let wheel_entity = commands
        .spawn((
            WheelState {
                velocity: 0.0,
                rotation: 0.0,
                is_party_mode: is_party,
                last_slice_idx: None,
                respin_chance_per_sec: config.respin_base_chance_per_sec,
            },
            WheelSlices { slices },
            MaterialMesh2dBundle {
                mesh: meshes.add(wheel_mesh).into(),
                material: materials.add(ColorMaterial::from(Color::WHITE)),
                ..default()
            },
            NoFrustumCulling,
        ))
        .id();
    let pointer = commands
        .spawn((
            MaterialMesh2dBundle {
                mesh: meshes.add(pointer_mesh()).into(),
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
    if let Some((player, spin_color)) = sole_winner {
        winner.player = Some(player);
        winner.spin_color = spin_color;
        if is_party {
            burst.send(ParticleEvent);
        }
        next_state.set(if is_party {
            AppState::ResultParty
        } else {
            AppState::ResultNormal
        });
    }
}

#[derive(Component)]
struct WheelPointer;

/// The slice under `angle`. Falls back to the last slice, because the summed slice angles can
/// end a rounding error short of a full turn, and a wheel stopping there would never finish.
fn slice_at(slices: &[WheelSlice], angle: f32) -> Option<&WheelSlice> {
    slices
        .iter()
        .find(|slice| {
            angle >= slice.start_offset && angle < slice.start_offset + slice.current_angle
        })
        .or_else(|| slices.last())
}

#[allow(clippy::too_many_arguments)]
fn rotate_wheel(
    time: Res<Time>,
    mut query: Query<(&mut Transform, &mut WheelState, &WheelSlices)>,
    state: Res<State<AppState>>,
    mut next_state: ResMut<NextState<AppState>>,
    mut winner: ResMut<Winner>,
    mut aon_phase: ResMut<AllOrNothingPhase>,
    mut current_player: ResMut<CurrentPlayer>,
    config: Res<WheelConfig>,
    audio_data: Res<AudioData>,
    mut engine: Option<ResMut<AudioEngine>>,
    mut commands: Commands,
    mut respin_events: EventWriter<ParticleEvent>,
) {
    let Ok((mut transform, mut wheel, wheel_slices)) = query.get_single_mut() else {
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
    if let Some(slice) = slice_at(&wheel_slices.slices, local_ptr) {
        current_idx = Some(slice.index);
        if wheel.last_slice_idx != current_idx {
            current_player.name = slice.owner.display_name().to_owned();
            current_player.color = slice.color;
        }
        if wheel.velocity <= 0.0 {
            match aon_phase.clone() {
                AllOrNothingPhase::ActiveSpin {
                    original_winner,
                    teammates,
                    team_color,
                } => match &slice.owner {
                    SliceOwner::TeamMember { display_label } => {
                        winner.player = Some(original_winner.clone());
                        winner.spin_color = team_color;
                        *aon_phase = AllOrNothingPhase::Result {
                            original_winner,
                            teammates,
                            team_color,
                            outcome: AllOrNothingOutcome::TeamSelected {
                                landed_label: display_label.clone(),
                            },
                        };
                    }
                    SliceOwner::Player(player) => {
                        winner.player = Some(player.clone());
                        winner.spin_color = color_to_rgb_u8(slice.color);
                        *aon_phase = AllOrNothingPhase::Result {
                            original_winner,
                            teammates,
                            team_color,
                            outcome: AllOrNothingOutcome::RemainingPlayerSelected(player.clone()),
                        };
                    }
                },
                _ => {
                    if let SliceOwner::Player(player) = &slice.owner {
                        winner.player = Some(player.clone());
                        winner.spin_color = color_to_rgb_u8(slice.color);
                    }
                }
            }
            match *state.get() {
                AppState::SpinningParty => {
                    respin_events.send(ParticleEvent);
                    next_state.set(AppState::ResultParty)
                }
                AppState::SpinningNormal => next_state.set(AppState::ResultNormal),
                _ => panic!("Weird state in rotate_wheel"),
            }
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
        let mut chance = wheel.respin_chance_per_sec * time.delta_seconds() as f64;
        if is_dramatic_finish {
            chance *= config.respin_dramatic_chance_multiplier;
        }
        if rng.gen_bool(chance.clamp(0.0, 1.0)) {
            wheel.respin_chance_per_sec /= 2.0;
            wheel.velocity += rng.gen_range(config.respin_boost_min..config.respin_boost_max);
            play_respin(&audio_data, &mut engine);
            respin_events.send(ParticleEvent);
            commands.spawn((
                Text2dBundle {
                    text: respin_text(Color::srgb(1.0, 0.8, 0.1)),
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

fn apply_pulse_angles(
    slices: &mut [WheelSlice],
    t: f32,
    pulse_speed: f32,
    pulse_amplitude: f32,
    scratch: &mut PulseScratch,
) {
    scratch.next_angles.clear();
    scratch.sums.clear();
    scratch.next_angles.reserve(slices.len());
    scratch.sums.resize(slices.len(), 0.0);

    for slice in slices.iter() {
        scratch.next_angles.push(perturbed_angle(
            slice.base_angle,
            slice.index,
            t,
            pulse_speed,
            pulse_amplitude,
        ));
    }
    for i in 0..slices.len() {
        let mut sum = 0.0;
        for j in 0..slices.len() {
            if slices[j].group_id == slices[i].group_id {
                sum += scratch.next_angles[j];
            }
        }
        scratch.sums[i] = sum;
    }

    let mut current_offset = 0.0;
    for i in 0..slices.len() {
        let actual = (scratch.next_angles[i] / scratch.sums[i]) * slices[i].player_total_angle;
        slices[i].current_angle = actual;
        slices[i].start_offset = current_offset;
        current_offset += actual;
    }
}

fn party_pulse(
    time: Res<Time>,
    config: Res<WheelConfig>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut scratch: ResMut<PulseScratch>,
    mut query: Query<(&mut WheelSlices, &Mesh2dHandle)>,
    mut debug_info: ResMut<WheelDebugInfo>,
) {
    let Ok((mut wheel_slices, mesh_handle)) = query.get_single_mut() else {
        return;
    };
    let mesh_id = mesh_handle.0.clone();
    let slices = &mut wheel_slices.slices;
    if slices.is_empty() {
        return;
    }

    apply_pulse_angles(
        slices,
        time.elapsed_seconds(),
        config.pulse_speed,
        config.pulse_amplitude,
        &mut scratch,
    );

    for (name, total, chunks) in debug_info.equations.iter_mut() {
        chunks.clear();
        for slice in slices.iter() {
            if slice.owner.display_name() == name {
                chunks.push(slice.current_angle / (PI * 2.0));
            }
        }
        *total = chunks.iter().sum();
    }

    if let Some(mesh) = meshes.get_mut(&mesh_id) {
        write_wheel_mesh(mesh, slices);
    }
}

type WheelRenderedFilter = Or<(With<WheelState>, With<WheelPointer>)>;

fn cleanup_wheel(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
    mut wheel_legend: ResMut<WheelLegend>,
    mut legend_layout: ResMut<LegendLayout>,
    rendered: Query<(&Mesh2dHandle, &Handle<ColorMaterial>), WheelRenderedFilter>,
    roots: Query<Entity, With<ResponsiveContainer>>,
) {
    wheel_legend.entries.clear();
    legend_layout.bottom_height = 0.0;
    for (mesh, material) in &rendered {
        meshes.remove(&mesh.0);
        materials.remove(material.id());
    }
    for ent in &roots {
        commands.entity(ent).despawn_recursive();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    fn slice(index: usize, angle: f32, offset: f32, is_team: bool) -> WheelSlice {
        WheelSlice {
            index,
            group_id: if is_team { "Bob".into() } else { "Ada".into() },
            owner: if is_team {
                SliceOwner::TeamMember {
                    display_label: "Bob (Ada)".into(),
                }
            } else {
                SliceOwner::Player(Player {
                    name: "Ada".into(),
                    is_active: true,
                })
            },
            base_angle: angle,
            player_total_angle: angle,
            current_angle: angle,
            start_offset: offset,
            color: Color::WHITE,
        }
    }

    #[test]
    fn pointer_past_the_last_slice_still_lands_on_a_slice() {
        let mut slices: Vec<WheelSlice> = (0..2)
            .map(|index| WheelSlice {
                index,
                group_id: index.to_string(),
                owner: SliceOwner::Player(Player {
                    name: index.to_string(),
                    is_active: true,
                }),
                base_angle: PI,
                player_total_angle: PI,
                current_angle: PI,
                start_offset: index as f32 * PI,
                color: Color::WHITE,
            })
            .collect();
        assert_eq!(slice_at(&slices, 0.0).unwrap().index, 0);
        assert_eq!(slice_at(&slices, PI).unwrap().index, 1);

        slices[1].current_angle -= 0.001;
        assert_eq!(slice_at(&slices, PI * 2.0 - 0.0001).unwrap().index, 1);
        assert!(slice_at(&[], 0.0).is_none());
    }

    #[test]
    fn outer_vertices_sit_on_the_wheel_in_the_slice() {
        let piece = slice(0, PI / 2.0, PI / 2.0, false);
        let mut positions = vec![[0.0; 3]; slice_vertex_count(piece.current_angle)];
        let written = write_slice_positions(&mut positions, 0, &piece);
        assert_eq!(written, positions.len());
        assert_eq!(positions[0], [0.0, 0.0, 0.0]);
        let (resolution, start_angle, step) = slice_tessellation(piece.current_angle);
        for i in 0..=resolution {
            let expected = piece.start_offset + start_angle + i as f32 * step;
            let position = positions[i as usize + 1];
            let radius = (position[0] * position[0] + position[1] * position[1]).sqrt();
            assert!((radius - WHEEL_RADIUS).abs() < 1e-3, "radius {radius}");
            let actual = position[1].atan2(position[0]);
            let mut delta = (actual - expected).abs() % (PI * 2.0);
            if delta > PI {
                delta = PI * 2.0 - delta;
            }
            assert!(delta < 1e-3, "vertex {i} delta {delta}");
        }
    }

    #[test]
    fn wheel_mesh_indices_stay_inside_the_vertex_buffer() {
        let slices = vec![
            slice(0, 1.2, 0.0, true),
            slice(1, 2.0, 1.2, false),
            slice(2, PI * 2.0 - 3.2, 3.2, true),
        ];
        let mesh = new_wheel_mesh(&slices);
        let vert_count = mesh
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .expect("positions")
            .len();
        let Indices::U32(indices) = mesh.indices().expect("indices") else {
            panic!("expected u32 indices");
        };
        assert!(indices.iter().all(|index| (*index as usize) < vert_count));
        assert_eq!(indices.len() % 3, 0);
        assert!(vert_count > slices.len());
    }

    #[test]
    fn perturbed_angle_stays_positive() {
        let angle = perturbed_angle(0.4, 3, 1.25, 1.7, 0.6);
        assert!(angle >= 0.01);
    }

    #[test]
    fn fan_has_one_triangle_per_arc_step() {
        let angle = 1.0;
        let (resolution, _, _) = slice_tessellation(angle);
        assert_eq!(slice_vertex_count(angle), resolution as usize + 2);
        assert_eq!(slice_index_count(angle), resolution as usize * 3);
    }

    #[test]
    fn all_or_nothing_wheel_is_exact_50_50_and_strictly_interleaved() {
        let winner = Player {
            name: "Dorian".into(),
            is_active: true,
        };
        let teammates = vec![
            Player {
                name: "Adrian".into(),
                is_active: false,
            },
            Player {
                name: "Daniel".into(),
                is_active: false,
            },
        ];
        let remaining = vec![
            Player {
                name: "Jonas".into(),
                is_active: true,
            },
            Player {
                name: "Kilian".into(),
                is_active: true,
            },
            Player {
                name: "Tobias".into(),
                is_active: true,
            },
        ];
        let mut rng = StdRng::seed_from_u64(42);
        let AllOrNothingWheelLayout {
            mut slices, legend, ..
        } = build_all_or_nothing_slices(&winner, &teammates, [220, 80, 60], &remaining, &mut rng);

        assert_eq!(legend.len(), 4);
        assert_eq!(
            legend[0],
            WheelLegendEntry {
                label: "Dorian + Adrian + Daniel".into(),
                color: [220, 80, 60],
                is_team: true,
            }
        );
        let legend_rem_names: Vec<&str> = legend[1..].iter().map(|e| e.label.as_str()).collect();
        assert_eq!(legend_rem_names, vec!["Jonas", "Kilian", "Tobias"]);
        assert!(legend[1..].iter().all(|e| !e.is_team));
        for entry in &legend[1..] {
            let slice_color = slices
                .iter()
                .find(|s| s.owner.display_name() == entry.label)
                .map(|s| color_to_rgb_u8(s.color))
                .expect("remaining player slice");
            assert_eq!(entry.color, slice_color);
        }

        let team_labels: Vec<&str> = slices
            .iter()
            .filter(|s| s.owner.is_team())
            .map(|s| s.owner.display_name())
            .collect();
        assert!(team_labels.contains(&"Dorian"));
        assert!(team_labels.contains(&"Adrian (Dorian)"));
        assert!(team_labels.contains(&"Daniel (Dorian)"));

        // Strictly alternating team / non-team slices, including wrap-around.
        for i in 0..slices.len() {
            let next = (i + 1) % slices.len();
            assert_ne!(slices[i].owner.is_team(), slices[next].owner.is_team());
        }

        let team_angle: f32 = slices
            .iter()
            .filter(|s| s.owner.is_team())
            .map(|s| s.current_angle)
            .sum();
        let rem_angle: f32 = slices
            .iter()
            .filter(|s| !s.owner.is_team())
            .map(|s| s.current_angle)
            .sum();
        assert!((team_angle - PI).abs() < 1e-4, "team angle {team_angle}");
        assert!((rem_angle - PI).abs() < 1e-4, "rem angle {rem_angle}");

        // Party pulsing preserves exact 50:50 split.
        let mut scratch = PulseScratch::default();
        apply_pulse_angles(&mut slices, 3.7, 1.7, 0.6, &mut scratch);
        let pulsed_team: f32 = slices
            .iter()
            .filter(|s| s.owner.is_team())
            .map(|s| s.current_angle)
            .sum();
        let pulsed_rem: f32 = slices
            .iter()
            .filter(|s| !s.owner.is_team())
            .map(|s| s.current_angle)
            .sum();
        assert!((pulsed_team - PI).abs() < 1e-4, "pulsed team {pulsed_team}");
        assert!((pulsed_rem - PI).abs() < 1e-4, "pulsed rem {pulsed_rem}");

        // Generated mesh is valid.
        let mesh = new_wheel_mesh(&slices);
        let vert_count = mesh
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .expect("positions")
            .len();
        let Indices::U32(indices) = mesh.indices().expect("indices") else {
            panic!("expected u32 indices");
        };
        assert!(indices.iter().all(|index| (*index as usize) < vert_count));
    }

    #[test]
    fn wheel_viewport_centers_between_top_and_bottom_panels() {
        let (scale_no_bottom, y_no_bottom) =
            wheel_viewport_transform(800.0, 900.0, 100.0, 0.0, 0.95);
        assert!((y_no_bottom - (-50.0)).abs() < 1e-4);

        let (scale_equal, y_equal) = wheel_viewport_transform(800.0, 900.0, 100.0, 100.0, 0.95);
        assert!(y_equal.abs() < 1e-4);
        assert!(scale_equal < scale_no_bottom);
    }
}
