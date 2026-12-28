use parking_lot::Mutex;
use pv_recorder::{PvRecorder, PvRecorderBuilder};

static RECORDER: Mutex<Option<PvRecorder>> = Mutex::new(None);
// about 8 seconds
pub const BUFFERED_FRAMES: i32 = 250;

// The crate looks for its library in the cargo build folder (path fixed at compile time).
// Prefer the copy next to the program, so the program works without the sources.
fn builder(frame_length: i32) -> PvRecorderBuilder {
    let builder = PvRecorderBuilder::new(frame_length);
    let bundled = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("libpv_recorder.dll")))
        .filter(|path| path.is_file());

    match bundled {
        Some(path) => {
            keep_loaded(&path);
            builder.library_path(&path)
        }
        None => builder,
    }
}

// The crate unloads the library together with the recorder, while a thread of the library
// may still be running: the process crashes. One more reference keeps it in memory
#[cfg(windows)]
fn keep_loaded(path: &std::path::Path) {
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "kernel32")]
    extern "system" {
        fn LoadLibraryW(name: *const u16) -> *mut std::ffi::c_void;
    }

    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let name: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        // SAFETY: the name ends with a zero, the handle is kept on purpose
        if unsafe { LoadLibraryW(name.as_ptr()) }.is_null() {
            warn!("The microphone library cannot be loaded: {}", path.display());
        }
    });
}

#[cfg(not(windows))]
fn keep_loaded(_: &std::path::Path) {}

// opens the microphone, instead of the one that was open before
pub fn init_microphone(device_index: i32, frame_length: u32) -> bool {
    let mut recorder = RECORDER.lock();
    *recorder = None; // the old one has to let the device go first

    // he works out a phrase and starts a program in the same thread: what is said meanwhile waits here
    match builder(frame_length as i32).device_index(device_index).buffered_frames_count(BUFFERED_FRAMES).init() {
        Ok(pv) => {
            *recorder = Some(pv);
            true
        }
        Err(msg) => {
            error!("Failed to initialize pvrecorder.\nError details: {:?}", msg);
            false
        }
    }
}

// false: the microphone is gone, it was unplugged or is out of charge
pub fn read_microphone(frame_buffer: &mut [i16]) -> bool {
    match RECORDER.lock().as_ref().map(|recorder| recorder.read()) {
        Some(Ok(frame)) if frame.len() == frame_buffer.len() => {
            frame_buffer.copy_from_slice(&frame);
            true
        }
        _ => false,
    }
}

pub fn start_recording() -> Result<(), ()> {
    match RECORDER.lock().as_ref().map(|recorder| recorder.start()) {
        Some(Ok(_)) => {
            info!("START recording from microphone ...");
            Ok(())
        }
        Some(Err(msg)) => {
            error!("Failed to START audio recording: {}", msg);
            Err(())
        }
        None => Err(()),
    }
}

// the device stops by itself, as when a headset is switched off
pub fn break_it() {
    if let Some(recorder) = RECORDER.lock().as_ref() {
        recorder.stop().ok();
    }
}

pub fn stop_recording() -> Result<(), ()> {
    match RECORDER.lock().take().map(|recorder| recorder.stop()) {
        Some(Err(msg)) => {
            error!("Failed to STOP audio recording: {}", msg);
            Err(())
        }
        _ => Ok(()),
    }
}

pub fn list_audio_devices() -> Vec<String> {
    let audio_devices = builder(512).get_available_devices();
    match audio_devices {
        Ok(audio_devices) => audio_devices,
        Err(err) => {
            error!("Failed to get audio devices: {}", err);
            Vec::new()
        },
    }
}

pub fn get_audio_device_name(idx: i32) -> String {
    if idx == -1 {
        return String::from("System Default");
    }

    let audio_devices = list_audio_devices();
    let mut first_device: String = String::new();

    for (_idx, device) in audio_devices.iter().enumerate() {
        if idx as usize == _idx {
            return device.to_string();
        }

        if _idx == 0 {
            first_device = device.to_string()
        }
    }

    // return first device as default, if none were matched
    first_device
}
