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
    play_lower(filename, 0.0);
}

// quieter than usual by that many decibels. Ten of them sound like a half of the loudness
pub fn play_lower(filename: &PathBuf, lower: f32) {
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
        AudioType::Kira => kira::play_sound(filename, decibels() - lower),
    }
}

// a rehearsal: he is silent, but takes as long as he would talk
static SILENT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn be_silent() {
    SILENT.store(true, std::sync::atomic::Ordering::SeqCst);
}

// 0-100, from the settings. The ear hears a half of the scale as about a half of the loudness
fn decibels() -> f32 {
    let percent = DB.get().map_or(config::DEFAULT_SOUND_VOLUME, |db| db.read().sound_volume);
    if percent == 0 || SILENT.load(std::sync::atomic::Ordering::SeqCst) { -60.0 } else { 40.0 * (f32::from(percent) / 100.0).log10() }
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

// the output from the settings, empty: the usual one of Windows
fn chosen_output() -> String {
    let checked = CHECKED.lock().map(|name| name.clone()).unwrap_or_default();
    checked.unwrap_or_else(|| DB.get().map(|db| db.read().sound_output.clone()).unwrap_or_default())
}

pub fn outputs() -> Vec<String> {
    kira::outputs()
}

// where he speaks, and the chosen output if it is not connected
pub fn output_state() -> (Option<String>, Option<String>) {
    let chosen = chosen_output();
    let missing = (!chosen.is_empty() && !kira::outputs().contains(&chosen)).then_some(chosen);
    (kira::using(), missing)
}

// in place of the settings, for a check
static CHECKED: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

// "--check-sound": is a line heard after its output was lost. Without a sound
pub fn check(file: &PathBuf) -> Result<(), String> {
    let wait = || std::thread::sleep(std::time::Duration::from_millis(1500));
    be_silent();
    init().map_err(|_| "No sound")?;
    play_sound(file);
    wait();
    println!("usual: {:.1} s are played", kira::position());
    kira::lose_output();
    play_sound(file);
    std::thread::sleep(std::time::Duration::from_millis(400));
    println!("the output is lost: {:.1} s", kira::position());
    wait();
    println!("later: {:.1} s", kira::position());
    let heard = kira::position() > 0.0;
    println!("{:?}, all: {:?}", kira::using(), kira::outputs());
    // the choice is changed in the middle of a line, and back
    for name in kira::outputs().into_iter().chain(["no such output".to_string(), String::new()]) {
        play_sound(file);
        let first = kira::using();
        if let Ok(mut checked) = CHECKED.lock() {
            *checked = Some(name.clone());
        }
        std::thread::sleep(std::time::Duration::from_millis(1900));
        println!("chosen {:?}: {:?} -> {:?}, {:.1} s are played", name, first, kira::using(), kira::position());
    }
    if heard { Ok(()) } else { Err("It stays silent".into()) }
}

// how long the assistant will still be talking
pub fn remaining() -> std::time::Duration {
    match AUDIO_TYPE.get() {
        Some(AudioType::Kira) => kira::remaining(),
        _ => std::time::Duration::ZERO, // rodio waits for the end itself
    }
}

// when he began to say the last line
pub fn started() -> Option<std::time::Instant> {
    match AUDIO_TYPE.get() {
        Some(AudioType::Kira) => kira::started(),
        _ => None,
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
