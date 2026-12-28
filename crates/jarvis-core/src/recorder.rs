mod pvrecorder;

// mod cpal;
// mod portaudio;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use once_cell::sync::OnceCell;
use parking_lot::Mutex;

use crate::{config, config::structs::RecorderType, db::SettingsManager, ipc::{self, IpcEvent}, DB};

static RECORDER_TYPE: OnceCell<RecorderType> = OnceCell::new();
static FRAME_LENGTH: OnceCell<u32> = OnceCell::new();

pub fn init() -> Result<(), ()> {
    // set default recorder type
    // @TODO. Make it configurable?
    let _ = RECORDER_TYPE.set(config::DEFAULT_RECORDER_TYPE); // it is set already on a second try

    // some info
    info!("Loading recorder ...");
    info!("Available audio_devices are:\n{:?}", get_audio_devices());

    // load given recorder
    match RECORDER_TYPE.get().unwrap() {
        RecorderType::PvRecorder => {
            // Init Pv Recorder
            info!("Initializing PvRecorder recording backend.");
            let _ = FRAME_LENGTH.set(512u32); // pvrecorder requires frame buffer of 512
            remember_microphone();
            open()?;
        }
        RecorderType::PortAudio => {
            // Init PortAudio
            info!("Initializing PortAudio recording backend");
            todo!();
            // match portaudio::init_microphone(get_selected_microphone_index(), FRAME_LENGTH.load(Ordering::SeqCst)) {
            //     false => {
            //         // Switch to PortAudio recorder
            //         error!("PortAudio audio backend failed.");
            //     },
            //     _ => ()
            // }
        }
        RecorderType::Cpal => {
            // Init CPAL
            info!("Initializing CPAL recording backend");
            todo!();
            // match cpal::init_microphone(get_selected_microphone_index(), FRAME_LENGTH.load(Ordering::SeqCst)) {
            //     false => {
            //         // Switch to CPAL recorder
            //         error!("CPAL audio backend failed.");
            //     },
            //     _ => ()
            // }
        }
    }

    Ok(())
}

// how much of what was said the microphone keeps while nobody reads it
pub const KEPT: Duration = Duration::from_secs(8);

// a recording in place of the microphone, for a rehearsal: (samples, how many are read, when it began)
static INSTEAD: OnceCell<(Vec<i16>, Mutex<usize>, Instant)> = OnceCell::new();

pub fn read_from(samples: Vec<i16>) {
    let _ = RECORDER_TYPE.set(config::DEFAULT_RECORDER_TYPE);
    let _ = INSTEAD.set((samples, Mutex::new(0), Instant::now()));
}

// at the speed of a real microphone. After the end there is silence
fn read_recording((samples, at, began): &(Vec<i16>, Mutex<usize>, Instant), frame_buffer: &mut [i16]) {
    let mut at = at.lock();
    let due = *began + FRAME * (*at / frame_buffer.len()) as u32 + FRAME;
    std::thread::sleep(due.saturating_duration_since(Instant::now()));
    for (i, sample) in frame_buffer.iter_mut().enumerate() {
        *sample = samples.get(*at + i).copied().unwrap_or(0);
    }
    *at += frame_buffer.len();
}

pub fn recording_is_over() -> bool {
    INSTEAD.get().is_some_and(|(samples, at, _)| *at.lock() >= samples.len())
}

pub fn read_microphone(frame_buffer: &mut [i16]) {
    if let Some(recording) = INSTEAD.get() {
        return read_recording(recording, frame_buffer);
    }
    match RECORDER_TYPE.get().unwrap() {
        RecorderType::PvRecorder => {
            if !pvrecorder::read_microphone(frame_buffer) {
                frame_buffer.fill(0);
                lost();
            } else if RETURNED.swap(false, Ordering::SeqCst) {
                info!("The chosen microphone is back");
                reopen();
            }
        }
        RecorderType::PortAudio => {
            todo!();
            // portaudio::read_microphone(frame_buffer);
        }
        RecorderType::Cpal => {
            // cpal::read_microphone(frame_buffer);
            panic!("Cpal should be used via callback assignment");
        }
    }
}

pub fn start_recording() -> Result<(), ()> {
    if INSTEAD.get().is_some() {
        return Ok(());
    }
    match RECORDER_TYPE.get().unwrap() {
        RecorderType::PvRecorder => {
            return pvrecorder::start_recording();
        }
        RecorderType::PortAudio => {
            todo!();
            // portaudio::start_recording(get_selected_microphone_index(), FRAME_LENGTH.load(Ordering::SeqCst));
        }
        RecorderType::Cpal => {
            todo!();
            // cpal::start_recording(get_selected_microphone_index(), FRAME_LENGTH.load(Ordering::SeqCst));
        }
    }
}

pub fn stop_recording() -> Result<(), ()> {
    match RECORDER_TYPE.get().unwrap() {
        RecorderType::PvRecorder => pvrecorder::stop_recording(),
        RecorderType::PortAudio => {
            todo!();
            // portaudio::stop_recording();
        }
        RecorderType::Cpal => {
            todo!();
            // cpal::stop_recording();
        }
    }
}

// Headsets get switched off and on. Their numbers change then, so the name is what counts.
// While the chosen microphone is away, the default one of Windows is used.

const FRAME: Duration = Duration::from_millis(32);
const RETRY: Duration = Duration::from_secs(2);
const LOOK_FOR_IT: Duration = Duration::from_secs(5);

static STATE: Mutex<State> = Mutex::new(State { using: String::new(), missing: String::new(), next_try: None });
static RETURNED: AtomicBool = AtomicBool::new(false);
static WATCHING: AtomicBool = AtomicBool::new(false);

struct State {
    // empty: there is no microphone at all
    using: String,
    // the chosen one, if it is not connected
    missing: String,
    next_try: Option<Instant>,
}

// (the microphone in use, the chosen one that is missing), both may be empty
pub fn state() -> (String, String) {
    let state = STATE.lock();
    (state.using.clone(), state.missing.clone())
}

fn report(using: String, missing: String) {
    {
        let mut state = STATE.lock();
        if state.using == using && state.missing == missing {
            return;
        }
        state.using = using.clone();
        state.missing = missing.clone();
    }
    ipc::send(IpcEvent::Microphone { using, missing });
}

// where the chosen microphone is now. Ok(-1): the default one is chosen, Err: it is not connected
fn choose(name: &str, index: i32, devices: &[String]) -> Result<i32, ()> {
    let at = usize::try_from(index).ok();
    match at {
        None => Ok(-1),
        // two microphones may have the same name
        Some(at) if name.is_empty() || devices.get(at).is_some_and(|d| d == name) => {
            if at < devices.len() { Ok(index) } else { Err(()) }
        }
        Some(_) => devices.iter().position(|d| d == name).map(|i| i as i32).ok_or(()),
    }
}

fn chosen() -> (String, i32) {
    let settings = DB.get().unwrap().read();
    (settings.microphone_name.clone(), settings.microphone)
}

// settings saved before the name was kept
fn remember_microphone() {
    let (name, index) = chosen();
    if !name.is_empty() || index < 0 {
        return;
    }
    if let Some(name) = get_audio_devices().get(index as usize) {
        let settings = SettingsManager::from_arc(Arc::clone(DB.get().unwrap()));
        if let Err(e) = settings.write("microphone_name", name) {
            warn!("The name of the microphone is not saved: {}", e);
        }
    }
}

fn open() -> Result<(), ()> {
    let (name, index) = chosen();
    let devices = get_audio_devices();
    let (index, missing) = match choose(&name, index, &devices) {
        Ok(index) => (index, String::new()),
        Err(()) => (-1, if name.is_empty() { format!("№{}", index + 1) } else { name }),
    };
    let opened = !devices.is_empty() && pvrecorder::init_microphone(index, *FRAME_LENGTH.get().unwrap());
    if !missing.is_empty() && !WATCHING.swap(true, Ordering::SeqCst) {
        std::thread::spawn(watch);
    }
    if !opened {
        report(String::new(), missing);
        return Err(());
    }
    let using = get_audio_device_name(index);
    info!("Listening to microphone ({}): {}{}", index, using,
        if missing.is_empty() { String::new() } else { format!(", because '{}' is not connected", missing) });
    report(using, missing);
    Ok(())
}

fn reopen() {
    if open().and_then(|_| pvrecorder::start_recording()).is_err() {
        STATE.lock().next_try = Some(Instant::now() + RETRY);
    }
}

// a frame could not be read
fn lost() {
    std::thread::sleep(FRAME); // the callers count time in frames
    let due = {
        let mut state = STATE.lock();
        match state.next_try {
            None => {
                warn!("The microphone does not answer, connecting again");
                state.next_try = Some(Instant::now() + RETRY);
                true
            }
            Some(at) if Instant::now() >= at => {
                state.next_try = Some(Instant::now() + RETRY);
                true
            }
            _ => false,
        }
    };
    if due && open().and_then(|_| pvrecorder::start_recording()).is_ok() {
        info!("The microphone works again");
        STATE.lock().next_try = None;
    }
}

// asking Windows for the list takes time, so not in the thread that listens
fn watch() {
    loop {
        std::thread::sleep(LOOK_FOR_IT);
        let (name, index) = chosen();
        if choose(&name, index, &get_audio_devices()).is_ok() {
            WATCHING.store(false, Ordering::SeqCst);
            RETURNED.store(true, Ordering::SeqCst);
            return;
        }
    }
}

pub fn get_audio_devices() -> Vec<String> {
    match RECORDER_TYPE.get() {
        Some(RecorderType::PvRecorder) => pvrecorder::list_audio_devices(),
        Some(RecorderType::PortAudio) => {
            todo!();
        }
        Some(RecorderType::Cpal) => {
            todo!();
        }
        None => {
            // not initialized yet, default to pvrecorder
            pvrecorder::list_audio_devices()
        }
    }
}

pub fn get_audio_device_name(idx: i32) -> String {
    match RECORDER_TYPE.get() {
        Some(RecorderType::PvRecorder) => pvrecorder::get_audio_device_name(idx),
        Some(RecorderType::PortAudio) => {
            todo!();
        }
        Some(RecorderType::Cpal) => {
            todo!();
        }
        None => {
            // not initialized yet, default to pvrecorder
            pvrecorder::get_audio_device_name(idx)
        }
    }
}

// "--check-mic": is the microphone heard again after it was lost? Three times in a row
pub fn check() -> Result<(), String> {
    init().map_err(|_| "there is no microphone")?;
    start_recording().map_err(|_| "the microphone does not start")?;
    let mut frame = [0i16; 512];
    let mut hears = || (0..150).any(|_| {
        read_microphone(&mut frame);
        frame.iter().any(|sample| *sample != 0)
    });
    if !hears() {
        return Err("the microphone is silent".into());
    }
    println!("{:?}", state());
    for _ in 0..3 {
        pvrecorder::break_it();
        let start = Instant::now();
        if !hears() {
            return Err("it did not come back".into());
        }
        println!("back in {} ms", start.elapsed().as_millis());
    }
    stop_recording().map_err(|_| "it does not stop".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_microphone_is_found_by_its_name() {
        let list = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        let both = list(&["Webcam", "Headset"]);

        assert_eq!(choose("", -1, &both), Ok(-1));
        assert_eq!(choose("Headset", 1, &both), Ok(1));
        assert_eq!(choose("Headset", 1, &list(&["Headset", "Webcam"])), Ok(0));
        assert_eq!(choose("Headset", 1, &list(&["Webcam", "Virtual"])), Err(()));
        assert_eq!(choose("Headset", 1, &list(&["Headset", "Headset"])), Ok(1));
        assert_eq!(choose("", 1, &both), Ok(1));
        assert_eq!(choose("", 5, &both), Err(()));
    }
}
