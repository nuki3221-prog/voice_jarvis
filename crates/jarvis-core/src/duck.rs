// While a command is being given everything else on the computer is very quiet: the microphone hears the user, not the film.
//
// The level of each program in the mixer of Windows is lowered, on every connected output. The volume of the
// computer stays, so "громче" and "тише" work as usual, and his own answers sound as always.
// Not touched: Jarvis himself, the sounds of Windows, and Voicemeeter, which only passes the sound of others on.
//
// Windows remembers the level of a program for good. So what was lowered is written down first, and is returned
// even after a crash, or when a program that was closed meanwhile starts again.
//
// JARVIS_DUCK: how much is left, percent. 100: nothing is lowered

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::Duration;

use once_cell::sync::{Lazy, OnceCell};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

const LEFT_PERCENT: u32 = 10;
// something may begin to play in the middle of a command
const LOOK_AGAIN: Duration = Duration::from_millis(400);
// a program that was closed while it was quiet may come back
const LOOK_FOR_LOST: Duration = Duration::from_secs(2);
const FADE_STEP: Duration = Duration::from_millis(20);
const DOWN_STEPS: u32 = 4;
const UP_STEPS: u32 = 15;
// the mixer rounds
const NEAR: f32 = 0.005;
// programs that were never seen again
const MOST_LOST: usize = 40;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Lowered {
    id: String,
    was: f32,
    now: f32,
}

// one program in the mixer
struct Session {
    id: String,
    level: f32,
    playing: bool,
    #[cfg(windows)]
    volume: windows::Win32::Media::Audio::ISimpleAudioVolume,
}

enum Order {
    Quiet,
    Back,
    // answered when everything is as it was
    BackNow(Sender<()>),
}

static QUIET: AtomicBool = AtomicBool::new(false);
static ORDERS: OnceCell<Mutex<Sender<Order>>> = OnceCell::new();

fn left() -> f32 {
    static LEFT: Lazy<f32> = Lazy::new(|| {
        let percent = std::env::var("JARVIS_DUCK").ok().and_then(|s| s.trim().parse().ok()).unwrap_or(LEFT_PERCENT);
        percent.min(100) as f32 / 100.0
    });
    *LEFT
}

fn order(order: Order) {
    if let Some(orders) = ORDERS.get() {
        let _ = orders.lock().send(order);
    }
}

// `only`: programs with this in the name, for a check
pub fn start(file: Option<PathBuf>, only: Option<String>) {
    let (orders, inbox) = mpsc::channel();
    if ORDERS.set(Mutex::new(orders)).is_err() {
        return;
    }
    std::thread::spawn(move || {
        let mut lowered: Vec<Lowered> = file.as_ref().and_then(|f| std::fs::read(f).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let mut quiet = false;
        let mut told = false;
        loop {
            let order = if quiet {
                inbox.recv_timeout(LOOK_AGAIN)
            } else if !lowered.is_empty() {
                inbox.recv_timeout(LOOK_FOR_LOST)
            } else {
                inbox.recv().map_err(|_| RecvTimeoutError::Disconnected)
            };
            let mut waits = None;
            match order {
                Ok(Order::Quiet) => quiet = left() < 1.0,
                Ok(Order::Back) => quiet = false,
                Ok(Order::BackNow(done)) => {
                    quiet = false;
                    waits = Some(done);
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            QUIET.store(quiet, Ordering::Relaxed);
            if quiet || !lowered.is_empty() {
                match sessions(only.as_deref()) {
                    Ok(sessions) if quiet => {
                        let changes = lower(&mut lowered, &sessions, left());
                        if !changes.is_empty() {
                            // first on paper, then in the mixer
                            save(&file, &lowered);
                            fade(&sessions, &changes, DOWN_STEPS);
                        }
                    }
                    Ok(sessions) => {
                        let before = lowered.len();
                        let changes = give_back(&mut lowered, &sessions);
                        fade(&sessions, &changes, UP_STEPS);
                        if lowered.len() != before {
                            save(&file, &lowered);
                        }
                    }
                    Err(e) if !told => {
                        told = true;
                        warn!("Cannot make other programs quieter: {}", e);
                    }
                    Err(_) => {}
                }
            }
            if let Some(done) = waits {
                let _ = done.send(());
            }
        }
    });
}

// how much of the usual sound is left now
pub fn scale() -> f32 {
    if QUIET.load(Ordering::Relaxed) { left().max(0.05) } else { 1.0 }
}

pub fn quiet() {
    order(Order::Quiet);
}

pub fn back() {
    order(Order::Back);
}

// before the program ends
pub fn back_now() {
    let (done, wait) = mpsc::channel();
    order(Order::BackNow(done));
    let _ = wait.recv_timeout(Duration::from_secs(2));
}

// (which session, from, to)
type Change = (usize, f32, f32);

fn lower(lowered: &mut Vec<Lowered>, sessions: &[Session], left: f32) -> Vec<Change> {
    let mut changes = Vec::new();
    for (i, session) in sessions.iter().enumerate().filter(|(_, s)| s.playing) {
        match lowered.iter().find(|l| l.id == session.id) {
            // the program has set its level again, or another part of it has begun to play
            Some(known) if session.level > known.now + NEAR => changes.push((i, session.level, known.now)),
            Some(_) => {}
            None if session.level > NEAR * 2.0 => {
                let now = session.level * left;
                // two parts of one program share a record
                lowered.push(Lowered { id: session.id.clone(), was: session.level, now });
                changes.push((i, session.level, now));
            }
            None => {}
        }
    }
    let extra = lowered.len().saturating_sub(MOST_LOST);
    lowered.drain(..extra);
    changes
}

fn give_back(lowered: &mut Vec<Lowered>, sessions: &[Session]) -> Vec<Change> {
    let mut changes = Vec::new();
    lowered.retain(|known| {
        let mut seen = false;
        for (i, session) in sessions.iter().enumerate().filter(|(_, s)| s.id == known.id) {
            seen = true;
            // otherwise the user has moved it himself
            if session.level >= known.now - NEAR && session.level < known.was {
                changes.push((i, session.level, known.was));
            }
        }
        !seen
    });
    changes
}

fn save(file: &Option<PathBuf>, lowered: &[Lowered]) {
    let Some(file) = file else { return };
    let saved = serde_json::to_vec(lowered).map_err(|e| e.to_string()).and_then(|b| std::fs::write(file, b).map_err(|e| e.to_string()));
    if let Err(e) = saved {
        warn!("Cannot write down what was made quieter: {}", e);
    }
}

fn fade(sessions: &[Session], changes: &[Change], steps: u32) {
    if changes.is_empty() {
        return;
    }
    for step in 1..=steps {
        for (i, from, to) in changes {
            set(&sessions[*i], from + (to - from) * step as f32 / steps as f32);
        }
        if step < steps {
            std::thread::sleep(FADE_STEP);
        }
    }
}

// what is in the mixer and how loud, for a check
pub fn levels(only: Option<&str>) -> Result<Vec<(String, f32)>, String> {
    Ok(sessions(only)?.into_iter().filter(|s| s.playing).map(|s| (s.id.rsplit('\\').next().unwrap_or_default().split('%').next().unwrap_or_default().to_string(), s.level)).collect())
}

#[cfg(not(windows))]
fn set(_: &Session, _: f32) {}

#[cfg(not(windows))]
fn sessions(_: Option<&str>) -> Result<Vec<Session>, String> {
    Ok(Vec::new())
}

#[cfg(windows)]
fn set(session: &Session, level: f32) {
    // the program may be gone already
    let _ = unsafe { session.volume.SetMasterVolume(level.clamp(0.0, 1.0), std::ptr::null()) };
}

#[cfg(windows)]
fn sessions(only: Option<&str>) -> Result<Vec<Session>, String> {
    windows_sessions(only).map_err(|e| e.to_string())
}

#[cfg(windows)]
fn windows_sessions(only: Option<&str>) -> windows::core::Result<Vec<Session>> {
    use windows::{core::Interface, Win32::{Foundation::S_OK, Media::Audio::*, System::Com::*}};

    let mut found = Vec::new();
    unsafe {
        // a second call in the same thread does nothing
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let devices = all.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        for i in 0..devices.GetCount()? {
            let Ok(manager) = devices.Item(i).and_then(|d| d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)) else { continue };
            let Ok(list) = manager.GetSessionEnumerator() else { continue };
            for n in 0..list.GetCount().unwrap_or(0) {
                let Ok(session) = list.GetSession(n).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
                let Ok(state) = session.GetState() else { continue };
                let pid = session.GetProcessId().unwrap_or(0);
                if state == AudioSessionStateExpired || pid == std::process::id() || session.IsSystemSoundsSession() == S_OK {
                    continue;
                }
                let name = crate::playback::program(pid).to_lowercase();
                if name.starts_with("voicemeeter") || name.starts_with("jarvis") || only.is_some_and(|only| !name.contains(only)) {
                    continue;
                }
                let Ok(volume) = session.cast::<ISimpleAudioVolume>() else { continue };
                let (Ok(id), Ok(level)) = (session.GetSessionIdentifier(), volume.GetMasterVolume()) else { continue };
                let text = id.to_string();
                CoTaskMemFree(Some(id.0 as *const _));
                let Ok(id) = text else { continue };
                found.push(Session { id, level, playing: state == AudioSessionStateActive, volume });
            }
        }
    }
    Ok(found)
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;

    fn session(id: &str, level: f32, playing: bool) -> Session {
        Session { id: id.into(), level, playing }
    }

    #[test]
    fn only_what_plays_is_lowered_and_once() {
        let mut lowered = Vec::new();
        assert_eq!(lower(&mut lowered, &[session("film", 0.8, true), session("game", 1.0, false)], 0.1), [(0, 0.8, 0.8 * 0.1)]);
        assert_eq!(lower(&mut lowered, &[session("film", 0.08, true), session("game", 1.0, false)], 0.1), []);
        assert_eq!(lowered.len(), 1);
    }

    #[test]
    fn everything_is_given_back() {
        let mut lowered = Vec::new();
        lower(&mut lowered, &[session("film", 0.8, true), session("music", 1.0, true)], 0.1);
        // the music was closed meanwhile, the film is on pause
        assert_eq!(give_back(&mut lowered, &[session("film", 0.08, false)]), [(0, 0.08, 0.8)]);
        assert_eq!(lowered.len(), 1);
        // it is back, and Windows remembers the quiet level
        assert_eq!(give_back(&mut lowered, &[session("music", 0.1, true)]), [(0, 0.1, 1.0)]);
        assert!(lowered.is_empty());
    }

    #[test]
    fn a_level_set_by_hand_stays() {
        let mut lowered = vec![Lowered { id: "film".into(), was: 0.8, now: 0.08 }];
        assert_eq!(give_back(&mut lowered, &[session("film", 0.02, true)]), []);
        assert!(lowered.is_empty());
    }
}
