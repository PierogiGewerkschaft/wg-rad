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
}

impl Default for WheelConfig {
    fn default() -> Self {
        Self {
            initial_velocity_min: 18.0,
            initial_velocity_max: 28.0,
            base_friction: 3.5,
            dramatic_finish_threshold: 6.0,
            dramatic_friction_multiplier: 0.15,
            respin_base_chance_per_sec: 0.015,
            respin_dramatic_chance_multiplier: 4.0,
            respin_boost_min: 15.0,
            respin_boost_max: 25.0,
            pulse_speed: 1.0,
            pulse_amplitude: 0.1,
        }
    }
}

#[derive(Resource)]
pub struct AudioConfig {
    // Tick Sound
    pub tick_duration: f32,
    pub tick_base_freq: f32,
    pub tick_volume: f32,

    // Respin Sound
    pub respin_duration: f32,
    pub respin_start_freq: f32,
    pub respin_end_freq: f32,
    pub respin_volume: f32,

    // Win Sound
    pub win_duration: f32,
    pub win_volume: f32,
}

impl Default for AudioConfig {
    fn default() -> Self {
        Self {
            tick_duration: 0.03,    // Very short, snappy
            tick_base_freq: 1800.0, // High pitch physical click
            tick_volume: 0.4,

            respin_duration: 0.6, // Fast sweep up
            respin_start_freq: 300.0,
            respin_end_freq: 1200.0,
            respin_volume: 0.6,

            win_duration: 2.0, // Long, happy chord decay
            win_volume: 0.5,
        }
    }
}
