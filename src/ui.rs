use crate::audio::AudioEngine;
use crate::config::AppConfig;
use crate::player::{DebugSettings, Player, PlayerList, Winner};
use crate::state::AppState;
use crate::wheel::{CurrentPlayer, WheelDebugInfo};
use bevy::diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin};
use bevy::prelude::*;
use bevy_egui::egui::Id;
use bevy_egui::{EguiContexts, egui};
use kira::{AudioManager, AudioManagerSettings, DefaultBackend};

pub struct UiPlugin;

impl Plugin for UiPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, render_menu.run_if(in_state(AppState::Menu)))
            .add_systems(
                Update,
                handle_idle_input
                    .run_if(in_state(AppState::IdleNormal).or_else(in_state(AppState::IdleParty))),
            )
            .add_systems(
                Update,
                render_spin_overlay.run_if(
                    in_state(AppState::IdleNormal)
                        .or_else(in_state(AppState::SpinningNormal))
                        .or_else(in_state(AppState::IdleParty))
                        .or_else(in_state(AppState::SpinningParty)),
                ),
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
            .add_systems(Update, render_version_overlay);
    }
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
    mut next_state: ResMut<NextState<AppState>>,
    mut commands: Commands,
    engine: Option<ResMut<AudioEngine>>,
) {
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
    let screen_width = ctx.screen_rect().width();
    let win_width = if screen_width < 600.0 {
        screen_width * 0.9
    } else {
        400.0
    };

    let mut state_changed = false;
    egui::Window::new("Configuration")
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .collapsible(false)
        .resizable(false)
        .min_width(win_width)
        .max_width(win_width)
        .show(ctx, |ui: &mut egui::Ui| {
            ui.set_max_width(win_width);
            ui.vertical_centered(|ui: &mut egui::Ui| {
                ui.add_space(10.0);
                ui.heading(egui::RichText::new("WG-Rad").size(32.0).strong());
                ui.add_space(20.0);
            });

            egui::ScrollArea::vertical()
                .max_height(300.0)
                .show(ui, |ui: &mut egui::Ui| {
                    let mut to_remove = None;
                    for (i, player) in player_list.players.iter_mut().enumerate() {
                        ui.horizontal(|ui: &mut egui::Ui| {
                            if ui
                                .add(egui::Checkbox::new(&mut player.is_active, ""))
                                .changed()
                            {
                                state_changed = true;
                            }

                            let name_label = ui.add(
                                egui::Label::new(egui::RichText::new(&player.name).size(25.0))
                                    .sense(egui::Sense::click()),
                            );

                            if name_label.clicked() {
                                player.is_active = !player.is_active;
                                state_changed = true;
                            }

                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui: &mut egui::Ui| {
                                    if ui.button(egui::RichText::new("🗑️").size(12.0)).clicked()
                                    {
                                        to_remove = Some(i);
                                    }
                                },
                            );
                        });
                    }
                    if let Some(i) = to_remove {
                        player_list.players.remove(i);
                        state_changed = true;
                    }
                });

            ui.separator();
            ui.horizontal(|ui: &mut egui::Ui| {
                #[cfg(not(target_arch = "wasm32"))]
                {
                    let edit_res = ui.add_sized(
                        [ui.available_width() - 90.0, 44.0],
                        egui::TextEdit::singleline(&mut *new_player_name)
                            .hint_text("Tap to type name..."),
                    );

                    let add_btn = ui.add_sized([80.0, 44.0], egui::Button::new("Add"));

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
                        [ui.available_width(), 50.0],
                        egui::Button::new(egui::RichText::new("➕ Add New Player").size(22.0)),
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

            ui.add_space(20.0);
            ui.vertical_centered(|ui: &mut egui::Ui| {
                if ui
                    .add_sized(
                        [ui.available_width() * 0.8, 50.0],
                        egui::Button::new(egui::RichText::new("🎡 Normal Spin").size(22.0)),
                    )
                    .clicked()
                {
                    try_init_audio(&mut commands, &engine);
                    next_state.set(AppState::IdleNormal);
                }
                ui.add_space(15.0);
                if ui
                    .add_sized(
                        [ui.available_width() * 0.8, 50.0],
                        egui::Button::new(egui::RichText::new("🎉 Party Mode").size(22.0)),
                    )
                    .clicked()
                {
                    try_init_audio(&mut commands, &engine);
                    next_state.set(AppState::IdleParty);
                }
                ui.add_space(20.0);
                ui.checkbox(&mut debug_settings.enabled, "Enable FPS / Debug Overlay");
            });
        });
}

fn render_spin_overlay(
    mut contexts: EguiContexts,
    current_player: Res<CurrentPlayer>,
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
        .exact_height(100.0)
        .frame(egui::Frame::none().fill(egui::Color32::from_black_alpha(220)))
        .show(ctx, |ui: &mut egui::Ui| {
            ui.vertical_centered(|ui: &mut egui::Ui| {
                ui.add_space(25.0);
                if *state.get() == AppState::IdleNormal || *state.get() == AppState::IdleParty {
                    ui.label(
                        egui::RichText::new("TAP to Spin!")
                            .size(36.0)
                            .strong()
                            .color(egui::Color32::YELLOW),
                    );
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
                    match *state.get() {
                        AppState::ResultParty => {
                            next_state.set(AppState::IdleParty);
                        }
                        _ => next_state.set(AppState::IdleNormal),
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
        .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-5.0, -5.0))
        .show(ctx, |ui| {
            ui.label(
                egui::RichText::new(&app_config.version_text)
                    .size(12.0)
                    .color(egui::Color32::from_gray(150)),
            );
        });
}
