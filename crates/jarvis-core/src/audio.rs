mod kira;
mod rodio;

use once_cell::sync::OnceCell;
use std::path::PathBuf;

use crate::config::structs::AudioType;
use crate::{config, DB, SOUND_DIR};

static AUDIO_TYPE: OnceCell<AudioType> = OnceCell::new();

pub fn init() -> Result<(), ()> {
    // set default audio type
    // @TODO. Make it configurable?
    let _ = AUDIO_TYPE.set(config::DEFAULT_AUDIO_TYPE); // it is set already on a second try

    // load given audio backend
    match AUDIO_TYPE.get().unwrap() {
        AudioType::Rodio => {
            // Init Rodio
            info!("Initializing Rodio audio backend.");

            match rodio::init() {
                Ok(_) => {
                    info!("Successfully initialized Rodio audio backend.");
                }
                Err(()) => {
                    error!("Failed to initialize Rodio audio backend.");

                    return Err(());
                }
            }
        }
        AudioType::Kira => {
            // Init Kira
            info!("Initializing Kira audio backend.");

            match kira::init() {
                Ok(_) => {
                    info!("Successfully initialized Kira audio backend.");
                }
                Err(_msg) => {
                    error!("Failed to initialize Kira audio backend.");

                    return Err(());
                }
            }
        }
    }

    Ok(())
}

pub fn play_sound(filename: &PathBuf) {
    let audio_type = match AUDIO_TYPE.get() {
        Some(t) => t,
        None => {
            warn!("Audio not initialized, cannot play: {}", filename.display());
            return;
        }
    };
    
    info!("Playing {}", filename.display());

    match audio_type {
        AudioType::Rodio => {
            rodio::play_sound(filename, true);
        }
        AudioType::Kira => kira::play_sound(filename, decibels()),
    }
}

// 0-100, from the settings. The ear hears a half of the scale as about a half of the loudness
fn decibels() -> f32 {
    let percent = DB.get().map_or(config::DEFAULT_SOUND_VOLUME, |db| db.read().sound_volume);
    if percent == 0 { -60.0 } else { 40.0 * (f32::from(percent) / 100.0).log10() }
}

// the volume is changed while he is speaking
pub fn volume_changed() {
    if let Some(AudioType::Kira) = AUDIO_TYPE.get() {
        kira::set_volume(decibels());
    }
}

pub fn stop() {
    if let Some(AudioType::Kira) = AUDIO_TYPE.get() {
        kira::stop();
    }
}

// how long the assistant will still be talking
pub fn remaining() -> std::time::Duration {
    match AUDIO_TYPE.get() {
        Some(AudioType::Kira) => kira::remaining(),
        _ => std::time::Duration::ZERO, // rodio waits for the end itself
    }
}

pub fn get_sound_directory() -> Option<PathBuf> {
    let db = DB.get()?;

    let voice_path = {
        let s = db.read();
        SOUND_DIR.join(&s.voice)
    };

    match voice_path.exists() {
        true => Some(voice_path),
        _ => {
            error!("No sounds folder found. Search path - {:?}", voice_path);
            None
        }
    }
}
