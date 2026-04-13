use bevy::prelude::*;
use kira::sound::static_sound::StaticSoundData;
use kira::{AudioManager, AudioManagerSettings, DefaultBackend, Tween};
use std::f32::consts::PI;
use std::io::Cursor;
use std::sync::Mutex;

pub struct AudioPlugin;

impl Plugin for AudioPlugin {
    fn build(&self, app: &mut App) {
        if let Ok(manager) = AudioManager::<DefaultBackend>::new(AudioManagerSettings::default()) {
            let sample_rate = 44100;
            let duration = 0.03;
            let num_samples = (sample_rate as f32 * duration) as usize;

            // Generate a procedural physical "click" directly into a memory WAV buffer
            let mut cursor = Cursor::new(Vec::new());
            {
                let spec = hound::WavSpec {
                    channels: 1,
                    sample_rate,
                    bits_per_sample: 16,
                    sample_format: hound::SampleFormat::Int,
                };
                let mut writer = hound::WavWriter::new(&mut cursor, spec).unwrap();
                for i in 0..num_samples {
                    let t = i as f32 / sample_rate as f32;
                    let env = (1.0 - t / duration).powi(3);
                    let val = (t * 1800.0 * 2.0 * PI).sin() * env * 0.4;
                    writer.write_sample((val * i16::MAX as f32) as i16).unwrap();
                }
            }
            cursor.set_position(0);

            if let Ok(tick_sound) = StaticSoundData::from_cursor(cursor) {
                app.insert_resource(AudioEngine {
                    manager: Mutex::new(manager),
                    tick_sound,
                });
            }
        }
    }
}

#[derive(Resource)]
pub struct AudioEngine {
    pub manager: Mutex<AudioManager<DefaultBackend>>,
    pub tick_sound: StaticSoundData,
}

pub fn play_tick(audio: &Option<Res<AudioEngine>>, velocity: f32) {
    if let Some(engine) = audio
        && let Ok(mut mgr) = engine.manager.lock()
    {
        // Kira 0.12 enforces f64 for audio parameters
        let rate = (0.5 + (velocity as f64 / 25.0)).clamp(0.6, 1.8);

        // Play the raw sound data first, which resolves the opaque type handle,
        // then immediately shift the pitch using Kira's Tween API
        if let Ok(mut handle) = mgr.play(engine.tick_sound.clone()) {
            handle.set_playback_rate(rate, Tween::default());
        }
    }
}
