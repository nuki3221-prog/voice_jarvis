// no console window in release
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use jarvis_core::slots;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;

// include core
use jarvis_core::{
    audio, audio_processing, commands, config, db, listener, playback, recorder, stt, intent,
    ipc::{self, IpcAction},
    i18n, voices, models,
    APP_CONFIG_DIR, APP_LOG_DIR, COMMANDS_LIST, DB,
};

// include log
#[macro_use]
extern crate simple_log;
mod log;

// include app
mod app;

// Telegram remote control
mod telegram;

// include tray
// @TODO. macOS currently not supported for tray functionality.
#[cfg(not(target_os = "macos"))]
mod tray;

mod single_instance;

// built into another program
mod engine;
mod listen;
mod brain;
mod context;
mod hotkey;
mod programs;
mod rehearse;

static SHOULD_STOP: AtomicBool = AtomicBool::new(false);

fn main() -> Result<(), String> {
    if let Some(folder) = listen::requested() {
        return listen::recognize_files(&folder);
    }

    if let Some(file) = rehearse::requested() {
        return rehearse::dialog(&file);
    }

    if let Some(file) = std::env::args().skip_while(|arg| arg != "--ask").nth(1) {
        return brain::ask_file(&file);
    }

    // "--join <folder with words.wav> <file with phrases> <folder>": phrases out of recorded words, to listen to
    let join: Vec<String> = std::env::args().skip_while(|arg| arg != "--join").skip(1).collect();
    if let [archive, phrases, out] = join.as_slice() {
        for (i, line) in std::fs::read_to_string(phrases).map_err(|e| e.to_string())?.lines().enumerate() {
            match jarvis_core::words::make(std::path::Path::new(archive), line) {
                Ok(file) => { std::fs::copy(file, std::path::Path::new(out).join(format!("{:03}.wav", i))).map_err(|e| e.to_string())?; }
                Err(e) => println!("{}: {}", line, e),
            }
        }
        return Ok(());
    }

    // "--programs": what can be closed by name now. "--close блендер" closes it
    if std::env::args().any(|arg| arg == "--programs") {
        programs::open().iter().for_each(|program| println!("{:?}", program));
        return Ok(());
    }
    if let Some(name) = std::env::args().skip_while(|arg| arg != "--close").nth(1) {
        i18n::init("ru");
        return app::close_by_name(&name).map(|closed| println!("{}", closed));
    }

    // "--playback": what is making a sound now, for ten seconds
    if std::env::args().any(|arg| arg == "--playback") {
        for _ in 0..20 {
            println!("{:?}", playback::sources()?);
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
        return Ok(());
    }

    // "--check-sound line.wav": loses the output on purpose and looks whether the line goes on
    if let Some(file) = std::env::args().skip_while(|arg| arg != "--check-sound").nth(1) {
        return audio::check(&file.into());
    }

    // "--duck ffplay": makes this program quiet for three seconds, as during a command
    if let Some(only) = std::env::args().skip_while(|arg| arg != "--duck").nth(1) {
        use jarvis_core::duck;
        println!("before {:?}", duck::levels(Some(&only))?);
        // the second run returns what the first one, if it was killed, has left quiet
        duck::start(Some(std::env::temp_dir().join("jarvis-lowered.json")), Some(only.clone()));
        duck::quiet();
        for _ in 0..3 {
            std::thread::sleep(std::time::Duration::from_secs(1));
            println!("quiet  {:?}", duck::levels(Some(&only))?);
        }
        duck::back_now();
        println!("after  {:?}", duck::levels(Some(&only))?);
        return Ok(());
    }

    // initialize directories
    config::init_dirs()?;

    if std::env::args().any(|arg| arg == "--check-mic") {
        DB.set(db::init().arc().clone()).ok();
        return recorder::check();
    }

    // initialize logging
    log::init_logging()?;

    // at once: loading takes seconds, and the main program may be closed meanwhile
    if engine::requested() {
        std::thread::spawn(|| {
            engine::wait_for_owner();
            jarvis_core::duck::back_now();
            std::process::exit(0);
        });
    }

    if !single_instance::acquire() {
        info!("Jarvis is already running.");
        if engine::requested() {
            std::process::exit(engine::ALREADY_RUNNING);
        }
        return Ok(());
    }

    // before anything can call him: levels that were left low by a crash are returned here too
    jarvis_core::duck::start(APP_CONFIG_DIR.get().map(|dir| dir.join("lowered.json")), None);
    jarvis_core::duck::back();

    // log some base info
    info!("Starting Jarvis v{} ...", config::APP_VERSION.unwrap());
    info!("Config directory is: {}", APP_CONFIG_DIR.get().unwrap().display());
    info!("Log directory is: {}", APP_LOG_DIR.get().unwrap().display());

    // initialize settings
    let settings = db::init();

    // the commands are Russian, and the main program has a language of its own
    if engine::requested() && settings.lock().language != "ru" {
        if let Err(e) = settings.write("language", "ru") {
            warn!("Failed to switch to Russian: {}", e);
        }
    }

    // set global DB (for core modules that read settings at init time)
    DB.set(settings.arc().clone())
            .expect("DB already initialized");

    // init voices
    let voice_id = settings.lock().voice.clone();
    let language = settings.lock().language.clone();
    if let Err(e) = voices::init(&voice_id, &language) {
        warn!("Failed to init voices: {}", e);
    }

    // init i18n
    i18n::init(&settings.lock().language);

    // init recorder
    if !wait_for_device(recorder::init) {
        warn!("There is no microphone, starting without it.");
    }

    // init models registry (scans available AI models)
    if let Err(e) = models::init() {
        warn!("Models registry init failed: {}", e);
    }

    // init stt engine
    if stt::init().is_err() {
        // @TODO. Allow continuing even without STT, if commands is using keywords or smthng?
        app::close(1); // cannot continue without stt
    }

    // init commands
    info!("Initializing commands.");
    let cmds = match commands::parse_commands() {
        Ok(c) => c,
        Err(e) => {
            warn!("Failed to parse commands: {}. Starting with empty command list.", e);
            Vec::new()
        }
    };
    info!("Commands initialized. Count: {}, List: {:?}", cmds.len(), commands::list_paths(&cmds));
    COMMANDS_LIST.set(cmds).unwrap();
    brain::start(COMMANDS_LIST.get().unwrap());

    // init audio
    if !wait_for_device(audio::init) {
        // @TODO. Allow continuing even without audio?
        app::close(1); // cannot continue without audio
    }

    playback::start();
    hotkey::start();

    // init wake-word engine
    if let Err(e) = listener::init() {
        error!("Wake-word engine init failed: {}", e);
        app::close(1);
    }

    // shared async runtime for intent classification, IPC, etc.
    let rt = Arc::new(
        tokio::runtime::Runtime::new().expect("Failed to create tokio runtime")
    );

    // init intent-recognition engine
    rt.block_on(async {
        if let Err(e) = intent::init(COMMANDS_LIST.get().unwrap()).await {
            error!("Failed to initialize intent classifier: {}", e);
            app::close(1);
        }
    });

    // init slots parsing engine
    slots::init().map_err(|e| error!("Slot extraction init failed: {}", e)).ok();

    // init audio processing
    info!("Initializing audio processing...");
    if let Err(e) = audio_processing::init() {
        warn!("Audio processing init failed: {}", e);
    }

    // init IPC
    info!("Initializing IPC...");
    ipc::init();

    // channel for text commands (manually written in the GUI)
    let (text_cmd_tx, text_cmd_rx) = mpsc::channel::<String>();

    let ipc_settings = settings.clone();
    let ipc_runtime = Arc::clone(&rt);
    ipc::set_action_handler(move |action| {
        if engine::handle(action.clone(), &ipc_settings, &ipc_runtime) {
            return;
        }
        match action {
            IpcAction::Stop => {
                info!("Received stop command from GUI");
                SHOULD_STOP.store(true, Ordering::SeqCst);
            }
            IpcAction::ReloadCommands => {
                info!("Received reload commands request");
                // TODO: implement reload
            }
            IpcAction::SetMuted { muted } => {
                info!("Received mute request: {}", muted);
                app::set_muted(muted);
            }
            IpcAction::TextCommand { text } => {
                info!("Received text command: {}", text);
                if let Err(e) = text_cmd_tx.send(text) {
                    error!("Failed to send text command to app: {}", e);
                }
            }
            // the main program does it itself: a copy started from here would not belong to it
            IpcAction::Restart if engine::requested() => {}
            IpcAction::Restart => {
                info!("Received restart request");
                #[cfg(not(target_os = "macos"))]
                tray::restart_app();
            }
            IpcAction::Ping => {
                // handled internally by server
            }
            _ => {}
        }
    });

    // start WebSocket server on the shared runtime
    let ipc_rt = Arc::clone(&rt);
    std::thread::spawn(move || {
        ipc_rt.block_on(ipc::start_server());
    });
    
    // Telegram bot (does nothing until it is enabled in the settings)
    if !engine::requested() {
        telegram::start(&rt);
    }

    // start the app (in the background thread)
    let app_rt = Arc::clone(&rt);
    std::thread::spawn(move || {
        let _ = app::start(text_cmd_rx, &app_rt);
        if should_stop() {
            std::thread::sleep(audio::remaining()); // let the goodbye sound finish
            std::process::exit(0);
        }
    });

    if engine::requested() {
        loop {
            std::thread::park();
        }
    }

    tray::init_blocking(settings);

    Ok(())
}

// right after the sign-in to Windows a microphone or headphones may not be ready yet
fn wait_for_device(init: fn() -> Result<(), ()>) -> bool {
    for _ in 0..15 {
        if init().is_ok() {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_secs(2));
    }
    false
}

pub fn should_stop() -> bool {
    SHOULD_STOP.load(Ordering::SeqCst)
}
