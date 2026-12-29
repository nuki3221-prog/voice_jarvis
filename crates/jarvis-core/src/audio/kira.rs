use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

// use kira::{
//     manager::{backend::DefaultBackend, AudioManager, AudioManagerSettings},
//     sound::static_sound::{StaticSoundData, StaticSoundSettings},
// };

use kira::{
    AudioManager, AudioManagerSettings, Decibels, DefaultBackend, Tween,
    backend::Backend,
    sound::static_sound::{StaticSoundData, StaticSoundHandle},
};

static MANAGER: Mutex<Option<AudioManager>> = Mutex::new(None);
// A line that has not moved by then goes nowhere. When the output is changed at a bad moment, the thread of kira
// that opens the new one dies, and everything after it is played into nothing without a single error
const MOVES_WITHIN: Duration = Duration::from_millis(700);
const REOPENINGS: u32 = 3;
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
    if MANAGER.lock().is_ok_and(|m| m.is_some()) {
        return Ok(());
    } // already initialized
    open()
}

// a new manager on the default output of this moment
fn open() -> Result<(), ()> {
    match AudioManager::<DefaultBackend>::new(AudioManagerSettings::default()) {
        Ok(manager) => {
            let old = MANAGER.lock().map_err(|_| ())?.replace(manager);
            drop(old);
            Ok(())
        }
        Err(msg) => {
            error!("Failed to initialize audio stream.\nError details: {}", msg);
            Err(())
        }
    }
}

// @TODO. Cache sounds in memory? With a pool of a certain size, for instance.
pub fn play_sound(filename: &PathBuf, decibels: f32) {
    // load the file
    match StaticSoundData::from_file(filename) {
        Ok(sound_data) => {
            let sound = sound_data.volume(Decibels(decibels));
            if let Some(end) = play(&sound).or_else(|| open().ok().and_then(|_| play(&sound))) {
                std::thread::spawn(move || watch(sound, end));
            }
        }
        Err(err) => {
            warn!("Cannot find sound file: {} (err: {})", filename.display(), err);
        }
    }
}

// returns when it will end, that is also its name
fn play(sound: &StaticSoundData) -> Option<Instant> {
    let mut manager = MANAGER.lock().ok()?;
    let Some(manager) = manager.as_mut() else {
        warn!("Audio manager not initialized");
        return None;
    };
    match manager.play(sound.clone()) {
        Ok(handle) => {
            let end = Instant::now() + sound.duration();
            if let Ok(mut at) = STARTED.lock() {
                *at = Some(Instant::now());
            }
            // a new line interrupts the old one, two voices at once are a mess
            let old = CURRENT.lock().ok().and_then(|mut c| c.replace((handle, end)));
            if let Some((mut old, _)) = old {
                old.stop(Tween::default());
            }
            Some(end)
        }
        Err(e) => {
            warn!("Failed to play sound: {}", e);
            None
        }
    }
}

// the line is really heard, or the output is opened again and the line begins anew
fn watch(sound: StaticSoundData, mut end: Instant) {
    for _ in 0..REOPENINGS {
        std::thread::sleep(MOVES_WITHIN.min(sound.duration() / 2));
        // another line was begun, or this one was stopped
        let Some(position) = CURRENT.lock().ok().and_then(|c| c.as_ref().filter(|(_, e)| *e == end).map(|(s, _)| s.position())) else { return };
        if position > 0.0 {
            return;
        }
        warn!("The sound does not go anywhere, opening the output again");
        if open().is_ok() {
            match play(&sound) {
                Some(again) => end = again,
                None => return,
            }
        }
    }
}

// for a check: is the current line moving
pub fn position() -> f64 {
    CURRENT.lock().ok().and_then(|c| c.as_ref().map(|(s, _)| s.position())).unwrap_or(0.0)
}

// for a check: the same as when the thread of kira is dead, nothing takes the sound any more
pub fn lose_output() {
    if let Ok(mut manager) = MANAGER.lock() {
        if let Some(manager) = manager.as_mut() {
            if let Ok((idle, _)) = DefaultBackend::setup(Default::default(), 128) {
                *manager.backend_mut() = idle;
            }
        }
    }
}
