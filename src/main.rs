#![allow(unused_imports)]
mod audio;
mod config;
mod fonts;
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
use state::AppState;

// Only a dependency to turn on its browser support: ahash (used by bevy) needs that in the
// versions that still use getrandom 0.3.
#[cfg(target_arch = "wasm32")]
use getrandom as _;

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
            fonts::FontPlugin,
            player::PlayerPlugin,
            audio::AudioPlugin,
            particles::ParticlePlugin,
            ui::UiPlugin,
            wheel::WheelPlugin,
        ))
        .add_systems(Startup, setup_camera);
    // app.add_systems(Startup, simulate_wheel_stats);
    #[cfg(target_arch = "wasm32")]
    app.add_systems(Update, hide_loading_screen);
    app.run();
}

fn setup_camera(mut commands: Commands) {
    commands.spawn(Camera2dBundle::default());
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
