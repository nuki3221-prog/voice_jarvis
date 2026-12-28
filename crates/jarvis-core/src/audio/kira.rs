use once_cell::sync::OnceCell;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

// use kira::{
//     manager::{backend::DefaultBackend, AudioManager, AudioManagerSettings},
//     sound::static_sound::{StaticSoundData, StaticSoundSettings},
// };

use kira::{
    AudioManager, AudioManagerSettings, Decibels, DefaultBackend, Tween,
    sound::static_sound::{StaticSoundData, StaticSoundHandle},
};

static MANAGER: OnceCell<Mutex<AudioManager>> = OnceCell::new();
// the sound being played and when it ends
static CURRENT: Mutex<Option<(StaticSoundHandle, Instant)>> = Mutex::new(None);
static STARTED: Mutex<Option<Instant>> = Mutex::new(None);

// when the last sound began
pub fn started() -> Option<Instant> {
    STARTED.lock().ok().and_then(|at| *at)
}

pub fn remaining() -> Duration {
    CURRENT.lock().ok()
        .and_then(|current| current.as_ref().map(|(_, end)| end.saturating_duration_since(Instant::now())))
        .unwrap_or_default()
}

pub fn stop() {
    if let Some((mut sound, _)) = CURRENT.lock().ok().and_then(|mut current| current.take()) {
        sound.stop(Tween::default());
    }
}

pub fn set_volume(decibels: f32) {
    if let Some((sound, _)) = CURRENT.lock().ok().as_mut().and_then(|current| current.as_mut()) {
        sound.set_volume(Decibels(decibels), Tween::default());
    }
}

pub fn init() -> Result<(), ()> {
    if MANAGER.get().is_some() {
        return Ok(());
    }  // already initialized

    // Create an audio manager. This plays sounds and manages resources.
    match AudioManager::<DefaultBackend>::new(AudioManagerSettings::default()) {
        Ok(manager) => {
            // store
            MANAGER.set(Mutex::new(manager)).ok();

            // success
            Ok(())
        }
        Err(msg) => {
            error!("Failed to initialize audio stream.\nError details: {}", msg);

            // failed
            Err(())
        }
    }
}

// @TODO. Cache sounds in memory? With a pool of a certain size, for instance.
pub fn play_sound(filename: &PathBuf, decibels: f32) {
    // load the file
    match StaticSoundData::from_file(filename) {
        Ok(sound_data) => {
            let end = Instant::now() + sound_data.duration();

            // play it (non-blocking)
            if let Some(manager) = MANAGER.get() {
                if let Ok(mut audio_manager) = manager.lock() {
                    match audio_manager.play(sound_data.volume(Decibels(decibels))) {
                        Ok(handle) => {
                            if let Ok(mut at) = STARTED.lock() {
                                *at = Some(Instant::now());
                            }
                            // a new line interrupts the old one, two voices at once are a mess
                            let old = CURRENT.lock().ok().and_then(|mut c| c.replace((handle, end)));
                            if let Some((mut old, _)) = old {
                                old.stop(Tween::default());
                            }
                        }
                        Err(e) => warn!("Failed to play sound: {}", e),
                    }
                }
            } else {
                warn!("Audio manager not initialized");
            }
        }
        Err(err) => {
            warn!("Cannot find sound file: {} (err: {})", filename.display(), err);
        }
    }
}