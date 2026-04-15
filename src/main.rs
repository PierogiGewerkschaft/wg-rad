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
                title: "WG-Rad".into(),
                present_mode: bevy::window::PresentMode::AutoVsync,
                fit_canvas_to_parent: true,
                canvas: Some("#game-canvas".into()),
                ime_enabled: true,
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
        .add_event::<ParticleEvent>()
        .add_systems(Update, spawn_particles)
        .add_systems(Startup, (setup_camera, configure_egui_fonts))
        .run();
}

fn setup_camera(mut commands: Commands) {
    commands.spawn(Camera2dBundle::default());
}
use bevy_egui::{EguiContexts, egui};

use crate::particles::{ParticleEvent, spawn_particles};

pub fn configure_egui_fonts(mut contexts: EguiContexts) {
    let mut fonts = egui::FontDefinitions::default();

    fonts.font_data.insert(
        "main_font".to_owned(),
        egui::FontData::from_static(include_bytes!("../assets/font/FiraSans-Bold.ttf")),
    );

    fonts.font_data.insert(
        "noto_emoji".to_owned(),
        egui::FontData::from_static(include_bytes!("../assets/font/NotoEmoji-Regular.ttf")),
    );

    let proportional = fonts
        .families
        .get_mut(&egui::FontFamily::Proportional)
        .unwrap();
    proportional.insert(0, "main_font".to_owned());
    proportional.insert(1, "noto_emoji".to_owned());

    let monospace = fonts
        .families
        .get_mut(&egui::FontFamily::Monospace)
        .unwrap();
    monospace.insert(0, "main_font".to_owned());
    monospace.insert(1, "noto_emoji".to_owned());

    contexts.ctx_mut().set_fonts(fonts);
}
