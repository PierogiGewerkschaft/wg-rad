use crate::config::AudioConfig;
use crate::state::AppState;
use bevy::prelude::*;
use kira::sound::static_sound::StaticSoundData;
use kira::{AudioManager, AudioManagerSettings, DefaultBackend, Tween};
use std::f32::consts::PI;
use std::io::Cursor;
use std::sync::Mutex;

pub struct AudioPlugin;

impl Plugin for AudioPlugin {
    fn build(&self, app: &mut App) {
        // Move audio synthesis to a Startup system so it can access the AudioConfig resource
        app.add_systems(Startup, setup_audio)
            .add_systems(OnEnter(AppState::Result), play_win_sound);
    }
}

#[derive(Resource)]
pub struct AudioEngine {
    pub manager: Mutex<AudioManager<DefaultBackend>>,
    pub tick_sound: StaticSoundData,
    pub respin_sound: StaticSoundData,
    pub win_sound: StaticSoundData,
}

// Helper function to turn mathematical formulas into perfect RAM-based WAV files
fn build_wav(duration: f32, generator: impl Fn(f32) -> f32) -> StaticSoundData {
    let sample_rate = 44100;
    let num_samples = (sample_rate as f32 * duration) as usize;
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
            let val = generator(t).clamp(-1.0, 1.0);
            writer.write_sample((val * i16::MAX as f32) as i16).unwrap();
        }
    }
    cursor.set_position(0);
    StaticSoundData::from_cursor(cursor).unwrap()
}

fn setup_audio(mut commands: Commands, config: Res<AudioConfig>) {
    if let Ok(manager) = AudioManager::<DefaultBackend>::new(AudioManagerSettings::default()) {
        // 1. The Tick (Snappy decay)
        let tick = build_wav(config.tick_duration, |t| {
            let env = (1.0 - t / config.tick_duration).powi(3);
            (t * config.tick_base_freq * 2.0 * PI).sin() * env * config.tick_volume
        });

        // 2. The Respin (Pitch sweeps upwards like a power-up)
        let respin = build_wav(config.respin_duration, |t| {
            let env = (1.0 - t / config.respin_duration).powi(2);
            let freq = config.respin_start_freq
                + (config.respin_end_freq - config.respin_start_freq)
                    * (t / config.respin_duration);
            (t * freq * 2.0 * PI).sin() * env * config.respin_volume
        });

        // 3. The Win (A bright, synthetic C-Major chord chime)
        let win = build_wav(config.win_duration, |t| {
            let env = (1.0 - t / config.win_duration).powi(2);
            let c = (t * 523.25 * 2.0 * PI).sin();
            let e = (t * 659.25 * 2.0 * PI).sin();
            let g = (t * 783.99 * 2.0 * PI).sin();
            let c_oct = (t * 1046.50 * 2.0 * PI).sin();
            ((c + e + g + c_oct) / 4.0) * env * config.win_volume
        });

        commands.insert_resource(AudioEngine {
            manager: Mutex::new(manager),
            tick_sound: tick,
            respin_sound: respin,
            win_sound: win,
        });
    }
}

pub fn play_tick(audio: &Option<Res<AudioEngine>>, velocity: f32) {
    if let Some(engine) = audio
        && let Ok(mut mgr) = engine.manager.lock()
    {
        let rate = (0.5 + (velocity as f64 / 25.0)).clamp(0.6, 1.8);
        if let Ok(mut handle) = mgr.play(engine.tick_sound.clone()) {
            handle.set_playback_rate(rate, Tween::default());
        }
    }
}

pub fn play_respin(audio: &Option<Res<AudioEngine>>) {
    if let Some(engine) = audio
        && let Ok(mut mgr) = engine.manager.lock()
    {
        let _ = mgr.play(engine.respin_sound.clone());
    }
}

fn play_win_sound(audio: Option<Res<AudioEngine>>) {
    if let Some(engine) = audio
        && let Ok(mut mgr) = engine.manager.lock()
    {
        let _ = mgr.play(engine.win_sound.clone());
    }
}
