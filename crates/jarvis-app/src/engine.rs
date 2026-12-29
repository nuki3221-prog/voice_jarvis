// "jarvis-app --engine": the assistant as a part of another program (J.A.R.V.I.S. Remote).
// It has no tray icon and no Telegram bot of its own, the program shows everything through IPC.
// It ends together with the program: the program holds the other end of stdin.

use std::io::Read;
use std::sync::Arc;

use jarvis_core::{audio, commands::{self, matcher, JCommand}, i18n, ipc::{self, IpcAction, IpcEvent}, recorder, voices, SettingsManager, COMMANDS_LIST, DB};
use serde_json::{json, Value};

use crate::telegram::{describe, runs_remotely};

// exit code: another copy of the assistant is running
pub const ALREADY_RUNNING: i32 = 3;
// exit code: start the assistant again, please
const RESTART: i32 = 4;
// its script starts a separate copy of the assistant
const CMD_RESTART: &str = "jarvis_restart";

const SETTINGS: [&str; 7] = ["sound_volume", "sound_output", "selected_microphone", "assistant_voice", "noise_suppression", "vad_backend", "gain_normalizer"];

pub fn requested() -> bool {
    std::env::args().any(|arg| arg == "--engine")
}

// "Джарвис, перезагрузись"
pub fn restart_if_asked(cmd: &JCommand, with_sound: bool) {
    if commands::rehearsing() {
        return;
    }
    if requested() && cmd.id == CMD_RESTART {
        if with_sound {
            voices::play_for_command(&cmd.id, &cmd.get_sounds(&i18n::get_language()));
            // to the last word
            std::thread::sleep(audio::remaining().min(std::time::Duration::from_secs(10)));
        }
        info!("Asking the main program for a restart.");
        jarvis_core::duck::back_now();
        std::process::exit(RESTART);
    }
}

// returns when the program is closed or has crashed
pub fn wait_for_owner() {
    let mut buffer = [0; 64];
    while std::io::stdin().read(&mut buffer).is_ok_and(|n| n > 0) {}
    info!("The main program is closed.");
}

// false: not one of these actions
pub fn handle(action: IpcAction, settings: &SettingsManager, rt: &Arc<tokio::runtime::Runtime>) -> bool {
    match action {
        IpcAction::GetInfo => ipc::send(IpcEvent::Info { info: info(settings) }),
        IpcAction::PreviewVoice { voice } => voices::play_preview(&voice),
        IpcAction::Say { request, event, asked } => {
            let said = if asked { voices::play_event(&event) } else { voices::announce(&event, crate::app::is_listening()) };
            let error = said.err().map(String::from);
            ipc::send(IpcEvent::Finished { request, error });
        }
        IpcAction::Speak { request, text } => {
            // the archive is read from the disk, the others must not wait for it
            std::thread::spawn(move || ipc::send(IpcEvent::Finished { request, error: voices::speak(&text).err() }));
        }
        IpcAction::SetSettings { request, values } => {
            let error = save(settings, &values).err();
            ipc::send(IpcEvent::Finished { request, error });
        }
        IpcAction::Find { request, text } => {
            // the search may wait for the classifier, which is not possible in an async context
            let rt = Arc::clone(rt);
            std::thread::spawn(move || {
                let command = COMMANDS_LIST.get()
                    .and_then(|list| crate::app::find_command(&text, None, list, rt.handle()))
                    .filter(|found| runs_remotely(found.cmd))
                    .map(|found| command_info(found.cmd));
                ipc::send(IpcEvent::Found { request, command });
            });
        }
        IpcAction::Run { request, id, text } => {
            std::thread::spawn(move || {
                let error = run(&id, text.as_deref()).err();
                ipc::send(IpcEvent::Finished { request, error });
                if id == CMD_RESTART {
                    // the answer has to leave first
                    std::thread::sleep(std::time::Duration::from_millis(300));
                    jarvis_core::duck::back_now();
                    std::process::exit(RESTART);
                }
            });
        }
        _ => return false,
    }
    true
}

fn run(id: &str, text: Option<&str>) -> Result<(), String> {
    let (path, cmd) = COMMANDS_LIST.get()
        .and_then(|list| commands::get_command_by_id(list, id))
        .ok_or_else(|| format!("Command not found: {}", id))?;
    if id == CMD_RESTART {
        return Ok(());
    }
    if id == crate::app::CMD_CLOSE {
        return crate::app::close_by_name(text.unwrap_or_default()).map(|_| ());
    }
    crate::app::change_own_volume(id);
    // the same way as by voice: "таймер на полтора часа"
    let text = text.map(|text| COMMANDS_LIST.get().map_or(text.to_string(), |list| matcher::plain_time(text, list)));
    let text = text.as_deref();
    let slots = text.map(|text| crate::app::values(text, cmd)).unwrap_or_default();

    info!("Running {} for the main program", id);
    commands::execute_command(path, cmd, text, Some(&slots)).map(|_| ())
}

// "говори тише": his own voice, not the volume of Windows
pub fn change_volume(by: i16) {
    let Some(settings) = DB.get().map(|db| SettingsManager::from_arc(Arc::clone(db))) else { return };
    let now = settings.lock().sound_volume as i16;
    if let Err(e) = settings.write("sound_volume", &(now + by).clamp(10, 100).to_string()) {
        warn!("The volume is not saved: {}", e);
    }
    audio::volume_changed();
    if requested() {
        ipc::send(IpcEvent::Info { info: info(&settings) });
    }
}

// the timer is a separate script, it leaves a file when the time is up
pub fn watch_timers() {
    if commands::rehearsing() {
        return;
    }
    std::thread::spawn(|| {
        let mark = std::env::temp_dir().join("jarvis-timer.done");
        let _ = std::fs::remove_file(&mark);
        loop {
            std::thread::sleep(std::time::Duration::from_millis(500));
            if mark.is_file() && voices::play_event("timer_done") != Err("Busy") {
                let _ = std::fs::remove_file(&mark);
            }
        }
    });
}

fn save(settings: &SettingsManager, values: &std::collections::HashMap<String, String>) -> Result<(), String> {
    if let Some(key) = values.keys().find(|key| !SETTINGS.contains(&key.as_str())) {
        return Err(format!("Unknown setting: {}", key));
    }
    let pairs: Vec<(&str, &str)> = values.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    settings.write_many(&pairs)?;
    if let Some(index) = values.get("selected_microphone").and_then(|v| v.parse::<usize>().ok()) {
        if let Some(name) = recorder::get_audio_devices().get(index) {
            settings.write("microphone_name", name)?;
        }
    }

    if values.contains_key("sound_volume") {
        audio::volume_changed();
    }
    // the rest is read at startup
    if let Some(voice) = values.get("assistant_voice") {
        voices::set_current_voice(voice);
    }
    Ok(())
}

fn info(settings: &SettingsManager) -> Value {
    let lang = i18n::get_language();
    let groups: Vec<Value> = COMMANDS_LIST.get().into_iter().flatten()
        .map(|pack| json!({
            "title": pack.display_title(&lang),
            "commands": pack.commands.iter().map(command_info).collect::<Vec<_>>(),
        }))
        .collect();
    let voices: Vec<Value> = voices::list_voices().iter()
        .map(|v| json!({ "id": v.voice.id, "name": v.voice.name, "languages": v.voice.languages }))
        .collect();
    let values: serde_json::Map<String, Value> = SETTINGS.iter()
        .filter_map(|key| Some((key.to_string(), settings.read(key)?.into())))
        .collect();

    let (using, missing) = recorder::state();
    let (speaks, lost) = audio::output_state();
    json!({
        // the program checks that this is the copy it has started
        "pid": std::process::id(),
        "language": lang,
        "muted": crate::app::is_muted(),
        // finds commands by their meaning
        "understands": crate::brain::ready(),
        "groups": groups,
        "voices": voices,
        // what the voice can say by itself
        "events": voices::list_events(),
        "microphones": recorder::get_audio_devices(),
        "microphone": { "using": using, "missing": missing },
        "outputs": audio::outputs(),
        "output": { "using": speaks, "missing": lost },
        "settings": values,
    })
}

fn command_info(cmd: &JCommand) -> Value {
    let phrases = cmd.get_phrases(&i18n::get_language());
    json!({
        "id": cmd.id,
        "title": describe(cmd),
        "phrases": *phrases,
        // a number or a text has to be said
        "needs_words": cmd.needs_words(),
        // shutdown and the like: ask again. Minimized windows are easy to bring back
        "dangerous": cmd.exact && cmd.id != "windows_minimize_all",
        // voice replies and "switch yourself off" make no sense from the phone
        "remote": runs_remotely(cmd),
    })
}
