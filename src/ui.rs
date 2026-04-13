use crate::player::{PALETTE, Player, PlayerList, Winner};
use crate::state::AppState;
use crate::wheel::CurrentPlayer;
use bevy::prelude::*;
use bevy_egui::{EguiContexts, egui};
use rand::Rng;

pub struct UiPlugin;

impl Plugin for UiPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, render_menu.run_if(in_state(AppState::Menu)))
            .add_systems(
                Update,
                render_spin_overlay.run_if(
                    in_state(AppState::SpinningNormal).or_else(in_state(AppState::SpinningParty)),
                ),
            )
            .add_systems(Update, render_result.run_if(in_state(AppState::Result)));
    }
}

fn render_menu(
    mut contexts: EguiContexts,
    mut next_state: ResMut<NextState<AppState>>,
    mut player_list: ResMut<PlayerList>,
    mut new_player_name: Local<String>,
) {
    let mut state_changed = false;

    // Anchor to exact center for cross-platform robustness
    egui::Window::new("Configuration")
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .collapsible(false)
        .resizable(false)
        .show(contexts.ctx_mut(), |ui| {
            ui.vertical_centered(|ui| {
                ui.heading(egui::RichText::new("Glücksrad").size(32.0).strong());
                ui.add_space(20.0);
            });

            let mut to_remove = None;
            for (i, player) in player_list.players.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    let mut is_active = player.is_active;
                    if ui.checkbox(&mut is_active, "").changed() {
                        player.is_active = is_active;
                        state_changed = true;
                    }

                    let egui_color = egui::Color32::from_rgb(
                        (player.color_rgb[0] * 255.0) as u8,
                        (player.color_rgb[1] * 255.0) as u8,
                        (player.color_rgb[2] * 255.0) as u8,
                    );

                    ui.label(
                        egui::RichText::new(&player.name)
                            .color(egui_color)
                            .size(18.0),
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("✕").clicked() {
                            to_remove = Some(i);
                        }
                    });
                });
            }

            if let Some(i) = to_remove {
                player_list.players.remove(i);
                state_changed = true;
            }

            ui.separator();
            ui.horizontal(|ui| {
                ui.text_edit_singleline(&mut *new_player_name);
                if ui.button("Add").clicked() && !new_player_name.is_empty() {
                    let p_count = player_list.players.len();

                    // Fallback to random HSL if palette is exhausted
                    let color_rgb = if p_count < PALETTE.len() {
                        PALETTE[p_count]
                    } else {
                        let mut rng = rand::thread_rng();
                        let hsl = Color::hsl(rng.gen_range(0.0..360.0), 0.8, 0.6).to_srgba();
                        [hsl.red, hsl.green, hsl.blue]
                    };

                    player_list.players.push(Player {
                        name: new_player_name.clone(),
                        is_active: true,
                        color_rgb,
                    });
                    new_player_name.clear();
                    state_changed = true;
                }
            });

            if state_changed {
                player_list.save();
            }

            ui.add_space(20.0);
            ui.vertical_centered(|ui| {
                if ui
                    .add_sized([200.0, 40.0], egui::Button::new("Normal Spin"))
                    .clicked()
                {
                    next_state.set(AppState::SpinningNormal);
                }
                ui.add_space(10.0);
                if ui
                    .add_sized([200.0, 40.0], egui::Button::new("Party Mode"))
                    .clicked()
                {
                    next_state.set(AppState::SpinningParty);
                }
            });
        });
}

fn render_spin_overlay(mut contexts: EguiContexts, current_player: Res<CurrentPlayer>) {
    egui::TopBottomPanel::top("spin_tracker")
        .exact_height(80.0)
        .frame(egui::Frame::none().fill(egui::Color32::from_black_alpha(200)))
        .show(contexts.ctx_mut(), |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(15.0);

                let srgba = current_player.color.to_srgba();
                let active_color = egui::Color32::from_rgb(
                    (srgba.red * 255.0) as u8,
                    (srgba.green * 255.0) as u8,
                    (srgba.blue * 255.0) as u8,
                );

                ui.label(
                    egui::RichText::new(&current_player.name)
                        .size(36.0)
                        .strong()
                        .color(active_color),
                );
            });
        });
}

fn render_result(
    mut contexts: EguiContexts,
    mut next_state: ResMut<NextState<AppState>>,
    winner: Res<Winner>,
) {
    egui::Window::new("Result")
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .collapsible(false)
        .resizable(false)
        .show(contexts.ctx_mut(), |ui| {
            ui.vertical_centered(|ui| {
                if let Some(player) = &winner.0 {
                    let egui_color = egui::Color32::from_rgb(
                        (player.color_rgb[0] * 255.0) as u8,
                        (player.color_rgb[1] * 255.0) as u8,
                        (player.color_rgb[2] * 255.0) as u8,
                    );

                    ui.label(egui::RichText::new("Winner!").size(24.0));
                    ui.add_space(10.0);
                    ui.label(
                        egui::RichText::new(&player.name)
                            .size(48.0)
                            .strong()
                            .color(egui_color),
                    );
                }

                ui.add_space(30.0);
                if ui
                    .add_sized([200.0, 40.0], egui::Button::new("Back to Menu"))
                    .clicked()
                {
                    next_state.set(AppState::Menu);
                }
            });
        });
}
