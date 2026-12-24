use bevy::prelude::*;

#[derive(Resource)]
pub struct WheelConfig {
    pub initial_velocity_min: f32,
    pub initial_velocity_max: f32,
    pub base_friction: f32,
    pub dramatic_finish_threshold: f32,
    pub dramatic_friction_multiplier: f32,
    pub respin_base_chance_per_sec: f64,
    pub respin_dramatic_chance_multiplier: f64,
    pub respin_boost_min: f32,
    pub respin_boost_max: f32,
    pub pulse_speed: f32,
    pub pulse_amplitude: f32,
    pub wheel_screen_ratio: f32,
}

impl Default for WheelConfig {
    fn default() -> Self {
        Self {
            initial_velocity_min: 18.0,
            initial_velocity_max: 22.0,
            base_friction: 3.5,
            dramatic_finish_threshold: 3.0,
            dramatic_friction_multiplier: 0.1,
            respin_base_chance_per_sec: 0.01, // About 1 in 3 spins gets a respin, see stats.rs
            respin_dramatic_chance_multiplier: 4.0,
            respin_boost_min: 10.0,
            respin_boost_max: 15.0,
            pulse_speed: 1.7,
            pulse_amplitude: 0.6,
            wheel_screen_ratio: 0.95, // Fill 95% of the smallest dimension
        }
    }
}

#[derive(Resource)]
pub struct AudioConfig {
    pub tick_duration: f32,
    pub tick_base_freq: f32,
    pub tick_volume: f32,
    pub respin_duration: f32,
    pub respin_start_freq: f32,
    pub respin_end_freq: f32,
    pub respin_volume: f32,
    pub win_duration: f32,
    pub win_volume: f32,
}

impl Default for AudioConfig {
    fn default() -> Self {
        Self {
            tick_duration: 0.015,
            tick_base_freq: 600.0,
            tick_volume: 0.4,
            respin_duration: 0.6,
            respin_start_freq: 300.0,
            respin_end_freq: 1200.0,
            respin_volume: 0.6,
            win_duration: 2.0,
            win_volume: 0.5,
        }
    }
}
#[derive(Resource)]
pub struct AppConfig {
    pub version_text: String,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            version_text: "v0.1.21".to_string(),
        }
    }
}
