// Is the computer playing anything now: a film, music, a game?
//
// The mixer of Windows is asked, session by session, on every connected output. The microphone and the noise
// of the room are not looked at. Not counted: this process, the sounds of Windows itself, a program that is
// silent now, and Voicemeeter: it only passes the sound of others on.
//
// JARVIS_PLAYBACK=on / off: pretend, for the checks

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use once_cell::sync::Lazy;

const PERIOD: Duration = Duration::from_millis(400);
// a pause between two words of a film is not silence
const STILL_PLAYING: Duration = Duration::from_secs(4);
// an announcement waits for a longer silence than that
pub const QUIET: Duration = Duration::from_secs(15);

static STARTED: Lazy<Instant> = Lazy::new(Instant::now);
// milliseconds since the start, plus one. 0: nothing was heard yet
static HEARD: AtomicU64 = AtomicU64::new(0);

fn pretended() -> Option<bool> {
    match std::env::var("JARVIS_PLAYBACK").ok()?.as_str() {
        "on" => Some(true),
        "off" => Some(false),
        _ => None,
    }
}

// the first look is taken before it returns
pub fn start() {
    Lazy::force(&STARTED);
    let (ready, wait) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut told = false;
        loop {
            match sources() {
                Ok(found) if !found.is_empty() => {
                    HEARD.store(STARTED.elapsed().as_millis() as u64 + 1, Ordering::Relaxed);
                }
                Err(e) if !told => {
                    told = true;
                    warn!("Cannot tell whether anything is playing: {}", e);
                }
                _ => {}
            }
            let _ = ready.send(());
            std::thread::sleep(PERIOD);
        }
    });
    let _ = wait.recv_timeout(Duration::from_secs(2));
}

// how long nothing has been playing
pub fn quiet_for() -> Duration {
    match (pretended(), HEARD.load(Ordering::Relaxed)) {
        (Some(true), _) => Duration::ZERO,
        (Some(false), _) | (_, 0) => Duration::MAX,
        (_, heard) => STARTED.elapsed().saturating_sub(Duration::from_millis(heard - 1)),
    }
}

pub fn playing() -> bool {
    quiet_for() < STILL_PLAYING
}

// programs that are making a sound right now
#[cfg(not(windows))]
pub fn sources() -> Result<Vec<String>, String> {
    Ok(Vec::new())
}

#[cfg(windows)]
pub fn sources() -> Result<Vec<String>, String> {
    windows_sources().map_err(|e| e.to_string())
}

#[cfg(windows)]
fn windows_sources() -> windows::core::Result<Vec<String>> {
    use windows::{core::Interface, Win32::{Foundation::S_OK, Media::Audio::{Endpoints::IAudioMeterInformation, *}, System::Com::*}};
    // the quietest sound that counts, of 1
    const AUDIBLE: f32 = 0.001;

    let mut found = Vec::new();
    unsafe {
        // a second call in the same thread does nothing
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let devices = all.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        for i in 0..devices.GetCount()? {
            // a device may disappear at any moment, the others still matter
            let Ok(manager) = devices.Item(i).and_then(|d| d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)) else { continue };
            let Ok(sessions) = manager.GetSessionEnumerator() else { continue };
            for n in 0..sessions.GetCount().unwrap_or(0) {
                let Ok(session) = sessions.GetSession(n).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
                if session.GetState() != Ok(AudioSessionStateActive) || session.IsSystemSoundsSession() == S_OK {
                    continue;
                }
                let peak = session.cast::<IAudioMeterInformation>().and_then(|m| m.GetPeakValue()).unwrap_or(0.0);
                let pid = session.GetProcessId().unwrap_or(0);
                // a film that was made quiet for a command is still playing
                if peak < AUDIBLE * crate::duck::scale() || pid == std::process::id() {
                    continue;
                }
                let name = program(pid);
                if !name.to_lowercase().starts_with("voicemeeter") {
                    found.push(name);
                }
            }
        }
    }
    found.sort();
    found.dedup();
    Ok(found)
}

#[cfg(windows)]
pub(crate) fn program(pid: u32) -> String {
    use windows::{core::PWSTR, Win32::{Foundation::CloseHandle, System::Threading::*}};
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return pid.to_string() };
        let mut buffer = [0u16; 1024];
        let mut length = buffer.len() as u32;
        let known = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buffer.as_mut_ptr()), &mut length).is_ok();
        let _ = CloseHandle(process);
        let path = String::from_utf16_lossy(&buffer[..length as usize]);
        if known { path.rsplit('\\').next().unwrap_or_default().to_string() } else { pid.to_string() }
    }
}
