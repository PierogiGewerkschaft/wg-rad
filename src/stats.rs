#![allow(dead_code)]

use bevy::prelude::*;
use rand::Rng;

use crate::config::WheelConfig;

pub fn simulate_wheel_stats(config: Res<WheelConfig>) {
    let mut rng = rand::thread_rng();
    let iterations = 10000;

    let mut total_time_spun = 0.0;

    // Track exactly how many spins resulted in 0, 1, 2, 3, 4, or 5+ respins
    let mut respin_counts = [0; 6];
    let dt = 1.0 / 60.0; // Simulate at 60fps

    for _ in 0..iterations {
        let mut v = rng.gen_range(config.initial_velocity_min..config.initial_velocity_max);
        let mut time_spun = 0.0;
        let mut respin_probability_multiplier = 1.0;
        let mut current_spin_respins = 0;

        while v > 0.0 {
            let mut current_friction = config.base_friction;
            let mut is_dramatic = false;

            if v < config.dramatic_finish_threshold {
                current_friction *= config.dramatic_friction_multiplier;
                is_dramatic = true;
            }

            // Apply friction
            v -= current_friction * dt;
            if v < 0.0 {
                v = 0.0;
            }

            // Check for respin
            let mut chance = config.respin_base_chance_per_sec * dt as f64;
            if is_dramatic {
                chance *= config.respin_dramatic_chance_multiplier;
            }
            chance *= respin_probability_multiplier;

            if rng.gen_bool(chance.clamp(0.0, 1.0)) {
                current_spin_respins += 1;
                v += rng.gen_range(config.respin_boost_min..config.respin_boost_max);
                // Halve the chance for the next respin
                respin_probability_multiplier *= 0.5;
            }

            time_spun += dt;
        }

        total_time_spun += time_spun;

        // Categorize this spin (cap at index 5 for "5 or more" respins)
        let idx = current_spin_respins.min(5);
        respin_counts[idx] += 1;
    }

    let avg_time = total_time_spun / iterations as f32;

    // Calculate percentages
    let get_pct = |count: usize| (count as f64 / iterations as f64) * 100.0;

    let at_least_one = iterations - respin_counts[0];
    let at_least_one_pct = (at_least_one as f64 / iterations as f64) * 100.0;

    println!("================ WHEEL STATS ================");
    println!(
        "Simulated {} spins based on current WheelConfig:",
        iterations
    );
    println!("- Average Total Spin Duration: {:.2} seconds", avg_time);
    println!("---------------------------------------------");
    println!("- Chance of AT LEAST 1 Respin: {:.1}%", at_least_one_pct);
    println!(
        "- Chance of EXACTLY 0 Respins: {:.1}%",
        get_pct(respin_counts[0])
    );
    println!(
        "- Chance of EXACTLY 1 Respin:  {:.1}%",
        get_pct(respin_counts[1])
    );
    println!(
        "- Chance of EXACTLY 2 Respins: {:.1}%",
        get_pct(respin_counts[2])
    );
    println!(
        "- Chance of EXACTLY 3 Respins: {:.1}%",
        get_pct(respin_counts[3])
    );
    println!(
        "- Chance of EXACTLY 4 Respins: {:.1}%",
        get_pct(respin_counts[4])
    );
    println!(
        "- Chance of 5 OR MORE Respins: {:.1}%",
        get_pct(respin_counts[5])
    );
    println!("=============================================");
}
