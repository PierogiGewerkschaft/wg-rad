#![allow(unused_imports)]
mod audio;
mod config;
mod particles;
mod player;
mod state;
mod stats;
mod ui;
mod wheel;

use crate::stats::simulate_wheel_stats;
use bevy::diagnostic::FrameTimeDiagnosticsPlugin;
use bevy::prelude::*;
use bevy_egui::EguiPlugin;
use bevy_egui::{EguiContexts, egui};
use state::AppState;

fn main() {
    let mut app = App::new();
    app.insert_resource(Msaa::Sample4)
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
        .init_resource::<config::AppConfig>()
        .add_plugins((
            player::PlayerPlugin,
            audio::AudioPlugin,
            particles::ParticlePlugin,
            ui::UiPlugin,
            wheel::WheelPlugin,
        ))
        .add_systems(Startup, (setup_camera, configure_egui_fonts));
    // app.add_systems(Startup, simulate_wheel_stats);
    #[cfg(target_arch = "wasm32")]
    app.add_systems(Update, hide_loading_screen);
    app.run();
}

fn setup_camera(mut commands: Commands) {
    commands.spawn(Camera2dBundle::default());
}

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

/// Removes the loading screen of index.html once the menu is drawn and the pipeline warm-up in
/// wheel.rs is through, so its stutter stays hidden.
#[cfg(target_arch = "wasm32")]
fn hide_loading_screen(mut frames: Local<u32>) {
    const READY_FRAME: u32 = 8;
    if *frames <= READY_FRAME {
        *frames += 1;
        if *frames == READY_FRAME {
            let _ = js_sys::eval("window.loadingScreen.done()");
        }
    }
}
