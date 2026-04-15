#![allow(dead_code)]
use bevy::prelude::*;
use rand::Rng;

use crate::config::WheelConfig;

pub fn simulate_wheel_stats(config: Res<WheelConfig>) {
    let time_start = std::time::Instant::now();
    let mut rng = rand::thread_rng();

    let iterations = 100_000;

    let mut total_time_spun = 0.0;
    let mut total_base_time = 0.0; // Time without respins
    let mut respin_counts = [0; 6];

    // Pre-calculate constants to avoid math in the loop
    let threshold = config.dramatic_finish_threshold as f64;
    let f_normal = config.base_friction as f64;
    let f_dramatic = (config.base_friction * config.dramatic_friction_multiplier) as f64;

    for _ in 0..iterations {
        // 1. Initial State
        let mut v = rng.gen_range(config.initial_velocity_min..config.initial_velocity_max) as f64;
        let mut time_spun = 0.0;
        let mut respin_multiplier = 1.0;
        let mut current_respins = 0;

        // 2. Calculate Analytical Base Time (If no respins ever happened)
        let base_time = if v > threshold {
            (v - threshold) / f_normal + (threshold / f_dramatic)
        } else {
            v / f_dramatic
        };
        total_base_time += base_time;

        // 3. Poisson Time-Jumping Loop
        while v > 0.0 {
            let is_dramatic = v <= threshold;

            // Determine current phase dynamics
            let current_friction = if is_dramatic { f_dramatic } else { f_normal };

            // How much time until we either hit the threshold or stop entirely?
            let time_remaining_in_phase = if is_dramatic {
                v / current_friction
            } else {
                (v - threshold) / current_friction
            };

            // Calculate the Poisson rate (lambda) for this specific phase
            let mut rate = config.respin_base_chance_per_sec * respin_multiplier;
            if is_dramatic {
                rate *= config.respin_dramatic_chance_multiplier;
            }

            // Exponential distribution: randomly draw the EXACT time until the next respin
            // We use (1.0 - gen()) to avoid ln(0) which is undefined/infinity.
            let time_to_next_respin = if rate > 0.0 {
                -(1.0 - rng.r#gen::<f64>()).ln() / rate
            } else {
                f64::INFINITY
            };

            if time_to_next_respin < time_remaining_in_phase {
                // A RESPIN HAPPENED inside this phase!
                // Fast-forward time to the exact moment of the respin
                time_spun += time_to_next_respin;
                v -= current_friction * time_to_next_respin;

                // Apply the respin boost
                v += rng.gen_range(config.respin_boost_min..config.respin_boost_max) as f64;

                current_respins += 1;
                respin_multiplier *= 0.5; // Halve probability for the next one
            } else {
                // NO RESPIN happened before this phase ended.
                // Fast-forward to the end of the phase (either threshold or 0.0)
                time_spun += time_remaining_in_phase;
                v = if is_dramatic { 0.0 } else { threshold };
            }
        }

        total_time_spun += time_spun;
        let idx = current_respins.min(5);
        respin_counts[idx] += 1;
    }

    // Averages and Percentages
    let avg_base = total_base_time / iterations as f64;
    let avg_total = total_time_spun / iterations as f64;

    let get_pct = |count: usize| (count as f64 / iterations as f64) * 100.0;
    let at_least_one = iterations - respin_counts[0];
    let at_least_one_pct = (at_least_one as f64 / iterations as f64) * 100.0;

    println!(
        "Time to calculate: {:.2} seconds",
        time_start.elapsed().as_secs_f64()
    );
    println!("================ POISSON WHEEL STATS ================");
    println!("Simulated {} spins (Instant Calculation):", iterations);
    println!("- Average Base Time (0 Respins):   {:.2} seconds", avg_base);
    println!(
        "- Average Total Time (W/ Respins): {:.2} seconds",
        avg_total
    );
    println!(
        "  -> Respins add {:.2} seconds on average!",
        avg_total - avg_base
    );
    println!("-----------------------------------------------------");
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
        "- Chance of 5 OR MORE Respins: {:.2}%",
        get_pct(respin_counts[5])
    );
    println!("=====================================================\n");
}
