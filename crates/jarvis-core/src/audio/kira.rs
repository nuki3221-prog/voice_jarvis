use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait};
use kira::{
    AudioManager, AudioManagerSettings, Decibels, DefaultBackend, Tween,
    backend::{Backend, cpal::CpalBackendSettings},
    sound::static_sound::{StaticSoundData, StaticSoundHandle},
};

// Where he speaks: the output chosen in the settings, or the usual one of Windows.
//
// Kira follows the usual output by itself, but not reliably: it stayed on the old one, and when the change came at a
// bad moment, its thread died and everything was played into nothing without a single error. So the output is always
// named to it, and whether it is still the right one and the line really goes on is watched here.
struct Output {
    manager: AudioManager,
    name: String,
}

static OUTPUT: Mutex<Option<Output>> = Mutex::new(None);
// the sound being played and when it ends
static CURRENT: Mutex<Option<(StaticSoundHandle, Instant)>> = Mutex::new(None);
static STARTED: Mutex<Option<Instant>> = Mutex::new(None);

const LOOK: Duration = Duration::from_millis(600);
// a line that stands still this many times in a row will not go on
const REOPENINGS: u32 = 3;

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
    if using().is_some() {
        return Ok(());
    } // already initialized
    open()
}

// names of all outputs that are connected now
pub fn outputs() -> Vec<String> {
    let mut names: Vec<String> = cpal::default_host().output_devices().map(|all| all.filter_map(|d| d.name().ok()).collect()).unwrap_or_default();
    names.sort();
    names.dedup();
    names
}

pub fn using() -> Option<String> {
    OUTPUT.lock().ok()?.as_ref().map(|output| output.name.clone())
}

// the chosen one is not connected: the usual one, it is better than silence
fn wanted() -> Option<(cpal::Device, String)> {
    let host = cpal::default_host();
    let chosen = super::chosen_output();
    let found = if chosen.is_empty() { None } else { host.output_devices().ok().and_then(|mut all| all.find(|d| d.name().is_ok_and(|name| name == chosen))) };
    let device = found.or_else(|| host.default_output_device())?;
    let name = device.name().ok()?;
    Some((device, name))
}

fn moved() -> bool {
    wanted().is_some_and(|(_, name)| using().is_none_or(|now| now != name))
}

fn open() -> Result<(), ()> {
    let Some((device, name)) = wanted() else {
        error!("There is no output for the sound");
        return Err(());
    };
    let backend_settings = CpalBackendSettings { device: Some(device), config: None };
    match AudioManager::<DefaultBackend>::new(AudioManagerSettings { backend_settings, ..Default::default() }) {
        Ok(manager) => {
            info!("Speaking through {}", name);
            let old = OUTPUT.lock().map_err(|_| ())?.replace(Output { manager, name });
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
    let sound = match StaticSoundData::from_file(filename) {
        Ok(sound) => sound.volume(Decibels(decibels)),
        Err(err) => {
            warn!("Cannot find sound file: {} (err: {})", filename.display(), err);
            return;
        }
    };
    if moved() {
        let _ = open();
    }
    if let Some(end) = play(&sound, 0.0).or_else(|| open().ok().and_then(|_| play(&sound, 0.0))) {
        std::thread::spawn(move || watch(sound, end));
    }
}

// returns when it will end, that is also its name
fn play(sound: &StaticSoundData, from: f64) -> Option<Instant> {
    let mut output = OUTPUT.lock().ok()?;
    let Some(output) = output.as_mut() else {
        warn!("Audio manager not initialized");
        return None;
    };
    match output.manager.play(sound.start_position(from)) {
        Ok(handle) => {
            let end = Instant::now() + sound.duration().saturating_sub(Duration::from_secs_f64(from.max(0.0)));
            if from == 0.0 {
                if let Ok(mut at) = STARTED.lock() {
                    *at = Some(Instant::now());
                }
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

// while the line is said: does it go on, and is it said where it should be
fn watch(sound: StaticSoundData, mut end: Instant) {
    let (mut before, mut stuck) = (0.0, 0);
    loop {
        // the last moments are not worth it, and a finished line stands still too
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() || (left < LOOK && before > 0.0) {
            return;
        }
        std::thread::sleep(LOOK.min(left / 2));
        // another line was begun, or this one was stopped
        let Some(position) = CURRENT.lock().ok().and_then(|c| c.as_ref().filter(|(_, e)| *e == end).map(|(s, _)| s.position())) else { return };
        let stands = position <= before;
        if stands {
            stuck += 1;
            if stuck > REOPENINGS {
                warn!("The sound does not go on, giving up");
                return;
            }
            warn!("The sound does not go on, opening the output again");
        } else if !moved() {
            before = position;
            continue;
        }
        if open().is_ok() {
            // from the place where it was heard last
            match play(&sound, before.max(position)) {
                Some(again) => end = again,
                None => return,
            }
            // the new one has not begun yet
            before = before.max(position);
        }
    }
}

// for a check: is the current line moving
pub fn position() -> f64 {
    CURRENT.lock().ok().and_then(|c| c.as_ref().map(|(s, _)| s.position())).unwrap_or(0.0)
}

// for a check: the same as when the thread of kira is dead, nothing takes the sound any more
pub fn lose_output() {
    if let Ok(mut output) = OUTPUT.lock() {
        if let (Some(output), Ok((idle, _))) = (output.as_mut(), DefaultBackend::setup(Default::default(), 128)) {
            *output.manager.backend_mut() = idle;
        }
    }
}
