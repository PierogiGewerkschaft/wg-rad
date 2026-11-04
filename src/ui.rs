use crate::audio::AudioEngine;
use crate::config::AppConfig;
use crate::player::{DebugSettings, Player, PlayerList, RoundAction, Winner, round_action};
use crate::state::AppState;
use crate::wheel::{CurrentPlayer, WheelDebugInfo};
use bevy::diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin};
use bevy::prelude::*;
use bevy_egui::egui::Id;
use bevy_egui::{EguiContexts, egui};
#[cfg(target_arch = "wasm32")]
use js_sys;
use kira::{AudioManager, AudioManagerSettings, DefaultBackend};

pub const TOP_PANEL_HEIGHT: f32 = 100.0;

pub struct UiPlugin;

impl Plugin for UiPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, render_menu.run_if(in_state(AppState::Menu)))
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
                    .chain(),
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
    ("⬅", 32.0),
    ("Winner!", 28.0),
    ("Next Round (Remove Winner)", 22.0),
    ("Next Round", 22.0),
    ("Back to Menu", 22.0),
];
/// Sizes player names are drawn with on the spin overlay and the result window.
const NAME_SIZES: &[f32] = &[42.0, 56.0];

/// Rasterizes every glyph the spin and result screens need while the menu is up.
///
/// egui adds glyphs to its font atlas on first use, and bevy_egui answers each atlas
/// change by allocating and uploading the whole texture again. Without this, that
/// happened on the frames a new name first passed the pointer and when the result
/// window opened, which is where Android dropped frames.
fn prewarm_glyphs(
    mut contexts: EguiContexts,
    player_list: Res<PlayerList>,
    mut warmed_for: Local<Option<(u64, u32)>>,
    mut frames: Local<u32>,
) {
    use std::hash::{Hash, Hasher};
    // On native the window (and with it the egui context) only exists after a few frames.
    let Some(ctx) = contexts.try_ctx_mut() else {
        return;
    };
    // The custom fonts from `configure_egui_fonts` apply from the next egui frame on.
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

fn try_init_audio(commands: &mut Commands, engine: &Option<ResMut<AudioEngine>>) {
    if engine.is_none()
        && let Ok(manager) = AudioManager::<DefaultBackend>::new(AudioManagerSettings::default())
    {
        commands.insert_resource(AudioEngine { manager });
    }
}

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

fn render_menu(
    mut contexts: EguiContexts,
    mut next_state: ResMut<NextState<AppState>>,
    mut player_list: ResMut<PlayerList>,
    mut debug_settings: ResMut<DebugSettings>,
    mut new_player_name: Local<String>,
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

                    if (add_btn.clicked()
                        || (edit_res.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))))
                        && !new_player_name.is_empty()
                    {
                        player_list.players.push(Player {
                            name: new_player_name.clone(),
                            is_active: true,
                        });
                        new_player_name.clear();
                        state_changed = true;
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

                    if add_btn.clicked() {
                        if let Some(window) = web_sys::window() {
                            if let Ok(Some(name)) = window.prompt_with_message("Enter player name:")
                            {
                                let trimmed = name.trim();
                                if !trimmed.is_empty() {
                                    player_list.players.push(Player {
                                        name: trimmed.to_string(),
                                        is_active: true,
                                    });
                                    state_changed = true;
                                }
                            }
                        }
                    }
                }
            });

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
                                egui::RichText::new("🔄 Force Update").size(14.0).color(egui::Color32::GRAY),
                            )
                            .fill(egui::Color32::TRANSPARENT)
                            .frame(false),
                        )
                        .clicked()
                    {
                        let _ = js_sys::eval(
                            "caches.keys().then(k => Promise.all(k.map(c => caches.delete(c)))).then(() => location.reload())"
                        );
                    }
                }
            });
        });
}

fn render_spin_overlay(
    mut contexts: EguiContexts,
    current_player: Res<CurrentPlayer>,
    player_list: Res<PlayerList>,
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
                next_state.set(AppState::Menu);
            }
        });
    egui::TopBottomPanel::top("spin_tracker")
        .exact_height(TOP_PANEL_HEIGHT)
        .frame(egui::Frame::none().fill(egui::Color32::from_black_alpha(220)))
        .show(ctx, |ui: &mut egui::Ui| {
            ui.vertical_centered(|ui: &mut egui::Ui| {
                ui.add_space(25.0);
                if *state.get() == AppState::IdleNormal || *state.get() == AppState::IdleParty {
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
                } else {
                    let srgba = current_player.color.to_srgba();
                    let active_color = egui::Color32::from_rgb(
                        (srgba.red * 255.0) as u8,
                        (srgba.green * 255.0) as u8,
                        (srgba.blue * 255.0) as u8,
                    );
                    ui.label(
                        egui::RichText::new(&current_player.name)
                            .size(42.0)
                            .strong()
                            .color(active_color),
                    );
                }
            });
        });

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

fn render_result(
    mut contexts: EguiContexts,
    mut next_state: ResMut<NextState<AppState>>,
    state: Res<State<AppState>>,
    mut player_list: ResMut<PlayerList>,
    winner: Res<Winner>,
    mut commands: Commands,
    engine: Option<ResMut<AudioEngine>>,
) {
    let ctx = contexts.ctx_mut();
    egui::Window::new("Result")
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .collapsible(false)
        .resizable(false)
        .default_width(400.0)
        .show(ctx, |ui: &mut egui::Ui| {
            ui.vertical_centered(|ui: &mut egui::Ui| {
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
                ui.add_space(40.0);
                let button_text: &str = match *state.get() {
                    AppState::ResultParty => "Next Round (Remove Winner)",
                    _ => "Next Round",
                };
                if ui
                    .button(egui::RichText::new(button_text).size(22.0))
                    .clicked()
                {
                    try_init_audio(&mut commands, &engine);
                    if let Some(w) = &winner.player {
                        if let Some(p) = player_list.players.iter_mut().find(|p| p.name == w.name) {
                            p.is_active = false;
                        }
                        player_list.save();
                    }
                    // The last remaining player was just removed, so the next round would be empty.
                    if active_player_count(&player_list) == 0 {
                        next_state.set(AppState::Menu);
                    } else {
                        match *state.get() {
                            AppState::ResultParty => {
                                next_state.set(AppState::IdleParty);
                            }
                            _ => next_state.set(AppState::IdleNormal),
                        }
                    }
                }
                if ui
                    .button(egui::RichText::new("Back to Menu").size(22.0))
                    .clicked()
                {
                    try_init_audio(&mut commands, &engine);
                    next_state.set(AppState::Menu);
                }
            });
        });
}
fn render_version_overlay(mut contexts: EguiContexts, app_config: Res<AppConfig>) {
    let ctx = contexts.ctx_mut();

    egui::Area::new(Id::new("version_overlay_area"))
        .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-7.50, -5.0))
        .show(ctx, |ui| {
            ui.label(
                egui::RichText::new(&app_config.version_text)
                    .size(12.0)
                    .color(egui::Color32::from_gray(150)),
            );
        });
}
