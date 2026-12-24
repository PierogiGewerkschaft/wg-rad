use crate::config::AudioConfig;
use crate::state::AppState;
use bevy::prelude::*;
use kira::sound::static_sound::{StaticSoundData, StaticSoundSettings};
use kira::{AudioManager, DefaultBackend, Frame};
use std::f32::consts::PI;

pub struct AudioPlugin;

impl Plugin for AudioPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup_audio_data)
            .add_systems(OnEnter(AppState::ResultNormal), play_win_sound)
            .add_systems(OnEnter(AppState::ResultParty), play_win_sound);
    }
}

#[derive(Resource)]
pub struct AudioData {
    pub tick_sound: StaticSoundData,
    pub respin_sound: StaticSoundData,
    pub win_sound: StaticSoundData,
}

#[derive(Resource)]
pub struct AudioEngine {
    pub manager: AudioManager<DefaultBackend>,
}

/// Fills the sample buffer directly, so no audio file decoder has to ship with the app.
fn synthesize(duration: f32, generator: impl Fn(f32) -> f32) -> StaticSoundData {
    let sample_rate = 44100;
    let num_samples = (sample_rate as f32 * duration) as usize;
    StaticSoundData {
        sample_rate,
        frames: (0..num_samples)
            .map(|i| Frame::from_mono(generator(i as f32 / sample_rate as f32).clamp(-1.0, 1.0)))
            .collect(),
        settings: StaticSoundSettings::default(),
        slice: None,
    }
}

fn setup_audio_data(mut commands: Commands, config: Res<AudioConfig>) {
    let tick = synthesize(config.tick_duration, |t| {
        let env = (1.0 - t / config.tick_duration).powi(3);
        (t * config.tick_base_freq * 2.0 * PI).sin() * env * config.tick_volume
    });
    let respin = synthesize(config.respin_duration, |t| {
        let env = (1.0 - t / config.respin_duration).powi(2);
        let freq = config.respin_start_freq
            + (config.respin_end_freq - config.respin_start_freq) * (t / config.respin_duration);
        (t * freq * 2.0 * PI).sin() * env * config.respin_volume
    });
    let win = synthesize(config.win_duration, |t| {
        let env = (1.0 - t / config.win_duration).powi(2);
        let c = (t * 523.25 * 2.0 * PI).sin();
        let e = (t * 659.25 * 2.0 * PI).sin();
        let g = (t * 783.99 * 2.0 * PI).sin();
        let c_oct = (t * 1046.50 * 2.0 * PI).sin();
        ((c + e + g + c_oct) / 4.0) * env * config.win_volume
    });

    commands.insert_resource(AudioData {
        tick_sound: tick,
        respin_sound: respin,
        win_sound: win,
    });
}

pub fn play_tick(data: &AudioData, engine: &mut Option<ResMut<AudioEngine>>, velocity: f32) {
    if let Some(engine) = engine {
        let rate = (0.5 + (velocity as f64 / 25.0)).clamp(0.6, 1.8);
        let _ = engine
            .manager
            .play(data.tick_sound.clone().playback_rate(rate));
    }
}

pub fn play_respin(data: &AudioData, engine: &mut Option<ResMut<AudioEngine>>) {
    if let Some(engine) = engine {
        let _ = engine.manager.play(data.respin_sound.clone());
    }
}

fn play_win_sound(data: Res<AudioData>, engine: Option<ResMut<AudioEngine>>) {
    if let Some(mut engine) = engine {
        let _ = engine.manager.play(data.win_sound.clone());
    }
}
