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

            pulse_speed: 6.0,
            pulse_amplitude: 0.9, // Shrinks to 10%, grows to 190%.
        }
    }
}
