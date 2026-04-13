use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use crate::state::AppState;
use crate::player::{PlayerList, Player, Winner};
use crate::wheel::CurrentPlayer;
use rand::Rng;

pub struct UiPlugin;

impl Plugin for UiPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, render_menu.run_if(in_state(AppState::Menu)))
           .add_systems(Update, render_spin_overlay.run_if(
               in_state(AppState::SpinningNormal).or_else(in_state(AppState::SpinningParty))
           ))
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

    egui::Window::new("Glücksrad 2026 Setup").show(contexts.ctx_mut(), |ui| {
        ui.heading("Players");
        
        let mut to_remove = None;
        for (i, player) in player_list.players.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                if ui.checkbox(&mut player.is_active, &player.name).changed() {
                    state_changed = true;
                }
                if ui.button("🗑").clicked() { to_remove = Some(i); }
            });
        }

        if let Some(i) = to_remove {
            player_list.players.remove(i);
            state_changed = true;
        }

        ui.separator();
        ui.horizontal(|ui| {
            ui.text_edit_singleline(&mut *new_player_name);
            if ui.button("Add Player").clicked() && !new_player_name.is_empty() {
                let mut rng = rand::thread_rng();
                player_list.players.push(Player {
                    name: new_player_name.clone(),
                    is_active: true,
                    color_seed: rng.gen_range(0.0..1.0), // Fixed Rust 2024 Keyword
                });
                new_player_name.clear();
                state_changed = true;
            }
        });

        if state_changed { player_list.save(); }

        ui.separator();
        ui.horizontal(|ui| {
            if ui.button("🎡 Start Normal Spin").clicked() {
                next_state.set(AppState::SpinningNormal);
            }
            if ui.button("🎉 Start PARTY MODE").clicked() {
                next_state.set(AppState::SpinningParty);
            }
        });
    });
}

fn render_spin_overlay(
    mut contexts: EguiContexts,
    current_player: Res<CurrentPlayer>,
    state: Res<State<AppState>>,
) {
    let title = if *state.get() == AppState::SpinningParty {
        "🎉 PARTY MODE 🎉"
    } else {
        "🎡 Spinning..."
    };

    egui::TopBottomPanel::top("spin_tracker")
        .exact_height(60.0)
        .show(contexts.ctx_mut(), |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(10.0);
                ui.heading(title);
                ui.label(egui::RichText::new(format!("Current: {}", current_player.0))
                    .size(24.0)
                    .strong());
            });
        });
}

fn render_result(
    mut contexts: EguiContexts,
    mut next_state: ResMut<NextState<AppState>>,
    winner: Res<Winner>,
) {
    egui::Window::new("Result!")
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(contexts.ctx_mut(), |ui| {
            if let Some(name) = &winner.0 {
                ui.heading(format!("🏆 Winner: {} 🏆", name));
            }
            ui.separator();
            if ui.button("Back to Menu").clicked() {
                next_state.set(AppState::Menu);
            }
        });
}
