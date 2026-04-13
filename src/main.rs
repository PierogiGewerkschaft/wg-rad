mod audio;
mod config;
mod particles;
mod player;
mod state;
mod ui;
mod wheel;

use bevy::diagnostic::FrameTimeDiagnosticsPlugin;
use bevy::prelude::*;
use bevy_egui::EguiPlugin;
use state::AppState;

fn main() {
    App::new()
        .insert_resource(Msaa::Sample4)
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Glücksrad 2026".into(),
                present_mode: bevy::window::PresentMode::AutoVsync,
                fit_canvas_to_parent: true,
                canvas: Some("#game-canvas".into()),
                ..default()
            }),
            ..default()
        }))
        .add_plugins(EguiPlugin)
        .add_plugins(FrameTimeDiagnosticsPlugin)
        .init_state::<AppState>()
        .init_resource::<config::WheelConfig>()
        .init_resource::<config::AudioConfig>()
        .add_plugins((
            player::PlayerPlugin,
            audio::AudioPlugin,
            particles::ParticlePlugin,
            ui::UiPlugin,
            wheel::WheelPlugin,
        ))
        .add_systems(Startup, setup_camera)
        .add_systems(Startup, (setup_camera, configure_egui_fonts))
        .run();
}

fn setup_camera(mut commands: Commands) {
    commands.spawn(Camera2dBundle::default());
}
use bevy_egui::{EguiContexts, egui};

pub fn configure_egui_fonts(mut contexts: EguiContexts) {
    let mut fonts = egui::FontDefinitions::default();

    // 1. Load a font file. Make sure this path is correct relative to your main.rs
    // You can use any .ttf or .otf file in your assets folder.
    let font_data = egui::FontData::from_static(include_bytes!("../assets/font/FiraSans-Bold.ttf"));

    fonts.font_data.insert("my_font".to_owned(), font_data);

    // 2. Assign the font to the proportional family (standard UI text)
    fonts
        .families
        .get_mut(&egui::FontFamily::Proportional)
        .unwrap()
        .insert(0, "my_font".to_owned());

    // 3. Assign it to monospace too, just in case
    fonts
        .families
        .get_mut(&egui::FontFamily::Monospace)
        .unwrap()
        .push("my_font".to_owned());

    contexts.ctx_mut().set_fonts(fonts);
}
