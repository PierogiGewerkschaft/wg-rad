mod state;
mod ui;
mod wheel;
mod player;

use bevy::prelude::*;
use bevy_egui::EguiPlugin;
use state::AppState;

fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Glücksrad 2026".into(),
                present_mode: bevy::window::PresentMode::AutoVsync,
                ..default()
            }),
            ..default()
        }))
        .add_plugins(EguiPlugin)
        .init_state::<AppState>()
        .add_plugins((
            player::PlayerPlugin,
            ui::UiPlugin,
            wheel::WheelPlugin,
        ))
        .add_systems(Startup, setup_camera)
        .run();
}

fn setup_camera(mut commands: Commands) {
    commands.spawn(Camera2dBundle::default());
}
