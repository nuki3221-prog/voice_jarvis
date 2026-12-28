// "jarvis-app --rehearse talk.wav" (16 kHz, mono): the whole way of a dialog with a recording in place of the microphone.
// The commands are found and named, but nothing is done or remembered, and he answers without a sound.
// "--off" after it: begins with the microphone turned off

use std::sync::{mpsc, Arc};
use std::time::Duration;

use jarvis_core::{audio, audio_processing, commands, config, db, i18n, intent, listener, models, recorder, slots, stt, voices, COMMANDS_LIST, DB};

pub fn requested() -> Option<String> {
    std::env::args().skip_while(|arg| arg != "--rehearse").nth(1)
}

pub fn dialog(file: &str) -> Result<(), String> {
    simple_log::console("info")?;
    let samples: Vec<i16> = hound::WavReader::open(file).map_err(|e| e.to_string())?.into_samples().filter_map(Result::ok).collect();
    commands::rehearse();
    config::init_dirs()?;
    let settings = db::init();
    DB.set(settings.arc().clone()).ok();
    i18n::init("ru");
    let voice = settings.lock().voice.clone();
    voices::init(&voice, "ru")?;
    models::init()?;
    stt::init()?;
    COMMANDS_LIST.set(commands::parse_commands()?).ok();
    crate::brain::start(COMMANDS_LIST.get().unwrap());
    audio::be_silent();
    audio::init().map_err(|_| "No sound")?;
    listener::init()?;
    let rt = Arc::new(tokio::runtime::Runtime::new().map_err(|e| e.to_string())?);
    rt.block_on(async { intent::init(COMMANDS_LIST.get().unwrap()).await }).map_err(|e| e.to_string())?;
    slots::init().ok();
    audio_processing::init()?;

    // the big models load in the background
    let wait = std::time::Instant::now();
    while wait.elapsed() < Duration::from_secs(150) && !(stt::gigaam::is_ready() && (crate::brain::ready() || std::env::var("JARVIS_BRAIN").is_err())) {
        std::thread::sleep(Duration::from_millis(200));
    }
    println!("READY, model: {}", crate::brain::ready());
    if std::env::args().any(|arg| arg == "--off") {
        crate::app::set_muted(true);
    }
    recorder::read_from(samples);
    std::thread::spawn(|| {
        while !recorder::recording_is_over() {
            std::thread::sleep(Duration::from_millis(200));
        }
        // the last command, and the end of the dialog by silence
        std::thread::sleep(Duration::from_secs(14));
        std::process::exit(0);
    });
    let (_text, texts) = mpsc::channel();
    crate::app::start(texts, &rt).map_err(|_| "Stopped".to_string())
}
