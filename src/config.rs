use bevy::prelude::*;

#[derive(Resource)]
pub struct WheelConfig {
    // Standard Physics
    pub initial_velocity_min: f32,
    pub initial_velocity_max: f32,
    pub base_friction: f32,

    // Party Mode: Physics
    pub dramatic_finish_threshold: f32, // Speed at which the wheel "hangs"
    pub dramatic_friction_multiplier: f32, // Reduces friction to stretch the final second

    // Party Mode: Respins
    pub respin_base_chance_per_sec: f64,
    pub respin_dramatic_chance_multiplier: f64, // Increases respin odds at the end
    pub respin_boost_min: f32,
    pub respin_boost_max: f32,

    // Party Mode: Visual Pulsing
    pub pulse_speed: f32,
    pub pulse_amplitude: f32,
}

impl Default for WheelConfig {
    fn default() -> Self {
        Self {
            initial_velocity_min: 18.0,
            initial_velocity_max: 28.0,
            base_friction: 3.5,

            dramatic_finish_threshold: 4.0,     // rad/sec
            dramatic_friction_multiplier: 0.15, // 85% less friction at the end

            respin_base_chance_per_sec: 0.07, // 5% chance per second
            respin_dramatic_chance_multiplier: 1.5, // 12.5% chance per second during finish
            respin_boost_min: 12.0,
            respin_boost_max: 22.0,

            pulse_speed: 10.0,
            pulse_amplitude: 20.7,
        }
    }
}
