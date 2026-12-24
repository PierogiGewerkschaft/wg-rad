use crate::audio::AudioEngine;
use crate::config::AppConfig;
use crate::fonts::FontAtlas;
use crate::player::{
    AddPlayerError, AllOrNothingOutcome, AllOrNothingPhase, DebugSettings, Player, PlayerList,
    RoundAction, SessionRoster, Winner, can_offer_all_or_nothing, eligible_teammates,
    required_teammate_count, round_action, team_joined_names,
};
use crate::state::AppState;
use crate::wheel::{CurrentPlayer, WheelDebugInfo, WheelLegend, WheelLegendEntry};
use bevy::diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin};
use bevy::prelude::*;
use bevy_egui::egui::Id;
use bevy_egui::{EguiContexts, egui};
use kira::{AudioManager, AudioManagerSettings, DefaultBackend};

pub const TOP_PANEL_HEIGHT: f32 = 100.0;
const LEGEND_FONT_SIZE: f32 = 16.0;
const LEGEND_MARGIN_TOP: f32 = 8.0;
const LEGEND_MARGIN_X: f32 = 12.0;
/// Opaque, and the same color as the page background in index.html (#111115): iOS Safari
/// leaves a strip of page background below the canvas (behind its toolbar), which then reads
/// as part of the legend panel instead of a black gap.
const LEGEND_PANEL_FILL: egui::Color32 = egui::Color32::from_rgb(17, 17, 21);
const VERSION_FONT_SIZE: f32 = 11.0;
const VERSION_BOTTOM_OFFSET: f32 = 3.0;
/// Bottom strip of the legend panel that holds the version label.
const VERSION_STRIP_HEIGHT: f32 = 24.0;

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct SpinOverlaySet;

#[derive(Resource, Default, Debug, Clone, Copy)]
pub struct LegendLayout {
    pub bottom_height: f32,
}

pub struct UiPlugin;

impl Plugin for UiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LegendLayout>()
            .add_systems(Update, render_menu.run_if(in_state(AppState::Menu)))
            .add_systems(
                Update,
                (
                    handle_idle_input.run_if(
                        in_state(AppState::IdleNormal).or_else(in_state(AppState::IdleParty)),
                    ),
                    render_spin_overlay.run_if(
                        in_state(AppState::IdleNormal)
                            .or_else(in_state(AppState::SpinningNormal))
                            .or_else(in_state(AppState::IdleParty))
                            .or_else(in_state(AppState::SpinningParty)),
                    ),
                )
                    .chain()
                    .in_set(SpinOverlaySet),
            )
            .add_systems(
                Update,
                render_result.run_if(in_state(AppState::ResultNormal)),
            )
            .add_systems(
                Update,
                render_result.run_if(in_state(AppState::ResultParty)),
            )
            .add_systems(Update, animate_floating_text)
            .add_systems(Update, render_version_overlay)
            .add_systems(Update, prewarm_glyphs);
    }
}

/// Labels drawn outside the menu, at the sizes they are drawn with.
const FIXED_LABELS: &[(&str, f32)] = &[
    ("TAP to Spin!", 36.0),
    ("🎲 TAP to Spin!", 36.0),
    ("⬅", 32.0),
    ("Winner!", 28.0),
    ("1st Winner", 20.0),
    ("2nd Winner!", 28.0),
    ("🎲 Team Safe!", 22.0),
    ("🎲 Alles oder nichts", 22.0),
    ("🎲 Alles oder nichts", 26.0),
    ("Continue (2nd Winner)", 22.0),
    ("Next Round (Remove Winner)", 22.0),
    ("Next Round", 22.0),
    ("Back to Menu", 22.0),
    ("🎲 Spin", 20.0),
    ("Cancel", 20.0),
    ("✔ 50 : 50", 16.0),
    (" ()", 36.0),
    (" ()", 42.0),
    (" + ", 15.0),
    (" + ", LEGEND_FONT_SIZE),
];
/// Sizes player names are drawn with on the spin overlay and the result window.
const NAME_SIZES: &[f32] = &[15.0, LEGEND_FONT_SIZE, 36.0, 42.0, 56.0];

/// Rasterizes every glyph the spin and result screens need while the menu is up.
///
/// egui adds glyphs to its font atlas on first use, and bevy_egui answers each atlas
/// change by allocating and uploading the whole texture again. Without this, that
/// happened on the frames a new name first passed the pointer and when the result
/// window opened, which is where Android dropped frames.
fn prewarm_glyphs(
    mut contexts: EguiContexts,
    player_list: Res<PlayerList>,
    font_atlas: Res<FontAtlas>,
    mut warmed_for: Local<Option<(u64, u32)>>,
    mut frames: Local<u32>,
) {
    use std::hash::{Hash, Hasher};
    // On native the window (and with it the egui context) only exists after a few frames.
    let Some(ctx) = contexts.try_ctx_mut() else {
        return;
    };
    // New fonts apply from the next egui frame on, and start with an empty atlas.
    if font_atlas.is_changed() {
        *frames = 0;
        *warmed_for = None;
    }
    if *frames < 2 {
        *frames += 1;
        return;
    }
    let mut hasher = std::hash::DefaultHasher::new();
    for player in &player_list.players {
        player.name.hash(&mut hasher);
    }
    let key = (hasher.finish(), ctx.pixels_per_point().to_bits());
    if *warmed_for == Some(key) {
        return;
    }
    *warmed_for = Some(key);

    let window_title_styles: Vec<egui::FontId> =
        ctx.style().text_styles.values().cloned().collect();
    ctx.fonts(|fonts| {
        let warm = |text: &str, font: egui::FontId| {
            let _ = fonts.layout_no_wrap(text.to_owned(), font, egui::Color32::WHITE);
        };
        for (text, size) in FIXED_LABELS {
            warm(text, egui::FontId::proportional(*size));
        }
        for font in window_title_styles {
            warm("Result", font);
        }
        for player in &player_list.players {
            for size in NAME_SIZES {
                warm(&player.name, egui::FontId::proportional(*size));
            }
        }
    });
}

#[derive(Component)]
pub struct FloatingText {
    pub timer: Timer,
}

fn animate_floating_text(
    time: Res<Time>,
    mut commands: Commands,
    mut query: Query<(Entity, &mut Transform, &mut Text, &mut FloatingText)>,
) {
    for (ent, mut tf, mut text, mut ft) in query.iter_mut() {
        ft.timer.tick(time.delta());
        if ft.timer.finished() {
            commands.entity(ent).despawn();
        } else {
            tf.translation.y += 150.0 * time.delta_seconds();
            text.sections[0].style.color = text.sections[0]
                .style
                .color
                .with_alpha(ft.timer.fraction_remaining());
        }
    }
}

fn active_player_count(player_list: &PlayerList) -> usize {
    player_list
        .players
        .iter()
        .filter(|player| player.is_active)
        .count()
}

fn add_player_notice(result: &Result<String, AddPlayerError>, raw_name: &str) -> Option<String> {
    match result {
        Err(AddPlayerError::Duplicate) => {
            Some(format!("{} is already in the list", raw_name.trim()))
        }
        _ => None,
    }
}

fn try_init_audio(commands: &mut Commands, engine: &Option<ResMut<AudioEngine>>) {
    if engine.is_none()
        && let Ok(manager) = AudioManager::<DefaultBackend>::new(AudioManagerSettings::default())
    {
        commands.insert_resource(AudioEngine { manager });
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_idle_input(
    mut contexts: EguiContexts,
    keyboard: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    touches: Res<Touches>,
    state: Res<State<AppState>>,
    player_list: Res<PlayerList>,
    mut next_state: ResMut<NextState<AppState>>,
    mut commands: Commands,
    engine: Option<ResMut<AudioEngine>>,
) {
    // 0 players has no wheel, and 1 player is awarded on entering idle.
    if active_player_count(&player_list) < 2 {
        return;
    }
    if contexts.ctx_mut().wants_pointer_input() || contexts.ctx_mut().is_pointer_over_area() {
        return;
    }
    if keyboard.just_pressed(KeyCode::Space)
        || mouse.just_pressed(MouseButton::Left)
        || touches.any_just_pressed()
    {
        try_init_audio(&mut commands, &engine);
        if *state.get() == AppState::IdleNormal {
            next_state.set(AppState::SpinningNormal);
        }
        if *state.get() == AppState::IdleParty {
            next_state.set(AppState::SpinningParty);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_menu(
    mut contexts: EguiContexts,
    mut next_state: ResMut<NextState<AppState>>,
    mut player_list: ResMut<PlayerList>,
    mut session_roster: ResMut<SessionRoster>,
    mut aon_phase: ResMut<AllOrNothingPhase>,
    mut debug_settings: ResMut<DebugSettings>,
    #[cfg_attr(target_arch = "wasm32", allow(unused_variables, unused_mut))]
    mut new_player_name: Local<String>,
    mut add_notice: Local<Option<String>>,
    mut commands: Commands,
    engine: Option<ResMut<AudioEngine>>,
) {
    let ctx = contexts.ctx_mut();

    let mut visuals = egui::Visuals::dark();
    visuals.window_rounding = egui::Rounding::same(12.0); // Slightly tighter rounding
    visuals.widgets.noninteractive.bg_fill = egui::Color32::from_rgb(25, 25, 28);
    visuals.selection.bg_fill = egui::Color32::from_rgb(90, 130, 240);

    visuals.window_shadow.blur = 16.0; // Reduced shadow spread
    visuals.window_shadow.offset = egui::vec2(0.0, 4.0);

    ctx.set_visuals(visuals);

    let screen_width = ctx.screen_rect().width();
    let screen_height = ctx.screen_rect().height();

    let win_width = if screen_width < 500.0 {
        screen_width * 0.95 // Use even more horizontal space on mobile
    } else {
        400.0
    };

    // Reduced outer window padding to save space
    let window_frame = egui::Frame::window(&ctx.style())
        .inner_margin(egui::Margin::same(12.0))
        .rounding(12.0)
        .fill(egui::Color32::from_rgb(32, 32, 36));

    let mut state_changed = false;

    let max_win_height = screen_height;

    egui::Window::new("Configuration")
        .title_bar(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .collapsible(false)
        .resizable(false)
        .frame(window_frame)
        .min_width(win_width)
        .max_width(win_width)
        .max_height(max_win_height)
        .show(ctx, |ui: &mut egui::Ui| {
            ui.set_max_width(win_width);

            // Tighter Header
            ui.vertical_centered(|ui| {
                ui.heading(
                    egui::RichText::new("WG-Rad")
                        .size(28.0)
                        .strong()
                        .color(egui::Color32::from_rgb(240, 240, 245)),
                );
                ui.add_space(8.0);
            });

            // Tighter Player List Frame
            let list_frame = egui::Frame::none()
                .fill(egui::Color32::from_rgb(20, 20, 24))
                .rounding(8.0)
                .inner_margin(8.0); // Reduced margin

            list_frame.show(ui, |ui| {
                let scroll_height = (screen_height * 0.45).clamp(150.0, 350.0);
                egui::ScrollArea::vertical()
                    .max_height(scroll_height)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let mut to_remove = None;
                        for (i, player) in player_list.players.iter_mut().enumerate() {
                            ui.horizontal(|ui| {
                                // 1. Checkbox on the left
                                if ui
                                    .add(egui::Checkbox::new(&mut player.is_active, ""))
                                    .changed()
                                {
                                    state_changed = true;
                                }

                                let text_color = if player.is_active {
                                    egui::Color32::WHITE
                                } else {
                                    egui::Color32::DARK_GRAY
                                };

                                let mut delete_clicked = false;

                                // 2. Layout from Right-to-Left ensures the delete button hugs the right edge
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let delete_btn = ui.add(
                                            egui::Button::new(
                                                egui::RichText::new("🗑")
                                                    .size(20.0) // Scaled down slightly to fit tighter rows
                                                    .color(egui::Color32::from_rgb(255, 100, 100)),
                                            )
                                            .fill(egui::Color32::TRANSPARENT)
                                            .frame(false),
                                        );
                                        if delete_btn.clicked() {
                                            delete_clicked = true;
                                        }

                                        // 3. Nested Left-to-Right layout fills all remaining middle space
                                        ui.with_layout(
                                            egui::Layout::left_to_right(egui::Align::Center),
                                            |ui| {
                                                let name_label = ui.add_sized(
                                                    ui.available_size(), // Stretches across the gap
                                                    egui::Label::new(
                                                        egui::RichText::new(&player.name)
                                                            .size(20.0)
                                                            .color(text_color),
                                                    )
                                                    .sense(egui::Sense::click()), // Makes the whole stretch tappable
                                                );

                                                if name_label.clicked() {
                                                    player.is_active = !player.is_active;
                                                    state_changed = true;
                                                }
                                            },
                                        );
                                    },
                                );

                                if delete_clicked {
                                    to_remove = Some(i);
                                }
                            });
                            ui.separator(); // Removed the extra manual spacing around separators
                        }
                        if let Some(i) = to_remove {
                            player_list.players.remove(i);
                            state_changed = true;
                        }
                    });
            });

            ui.add_space(12.0);

            // Add Player Input Section
            ui.horizontal(|ui| {
                #[cfg(not(target_arch = "wasm32"))]
                {
                    let edit_res = ui.add_sized(
                        [ui.available_width() - 85.0, 40.0],
                        egui::TextEdit::singleline(&mut *new_player_name)
                            .hint_text("Tap to type name...")
                            .margin(egui::vec2(8.0, 8.0)),
                    );

                    let add_btn = ui.add_sized(
                        [75.0, 40.0],
                        egui::Button::new(egui::RichText::new("Add").size(16.0).strong())
                            .fill(egui::Color32::from_rgb(60, 60, 65))
                            .rounding(6.0),
                    );

                    if add_btn.clicked()
                        || (edit_res.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                    {
                        let result = player_list.add(&new_player_name, true);
                        *add_notice = add_player_notice(&result, &new_player_name);
                        if result.is_ok() {
                            new_player_name.clear();
                            state_changed = true;
                        }
                        edit_res.request_focus();
                    }
                }

                #[cfg(target_arch = "wasm32")]
                {
                    let add_btn = ui.add_sized(
                        [ui.available_width(), 44.0],
                        egui::Button::new(
                            egui::RichText::new("➕ Add New Player").size(20.0).strong(),
                        )
                        .fill(egui::Color32::from_rgb(50, 50, 55))
                        .rounding(6.0),
                    );

                    if add_btn.clicked()
                        && let Some(window) = web_sys::window()
                        && let Ok(Some(name)) = window.prompt_with_message("Enter player name:")
                    {
                        let result = player_list.add(&name, true);
                        *add_notice = add_player_notice(&result, &name);
                        state_changed |= result.is_ok();
                    }
                }
            });
            if let Some(notice) = add_notice.as_ref() {
                ui.add_space(6.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        egui::RichText::new(notice)
                            .size(15.0)
                            .color(egui::Color32::from_rgb(255, 200, 90)),
                    );
                });
            }

            if state_changed {
                player_list.save();
            }

            ui.add_space(12.0);

            // Action Buttons
            ui.vertical_centered(|ui| {
                let can_start = active_player_count(&player_list) > 0;
                ui.add_enabled_ui(can_start, |ui| {
                    let normal_btn = egui::Button::new(
                        egui::RichText::new("🎡 Normal Spin")
                            .size(24.0)
                            .strong()
                            .color(egui::Color32::WHITE),
                    )
                    .fill(egui::Color32::from_rgb(41, 128, 185))
                    .rounding(8.0);

                    if ui
                        .add_sized([ui.available_width() * 0.95, 50.0], normal_btn)
                        .clicked()
                    {
                        try_init_audio(&mut commands, &engine);
                        session_roster.capture_from(&player_list);
                        *aon_phase = AllOrNothingPhase::Inactive;
                        next_state.set(AppState::IdleNormal);
                    }

                    ui.add_space(10.0);

                    let party_btn = egui::Button::new(
                        egui::RichText::new("🎉 Party Mode")
                            .size(24.0)
                            .strong()
                            .color(egui::Color32::WHITE),
                    )
                    .fill(egui::Color32::from_rgb(142, 68, 173))
                    .rounding(8.0);

                    if ui
                        .add_sized([ui.available_width() * 0.95, 50.0], party_btn)
                        .clicked()
                    {
                        try_init_audio(&mut commands, &engine);
                        session_roster.capture_from(&player_list);
                        *aon_phase = AllOrNothingPhase::Inactive;
                        next_state.set(AppState::IdleParty);
                    }
                });

                if !can_start {
                    ui.add_space(8.0);
                    ui.label(
                        egui::RichText::new("Select a player to start")
                            .size(16.0)
                            .color(egui::Color32::LIGHT_GRAY),
                    );
                }

                ui.add_space(12.0);

                ui.visuals_mut().override_text_color = Some(egui::Color32::GRAY);
                ui.checkbox(&mut debug_settings.enabled, "Enable FPS / Debug Overlay");

                #[cfg(target_arch = "wasm32")]
                {
                    ui.add_space(8.0);
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("🔄 Force Update")
                                    .size(14.0)
                                    .color(egui::Color32::GRAY),
                            )
                            .fill(egui::Color32::TRANSPARENT)
                            .frame(false),
                        )
                        .clicked()
                    {
                        let _ = js_sys::eval("window.forceUpdate()");
                    }
                }
            });
        });
}

const LEGEND_SWATCH_RADIUS: f32 = 6.0;
const LEGEND_PILL_PAD_X: f32 = 11.0;
const LEGEND_PILL_PAD_Y: f32 = 6.0;
const LEGEND_SWATCH_GAP: f32 = 8.0;
const LEGEND_PILL_GAP_X: f32 = 8.0;
const LEGEND_PILL_GAP_Y: f32 = 6.0;

fn pack_legend_rows(item_widths: &[f32], max_row_width: f32, gap_x: f32) -> Vec<Vec<usize>> {
    let mut rows: Vec<Vec<usize>> = Vec::new();
    let mut current_row: Vec<usize> = Vec::new();
    let mut current_width = 0.0;

    for (idx, &width) in item_widths.iter().enumerate() {
        let next_width = if current_row.is_empty() {
            width
        } else {
            current_width + gap_x + width
        };
        if !current_row.is_empty() && next_width > max_row_width {
            rows.push(std::mem::take(&mut current_row));
            current_row.push(idx);
            current_width = width;
        } else {
            current_row.push(idx);
            current_width = next_width;
        }
    }
    if !current_row.is_empty() {
        rows.push(current_row);
    }
    rows
}

/// How tall the legend's pill area may grow before it scrolls. On portrait phones the wheel
/// is limited by the screen width, so the height below it is free: the legend may take all of
/// it. It always gets at least a third of the screen (the wheel shrinks for that), but never
/// more than half, so the wheel stays the main thing on screen.
fn legend_max_content_height(screen_width: f32, screen_height: f32) -> f32 {
    let free_below_wheel =
        screen_height - TOP_PANEL_HEIGHT - screen_width - LEGEND_MARGIN_TOP - VERSION_STRIP_HEIGHT;
    free_below_wheel
        .max(screen_height * 0.33)
        .min(screen_height * 0.5)
        .max(64.0)
}

fn render_bottom_legend(ctx: &egui::Context, entries: &[WheelLegendEntry]) -> f32 {
    if entries.is_empty() {
        return 0.0;
    }

    let screen = ctx.screen_rect();
    let max_content_height = legend_max_content_height(screen.width(), screen.height());
    let panel_frame = egui::Frame::none()
        .fill(LEGEND_PANEL_FILL)
        .inner_margin(egui::Margin {
            left: LEGEND_MARGIN_X,
            right: LEGEND_MARGIN_X,
            top: LEGEND_MARGIN_TOP,
            // Only the strip the centered version label needs; no extra gap for the
            // rounded corners, the centered label stays clear of them.
            bottom: VERSION_STRIP_HEIGHT,
        });

    // Lay the pills out before the panel exists: egui sizes a bottom panel from its height in
    // the previous frame and a ScrollArea never grows past that, so the panel must be told
    // its height up front or it stays stuck at whatever it measured first.
    let available_width = (screen.width() - LEGEND_MARGIN_X * 2.0).max(80.0);
    let pill_chrome_width =
        LEGEND_PILL_PAD_X * 2.0 + LEGEND_SWATCH_RADIUS * 2.0 + LEGEND_SWATCH_GAP + 1.0;
    let max_text_width = (available_width - pill_chrome_width).max(40.0);
    let font_id = egui::FontId::proportional(LEGEND_FONT_SIZE);
    let text_color = egui::Color32::from_rgb(235, 235, 242);
    let plus_color = egui::Color32::from_rgb(175, 175, 190);

    let mut pills = Vec::with_capacity(entries.len());
    let mut widths = Vec::with_capacity(entries.len());

    for entry in entries {
        let mut job = egui::text::LayoutJob {
            wrap: egui::text::TextWrapping {
                max_width: max_text_width,
                ..Default::default()
            },
            ..Default::default()
        };
        if entry.is_team {
            let mut parts = entry.label.split(" + ").peekable();
            while let Some(part) = parts.next() {
                job.append(
                    part,
                    0.0,
                    egui::TextFormat::simple(font_id.clone(), text_color),
                );
                if parts.peek().is_some() {
                    job.append(
                        " + ",
                        0.0,
                        egui::TextFormat::simple(font_id.clone(), plus_color),
                    );
                }
            }
        } else {
            job.append(
                &entry.label,
                0.0,
                egui::TextFormat::simple(font_id.clone(), text_color),
            );
        }

        let galley = ctx.fonts(|fonts| fonts.layout_job(job));
        let width = (galley.size().x + pill_chrome_width).min(available_width);
        let height = galley.size().y.max(LEGEND_SWATCH_RADIUS * 2.0) + LEGEND_PILL_PAD_Y * 2.0;
        widths.push(width);
        pills.push((entry, galley, width, height));
    }

    let rows = pack_legend_rows(&widths, available_width, LEGEND_PILL_GAP_X);
    let row_heights: Vec<f32> = rows
        .iter()
        .map(|row| row.iter().map(|&idx| pills[idx].3).fold(0.0_f32, f32::max))
        .collect();
    let content_height = row_heights.iter().sum::<f32>()
        + LEGEND_PILL_GAP_Y * row_heights.len().saturating_sub(1) as f32;
    let shown_content_height = content_height.min(max_content_height);

    let response = egui::TopBottomPanel::bottom("wheel_legend")
        .resizable(false)
        .show_separator_line(false)
        .frame(panel_frame)
        .exact_height(shown_content_height + LEGEND_MARGIN_TOP + VERSION_STRIP_HEIGHT)
        .show(ctx, |ui| {
            egui::ScrollArea::vertical()
                .max_height(shown_content_height)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = LEGEND_PILL_GAP_Y;

                    for (row, row_height) in rows.into_iter().zip(row_heights) {
                        let row_width: f32 = row.iter().map(|&idx| pills[idx].2).sum::<f32>()
                            + LEGEND_PILL_GAP_X * row.len().saturating_sub(1) as f32;

                        let (row_rect, _) = ui.allocate_exact_size(
                            egui::vec2(available_width, row_height),
                            egui::Sense::hover(),
                        );
                        let painter = ui.painter();
                        let mut x =
                            row_rect.left() + ((row_rect.width() - row_width) * 0.5).max(0.0);

                        for idx in row {
                            let (entry, galley, width, height) = &pills[idx];
                            let [r, g, b] = entry.color;
                            let swatch_color = egui::Color32::from_rgb(r, g, b);
                            let y = row_rect.top() + (row_height - *height) * 0.5;
                            let pill_rect = egui::Rect::from_min_size(
                                egui::pos2(x, y),
                                egui::vec2(*width, *height),
                            );

                            let fill = egui::Color32::from_rgba_unmultiplied(30, 30, 36, 235);
                            let border_alpha = if entry.is_team { 165 } else { 115 };
                            let stroke = egui::Stroke::new(
                                1.25_f32,
                                egui::Color32::from_rgba_unmultiplied(r, g, b, border_alpha),
                            );
                            painter.rect(pill_rect, egui::Rounding::same(14.0), fill, stroke);

                            let swatch_center = egui::pos2(
                                pill_rect.left() + LEGEND_PILL_PAD_X + LEGEND_SWATCH_RADIUS,
                                pill_rect.center().y,
                            );
                            painter.circle_filled(
                                swatch_center,
                                LEGEND_SWATCH_RADIUS,
                                swatch_color,
                            );
                            painter.circle_stroke(
                                swatch_center,
                                LEGEND_SWATCH_RADIUS,
                                egui::Stroke::new(1.0_f32, egui::Color32::from_white_alpha(110)),
                            );

                            let text_pos = egui::pos2(
                                pill_rect.left()
                                    + LEGEND_PILL_PAD_X
                                    + LEGEND_SWATCH_RADIUS * 2.0
                                    + LEGEND_SWATCH_GAP,
                                pill_rect.center().y - galley.size().y * 0.5,
                            );
                            painter.galley(text_pos, galley.clone(), text_color);

                            x += *width + LEGEND_PILL_GAP_X;
                        }
                    }
                });
        });

    let panel_rect = response.response.rect;
    ctx.layer_painter(response.response.layer_id).hline(
        panel_rect.x_range(),
        panel_rect.top(),
        egui::Stroke::new(1.0_f32, egui::Color32::from_white_alpha(24)),
    );

    panel_rect.height()
}

#[allow(clippy::too_many_arguments)]
fn render_spin_overlay(
    mut contexts: EguiContexts,
    current_player: Res<CurrentPlayer>,
    wheel_legend: Res<WheelLegend>,
    mut legend_layout: ResMut<LegendLayout>,
    player_list: Res<PlayerList>,
    mut session_roster: ResMut<SessionRoster>,
    mut aon_phase: ResMut<AllOrNothingPhase>,
    state: Res<State<AppState>>,
    mut next_state: ResMut<NextState<AppState>>,
    debug_settings: Res<DebugSettings>,
    debug_info: Res<WheelDebugInfo>,
    diagnostics: Res<DiagnosticsStore>,
) {
    let ctx = contexts.ctx_mut();
    egui::Area::new(Id::new("back_button_area"))
        .anchor(egui::Align2::LEFT_TOP, egui::vec2(15.0, 25.0))
        .show(ctx, |ui| {
            let back_btn = ui.add_sized(
                [80.0, 50.0],
                egui::Button::new(
                    egui::RichText::new("⬅")
                        .size(32.0)
                        .color(egui::Color32::GRAY),
                )
                .fill(egui::Color32::from_black_alpha(150)),
            );

            if back_btn.clicked() {
                *aon_phase = AllOrNothingPhase::Inactive;
                session_roster.clear();
                next_state.set(AppState::Menu);
            }
        });
    egui::TopBottomPanel::top("spin_tracker")
        .exact_height(TOP_PANEL_HEIGHT)
        .frame(egui::Frame::none().fill(egui::Color32::from_black_alpha(220)))
        .show(ctx, |ui: &mut egui::Ui| {
            ui.vertical_centered(|ui: &mut egui::Ui| {
                if *state.get() == AppState::IdleNormal || *state.get() == AppState::IdleParty {
                    match &*aon_phase {
                        AllOrNothingPhase::ActiveSpin { .. } => {
                            ui.add_space(25.0);
                            ui.label(
                                egui::RichText::new("🎲 TAP to Spin!")
                                    .size(36.0)
                                    .strong()
                                    .color(egui::Color32::YELLOW),
                            );
                        }
                        AllOrNothingPhase::PendingSecondWinner { first_winner_name } => {
                            ui.add_space(16.0);
                            ui.label(
                                egui::RichText::new("TAP to Spin!")
                                    .size(34.0)
                                    .strong()
                                    .color(egui::Color32::YELLOW),
                            );
                            ui.label(
                                egui::RichText::new(format!(
                                    "2nd Winner (1st: {first_winner_name})"
                                ))
                                .size(15.0)
                                .color(egui::Color32::LIGHT_GRAY),
                            );
                        }
                        _ => {
                            ui.add_space(25.0);
                            match round_action(active_player_count(&player_list)) {
                                RoundAction::Spin => {
                                    ui.label(
                                        egui::RichText::new("TAP to Spin!")
                                            .size(36.0)
                                            .strong()
                                            .color(egui::Color32::YELLOW),
                                    );
                                }
                                RoundAction::Award => {
                                    if let Some(player) =
                                        player_list.players.iter().find(|player| player.is_active)
                                    {
                                        ui.label(
                                            egui::RichText::new(&player.name)
                                                .size(42.0)
                                                .strong()
                                                .color(egui::Color32::WHITE),
                                        );
                                    }
                                }
                                RoundAction::Menu => {}
                            }
                        }
                    }
                } else {
                    let srgba = current_player.color.to_srgba();
                    let active_color = egui::Color32::from_rgb(
                        (srgba.red * 255.0) as u8,
                        (srgba.green * 255.0) as u8,
                        (srgba.blue * 255.0) as u8,
                    );
                    ui.add_space(25.0);
                    let size = if current_player.name.chars().count() > 16 {
                        36.0
                    } else {
                        42.0
                    };
                    ui.label(
                        egui::RichText::new(&current_player.name)
                            .size(size)
                            .strong()
                            .color(active_color),
                    );
                }
            });
        });

    legend_layout.bottom_height = render_bottom_legend(ctx, &wheel_legend.entries);

    if debug_settings.enabled {
        egui::SidePanel::left("debug_panel")
            .frame(
                egui::Frame::none()
                    .fill(egui::Color32::from_black_alpha(200))
                    .inner_margin(10.0),
            )
            .show(ctx, |ui: &mut egui::Ui| {
                if let Some(fps) = diagnostics.get(&FrameTimeDiagnosticsPlugin::FPS)
                    && let Some(value) = fps.smoothed()
                {
                    ui.label(
                        egui::RichText::new(format!("FPS: {:.1}", value))
                            .color(egui::Color32::GREEN),
                    );
                }
                ui.separator();
                for (name, total, chunks) in &debug_info.equations {
                    let equation_str = chunks
                        .iter()
                        .map(|c| format!("{:.2}%", c * 100.0))
                        .collect::<Vec<_>>()
                        .join(" + ");
                    ui.label(format!(
                        "{} ({:.2}%):\n  = {}",
                        name,
                        total * 100.0,
                        equation_str
                    ));
                }
            });
    }
}

fn next_idle_state(state: AppState) -> AppState {
    match state {
        AppState::ResultParty => AppState::IdleParty,
        _ => AppState::IdleNormal,
    }
}

fn deactivate_player(player_list: &mut PlayerList, name: &str) {
    if let Some(player) = player_list.players.iter_mut().find(|p| p.name == name) {
        player.is_active = false;
    }
}

fn add_teammate_candidate(
    player_list: &mut PlayerList,
    selected_names: &mut Vec<String>,
    required_picks: usize,
    raw_name: &str,
) -> bool {
    let Ok(name) = player_list.add(raw_name, false) else {
        return false;
    };
    player_list.save();
    if selected_names.len() < required_picks {
        selected_names.push(name);
    }
    true
}

fn draw_balance_bar(
    ui: &mut egui::Ui,
    team_count: usize,
    remaining_count: usize,
    team_color: egui::Color32,
) {
    let total = (team_count + remaining_count).max(1) as f32;
    let team_frac = (team_count as f32 / total).clamp(0.0, 1.0);
    let is_even = team_count == remaining_count;

    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(format!("Team: {team_count}"))
                .size(15.0)
                .strong()
                .color(team_color),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                egui::RichText::new(format!("Rest: {remaining_count}"))
                    .size(15.0)
                    .strong()
                    .color(egui::Color32::LIGHT_GRAY),
            );
        });
    });

    let bar_height = 18.0;
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), bar_height),
        egui::Sense::hover(),
    );
    let painter = ui.painter();
    painter.rect_filled(rect, 6.0, egui::Color32::from_rgb(55, 55, 62));

    let fill_width = rect.width() * team_frac;
    let left_rect = egui::Rect::from_min_size(rect.min, egui::vec2(fill_width, rect.height()));
    painter.rect_filled(left_rect, 6.0, team_color);

    // Center 50:50 marker line
    let mid_x = rect.center().x;
    painter.line_segment(
        [
            egui::pos2(mid_x, rect.min.y - 2.0),
            egui::pos2(mid_x, rect.max.y + 2.0),
        ],
        egui::Stroke::new(
            2.0_f32,
            if is_even {
                egui::Color32::from_rgb(80, 220, 120)
            } else {
                egui::Color32::WHITE
            },
        ),
    );

    let team_pct = (team_frac * 100.0).round() as u32;
    let rem_pct = 100u32.saturating_sub(team_pct);
    ui.add_space(4.0);
    ui.vertical_centered(|ui| {
        if is_even {
            ui.label(
                egui::RichText::new("✔ 50 : 50")
                    .size(16.0)
                    .strong()
                    .color(egui::Color32::from_rgb(80, 220, 120)),
            );
        } else {
            ui.label(
                egui::RichText::new(format!("{team_pct}% : {rem_pct}%"))
                    .size(15.0)
                    .color(egui::Color32::from_rgb(255, 200, 90)),
            );
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn render_result(
    mut contexts: EguiContexts,
    mut next_state: ResMut<NextState<AppState>>,
    state: Res<State<AppState>>,
    mut player_list: ResMut<PlayerList>,
    mut session_roster: ResMut<SessionRoster>,
    mut aon_phase: ResMut<AllOrNothingPhase>,
    winner: Res<Winner>,
    mut new_teammate_name: Local<String>,
    mut commands: Commands,
    engine: Option<ResMut<AudioEngine>>,
) {
    let ctx = contexts.ctx_mut();
    let screen_width = ctx.screen_rect().width();
    let screen_height = ctx.screen_rect().height();
    let win_width = if screen_width < 500.0 {
        screen_width * 0.92
    } else {
        400.0
    };

    let window_frame = egui::Frame::window(&ctx.style())
        .inner_margin(egui::Margin::same(16.0))
        .rounding(12.0)
        .fill(egui::Color32::from_rgb(32, 32, 36));

    let current_state = *state.get();
    let next_round_label: &str = match current_state {
        AppState::ResultParty => "Next Round (Remove Winner)",
        _ => "Next Round",
    };

    egui::Window::new("Result")
        .title_bar(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .collapsible(false)
        .resizable(false)
        .frame(window_frame)
        .min_width(win_width)
        .max_width(win_width)
        .max_height(screen_height * 0.92)
        .show(ctx, |ui: &mut egui::Ui| {
            ui.set_max_width(win_width);
            let btn_width = ui.available_width();

            let phase_snapshot = aon_phase.clone();
            match phase_snapshot {
                AllOrNothingPhase::Picking {
                    original_winner,
                    team_color,
                    required_picks,
                    mut selected_names,
                } => {
                    let team_egui_color =
                        egui::Color32::from_rgb(team_color[0], team_color[1], team_color[2]);
                    let remaining_count = required_picks + 1;

                    ui.vertical_centered(|ui| {
                        ui.label(
                            egui::RichText::new("🎲 Alles oder nichts")
                                .size(26.0)
                                .strong()
                                .color(egui::Color32::from_rgb(255, 205, 80)),
                        );
                        ui.add_space(6.0);
                    });

                    draw_balance_bar(
                        ui,
                        1 + selected_names.len(),
                        remaining_count,
                        team_egui_color,
                    );
                    ui.add_space(8.0);

                    let list_frame = egui::Frame::none()
                        .fill(egui::Color32::from_rgb(20, 20, 24))
                        .rounding(8.0)
                        .inner_margin(8.0);

                    let candidates: Vec<String> =
                        eligible_teammates(&player_list.players, &session_roster)
                            .into_iter()
                            .map(|p| p.name.clone())
                            .collect();
                    // Drop selections that no longer exist in candidates.
                    selected_names.retain(|name| candidates.contains(name));
                    let at_limit = selected_names.len() >= required_picks;

                    list_frame.show(ui, |ui| {
                        let scroll_height = (screen_height * 0.34).clamp(120.0, 260.0);
                        egui::ScrollArea::vertical()
                            .max_height(scroll_height)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                if candidates.is_empty() {
                                    ui.vertical_centered(|ui| {
                                        ui.add_space(16.0);
                                        ui.label(
                                            egui::RichText::new("Add players below")
                                                .size(16.0)
                                                .color(egui::Color32::GRAY),
                                        );
                                    });
                                } else {
                                    for name in &candidates {
                                        let is_selected = selected_names.contains(name);
                                        let row_enabled = is_selected || !at_limit;
                                        ui.add_enabled_ui(row_enabled, |ui| {
                                            ui.horizontal(|ui| {
                                                let mut checked = is_selected;
                                                if ui
                                                    .add(egui::Checkbox::new(&mut checked, ""))
                                                    .changed()
                                                {
                                                    if checked {
                                                        if selected_names.len() < required_picks {
                                                            selected_names.push(name.clone());
                                                        }
                                                    } else {
                                                        selected_names.retain(|n| n != name);
                                                    }
                                                }
                                                let text_color = if is_selected {
                                                    egui::Color32::WHITE
                                                } else if row_enabled {
                                                    egui::Color32::LIGHT_GRAY
                                                } else {
                                                    egui::Color32::DARK_GRAY
                                                };
                                                let label = ui.add_sized(
                                                    [ui.available_width(), 28.0],
                                                    egui::Label::new(
                                                        egui::RichText::new(name)
                                                            .size(20.0)
                                                            .color(text_color),
                                                    )
                                                    .sense(egui::Sense::click()),
                                                );
                                                if label.clicked() {
                                                    if is_selected {
                                                        selected_names.retain(|n| n != name);
                                                    } else if selected_names.len() < required_picks
                                                    {
                                                        selected_names.push(name.clone());
                                                    }
                                                }
                                            });
                                        });
                                        ui.separator();
                                    }
                                }
                            });
                    });

                    ui.add_space(10.0);

                    // Inline Add Player (5.2)
                    ui.horizontal(|ui| {
                        #[cfg(not(target_arch = "wasm32"))]
                        {
                            let edit_res = ui.add_sized(
                                [ui.available_width() - 80.0, 38.0],
                                egui::TextEdit::singleline(&mut *new_teammate_name)
                                    .hint_text("Add player...")
                                    .margin(egui::vec2(8.0, 8.0)),
                            );
                            let add_btn = ui.add_sized(
                                [72.0, 38.0],
                                egui::Button::new(egui::RichText::new("Add").size(16.0).strong())
                                    .fill(egui::Color32::from_rgb(60, 60, 65))
                                    .rounding(6.0),
                            );
                            if (add_btn.clicked()
                                || (edit_res.has_focus()
                                    && ui.input(|i| i.key_pressed(egui::Key::Enter))))
                                && add_teammate_candidate(
                                    &mut player_list,
                                    &mut selected_names,
                                    required_picks,
                                    &new_teammate_name,
                                )
                            {
                                new_teammate_name.clear();
                                edit_res.request_focus();
                            }
                        }

                        #[cfg(target_arch = "wasm32")]
                        {
                            let add_btn = ui.add_sized(
                                [ui.available_width(), 40.0],
                                egui::Button::new(
                                    egui::RichText::new("➕ Add New Player").size(18.0).strong(),
                                )
                                .fill(egui::Color32::from_rgb(50, 50, 55))
                                .rounding(6.0),
                            );
                            if add_btn.clicked()
                                && let Some(window) = web_sys::window()
                                && let Ok(Some(name)) =
                                    window.prompt_with_message("Enter player name:")
                            {
                                add_teammate_candidate(
                                    &mut player_list,
                                    &mut selected_names,
                                    required_picks,
                                    &name,
                                );
                            }
                        }
                    });

                    ui.add_space(12.0);

                    let ready = selected_names.len() == required_picks;
                    let mut start_spin = false;
                    let mut cancelled = false;

                    ui.horizontal(|ui| {
                        let gap = 8.0;
                        let spin_w = (ui.available_width() - gap) * 0.62;
                        let cancel_w = ui.available_width() - spin_w - gap;

                        ui.add_enabled_ui(ready, |ui| {
                            let spin_btn = egui::Button::new(
                                egui::RichText::new("🎲 Spin")
                                    .size(20.0)
                                    .strong()
                                    .color(egui::Color32::WHITE),
                            )
                            .fill(egui::Color32::from_rgb(211, 84, 0))
                            .rounding(8.0);
                            if ui.add_sized([spin_w, 46.0], spin_btn).clicked() {
                                start_spin = true;
                            }
                        });

                        let cancel_btn = egui::Button::new(
                            egui::RichText::new("Cancel")
                                .size(20.0)
                                .color(egui::Color32::LIGHT_GRAY),
                        )
                        .fill(egui::Color32::from_rgb(55, 55, 62))
                        .rounding(8.0);
                        if ui.add_sized([cancel_w, 46.0], cancel_btn).clicked() {
                            cancelled = true;
                        }
                    });

                    if start_spin {
                        try_init_audio(&mut commands, &engine);
                        let teammates: Vec<Player> = selected_names
                            .iter()
                            .filter_map(|name| {
                                player_list
                                    .players
                                    .iter()
                                    .find(|p| &p.name == name)
                                    .cloned()
                            })
                            .collect();
                        new_teammate_name.clear();
                        *aon_phase = AllOrNothingPhase::ActiveSpin {
                            original_winner,
                            teammates,
                            team_color,
                        };
                        next_state.set(next_idle_state(current_state));
                    } else if cancelled {
                        new_teammate_name.clear();
                        *aon_phase = AllOrNothingPhase::Inactive;
                    } else {
                        *aon_phase = AllOrNothingPhase::Picking {
                            original_winner,
                            team_color,
                            required_picks,
                            selected_names,
                        };
                    }
                }
                AllOrNothingPhase::Result {
                    original_winner,
                    teammates,
                    team_color: _,
                    outcome,
                } => {
                    let team_label = team_joined_names(&original_winner, &teammates);
                    ui.vertical_centered(|ui| {
                        let color = egui::Color32::from_rgb(
                            winner.spin_color[0],
                            winner.spin_color[1],
                            winner.spin_color[2],
                        );
                        match outcome {
                            AllOrNothingOutcome::RemainingPlayerSelected(selected_player) => {
                                ui.label(
                                    egui::RichText::new("🎲 Team Safe!")
                                        .size(22.0)
                                        .strong()
                                        .color(egui::Color32::from_rgb(80, 220, 120)),
                                );
                                ui.add_space(6.0);
                                ui.label(egui::RichText::new("1st Winner").size(20.0));
                                ui.label(
                                    egui::RichText::new(&selected_player.name)
                                        .size(56.0)
                                        .strong()
                                        .color(color),
                                );
                                ui.label(
                                    egui::RichText::new(format!("{team_label} out"))
                                        .size(15.0)
                                        .color(egui::Color32::LIGHT_GRAY),
                                );
                                ui.add_space(24.0);

                                let continue_btn = egui::Button::new(
                                    egui::RichText::new("Continue (2nd Winner)")
                                        .size(22.0)
                                        .strong()
                                        .color(egui::Color32::WHITE),
                                )
                                .fill(egui::Color32::from_rgb(41, 128, 185))
                                .rounding(8.0);
                                if ui.add_sized([btn_width, 48.0], continue_btn).clicked() {
                                    try_init_audio(&mut commands, &engine);
                                    deactivate_player(&mut player_list, &original_winner.name);
                                    deactivate_player(&mut player_list, &selected_player.name);
                                    player_list.save();
                                    if active_player_count(&player_list) == 0 {
                                        *aon_phase = AllOrNothingPhase::Inactive;
                                        session_roster.clear();
                                        next_state.set(AppState::Menu);
                                    } else {
                                        *aon_phase = AllOrNothingPhase::PendingSecondWinner {
                                            first_winner_name: selected_player.name.clone(),
                                        };
                                        next_state.set(next_idle_state(current_state));
                                    }
                                }
                            }
                            AllOrNothingOutcome::TeamSelected { landed_label } => {
                                ui.label(egui::RichText::new("Winner!").size(28.0));
                                ui.label(
                                    egui::RichText::new(&original_winner.name)
                                        .size(56.0)
                                        .strong()
                                        .color(color),
                                );
                                if landed_label != original_winner.name {
                                    ui.label(
                                        egui::RichText::new(format!("🎲 {landed_label}"))
                                            .size(15.0)
                                            .color(egui::Color32::LIGHT_GRAY),
                                    );
                                }
                                ui.add_space(24.0);

                                let next_btn = egui::Button::new(
                                    egui::RichText::new(next_round_label)
                                        .size(22.0)
                                        .strong()
                                        .color(egui::Color32::WHITE),
                                )
                                .fill(egui::Color32::from_rgb(41, 128, 185))
                                .rounding(8.0);
                                if ui.add_sized([btn_width, 48.0], next_btn).clicked() {
                                    try_init_audio(&mut commands, &engine);
                                    deactivate_player(&mut player_list, &original_winner.name);
                                    player_list.save();
                                    *aon_phase = AllOrNothingPhase::Inactive;
                                    if active_player_count(&player_list) == 0 {
                                        session_roster.clear();
                                        next_state.set(AppState::Menu);
                                    } else {
                                        next_state.set(next_idle_state(current_state));
                                    }
                                }
                            }
                        }

                        ui.add_space(10.0);
                        let menu_btn = egui::Button::new(
                            egui::RichText::new("Back to Menu")
                                .size(22.0)
                                .color(egui::Color32::LIGHT_GRAY),
                        )
                        .fill(egui::Color32::from_rgb(55, 55, 62))
                        .rounding(8.0);
                        if ui.add_sized([btn_width, 46.0], menu_btn).clicked() {
                            try_init_audio(&mut commands, &engine);
                            *aon_phase = AllOrNothingPhase::Inactive;
                            session_roster.clear();
                            next_state.set(AppState::Menu);
                        }
                    });
                }
                AllOrNothingPhase::PendingSecondWinner { first_winner_name } => {
                    ui.vertical_centered(|ui| {
                        if let Some(player) = &winner.player {
                            let color = egui::Color32::from_rgb(
                                winner.spin_color[0],
                                winner.spin_color[1],
                                winner.spin_color[2],
                            );
                            ui.label(egui::RichText::new("2nd Winner!").size(28.0));
                            ui.label(
                                egui::RichText::new(&player.name)
                                    .size(56.0)
                                    .strong()
                                    .color(color),
                            );
                            ui.label(
                                egui::RichText::new(format!("1st: {first_winner_name}"))
                                    .size(15.0)
                                    .color(egui::Color32::LIGHT_GRAY),
                            );
                        }
                        ui.add_space(28.0);

                        let next_btn = egui::Button::new(
                            egui::RichText::new(next_round_label)
                                .size(22.0)
                                .strong()
                                .color(egui::Color32::WHITE),
                        )
                        .fill(egui::Color32::from_rgb(41, 128, 185))
                        .rounding(8.0);
                        if ui.add_sized([btn_width, 48.0], next_btn).clicked() {
                            try_init_audio(&mut commands, &engine);
                            if let Some(w) = &winner.player {
                                deactivate_player(&mut player_list, &w.name);
                                player_list.save();
                            }
                            *aon_phase = AllOrNothingPhase::Inactive;
                            if active_player_count(&player_list) == 0 {
                                session_roster.clear();
                                next_state.set(AppState::Menu);
                            } else {
                                next_state.set(next_idle_state(current_state));
                            }
                        }

                        ui.add_space(10.0);
                        let menu_btn = egui::Button::new(
                            egui::RichText::new("Back to Menu")
                                .size(22.0)
                                .color(egui::Color32::LIGHT_GRAY),
                        )
                        .fill(egui::Color32::from_rgb(55, 55, 62))
                        .rounding(8.0);
                        if ui.add_sized([btn_width, 46.0], menu_btn).clicked() {
                            try_init_audio(&mut commands, &engine);
                            *aon_phase = AllOrNothingPhase::Inactive;
                            session_roster.clear();
                            next_state.set(AppState::Menu);
                        }
                    });
                }
                AllOrNothingPhase::Inactive | AllOrNothingPhase::ActiveSpin { .. } => {
                    let remaining_active = active_player_count(&player_list).saturating_sub(1);
                    ui.vertical_centered(|ui| {
                        if let Some(player) = &winner.player {
                            let color = egui::Color32::from_rgb(
                                winner.spin_color[0],
                                winner.spin_color[1],
                                winner.spin_color[2],
                            );
                            ui.label(egui::RichText::new("Winner!").size(28.0));
                            ui.label(
                                egui::RichText::new(&player.name)
                                    .size(56.0)
                                    .strong()
                                    .color(color),
                            );
                        }
                        ui.add_space(28.0);

                        let next_btn = egui::Button::new(
                            egui::RichText::new(next_round_label)
                                .size(22.0)
                                .strong()
                                .color(egui::Color32::WHITE),
                        )
                        .fill(egui::Color32::from_rgb(41, 128, 185))
                        .rounding(8.0);
                        if ui.add_sized([btn_width, 48.0], next_btn).clicked() {
                            try_init_audio(&mut commands, &engine);
                            if let Some(w) = &winner.player {
                                deactivate_player(&mut player_list, &w.name);
                                player_list.save();
                            }
                            if active_player_count(&player_list) == 0 {
                                session_roster.clear();
                                next_state.set(AppState::Menu);
                            } else {
                                next_state.set(next_idle_state(current_state));
                            }
                        }

                        if can_offer_all_or_nothing(remaining_active)
                            && let Some(player) = &winner.player
                        {
                            ui.add_space(10.0);
                            let aon_btn = egui::Button::new(
                                egui::RichText::new("🎲 Alles oder nichts")
                                    .size(22.0)
                                    .strong()
                                    .color(egui::Color32::WHITE),
                            )
                            .fill(egui::Color32::from_rgb(211, 84, 0))
                            .rounding(8.0);
                            if ui.add_sized([btn_width, 48.0], aon_btn).clicked() {
                                *aon_phase = AllOrNothingPhase::Picking {
                                    original_winner: player.clone(),
                                    team_color: winner.spin_color,
                                    required_picks: required_teammate_count(remaining_active),
                                    selected_names: Vec::new(),
                                };
                            }
                        }

                        ui.add_space(10.0);
                        let menu_btn = egui::Button::new(
                            egui::RichText::new("Back to Menu")
                                .size(22.0)
                                .color(egui::Color32::LIGHT_GRAY),
                        )
                        .fill(egui::Color32::from_rgb(55, 55, 62))
                        .rounding(8.0);
                        if ui.add_sized([btn_width, 46.0], menu_btn).clicked() {
                            try_init_audio(&mut commands, &engine);
                            *aon_phase = AllOrNothingPhase::Inactive;
                            session_roster.clear();
                            next_state.set(AppState::Menu);
                        }
                    });
                }
            }
        });
}
fn render_version_overlay(mut contexts: EguiContexts, app_config: Res<AppConfig>) {
    let ctx = contexts.ctx_mut();

    egui::Area::new(Id::new("version_overlay_area"))
        // Centered, so it stays clear of the rounded display corners and can sit at the very
        // bottom edge. The bottom legend reserves exactly this strip (VERSION_STRIP_HEIGHT).
        .anchor(
            egui::Align2::CENTER_BOTTOM,
            egui::vec2(0.0, -VERSION_BOTTOM_OFFSET),
        )
        .interactable(false)
        .show(ctx, |ui| {
            ui.add(
                egui::Label::new(
                    egui::RichText::new(&app_config.version_text)
                        .size(VERSION_FONT_SIZE)
                        .color(egui::Color32::from_gray(150)),
                )
                .wrap_mode(egui::TextWrapMode::Extend),
            );
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pack_legend_rows_wraps_at_available_width() {
        let rows = pack_legend_rows(&[100.0, 100.0, 100.0, 100.0], 220.0, 8.0);
        assert_eq!(rows, vec![vec![0, 1], vec![2, 3]]);

        let single_row = pack_legend_rows(&[80.0, 90.0, 70.0], 300.0, 8.0);
        assert_eq!(single_row, vec![vec![0, 1, 2]]);

        let oversize = pack_legend_rows(&[260.0, 90.0], 200.0, 8.0);
        assert_eq!(oversize, vec![vec![0], vec![1]]);
    }

    #[test]
    fn legend_uses_height_below_width_limited_wheel() {
        // Tall phone: everything below the square wheel area is available.
        let tall = legend_max_content_height(390.0, 844.0);
        assert_eq!(
            tall,
            844.0 - TOP_PANEL_HEIGHT - 390.0 - LEGEND_MARGIN_TOP - VERSION_STRIP_HEIGHT
        );
        // Landscape / short screens still get a third, never more than half.
        assert_eq!(legend_max_content_height(1000.0, 600.0), 600.0 * 0.33);
        assert_eq!(legend_max_content_height(320.0, 2000.0), 1000.0);
    }
}
