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

            // TWEAKED: Starts earlier (5.0 rad/s) and has 75% less friction.
            // Results in a ~5.5 second agonizingly slow final stretch.
            dramatic_finish_threshold: 5.0,
            dramatic_friction_multiplier: 0.25,

            // TWEAKED: ~25-30% chance of a respin happening during the dramatic finish!
            respin_base_chance_per_sec: 0.015,
            respin_dramatic_chance_multiplier: 4.0,
            respin_boost_min: 12.0,
            respin_boost_max: 22.0,

            pulse_speed: 1.0,
            // TWEAKED: Cranked up. The exp() math makes this safely scale massively.
            pulse_amplitude: 13.0,
        }
    }
}
