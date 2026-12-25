// "jarvis-app --listen folder": how the speech model understands recordings (wav, 16 kHz, mono).
// "--mic" after it: does the phrase that turns the microphone on sound there?
// Nothing is executed

use std::path::Path;
use std::time::Instant;

use jarvis_core::{commands::{self, by_sound::Sounds, matcher}, config, i18n, mic_phrase::MicPhrase, models, stt::{self, gigaam}, APP_DIR};

pub fn requested() -> Option<String> {
    std::env::args().skip_while(|arg| arg != "--listen").nth(1)
}

pub fn recognize_files(folder: &str) -> Result<(), String> {
    i18n::init("ru");
    let list = commands::parse_commands()?;
    let start = Instant::now();
    gigaam::load(&APP_DIR.join(config::SPEECH_MODEL_PATH))?;
    let sounds = Sounds::new(&list);
    println!("Ready in {} ms", start.elapsed().as_millis());

    let mic = std::env::args().any(|arg| arg == "--mic");
    if mic {
        models::init()?;
        stt::init_vosk()?;
    }
    let mut mic_phrase = MicPhrase::new();

    let mut files: Vec<_> = Path::new(folder).read_dir().map_err(|e| e.to_string())?.flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e == "wav"))
        .collect();
    files.sort();

    for file in files {
        let samples: Vec<i16> = hound::WavReader::open(&file).map_err(|e| format!("{}: {}", file.display(), e))?
            .into_samples().filter_map(Result::ok).collect();
        if mic {
            mic_phrase.reset();
            let silence = [0i16; 32000];
            let stream: Vec<i16> = silence[..8000].iter().chain(&samples).chain(&silence).copied().collect();
            let start = Instant::now();
            let said = stream.chunks_exact(512).any(|frame| mic_phrase.hear(frame));
            println!("{}\t{}\t{} ms of {} s", file.file_name().unwrap_or_default().to_string_lossy(), said, start.elapsed().as_millis(), samples.len() / 16000);
            continue;
        }
        let start = Instant::now();
        let Some(sound) = gigaam::listen(&samples) else { continue };
        let sure = matcher::find_sure(&sound.text, &list);
        let how = if sure.is_some() { "text" } else { "sound" };
        let command = sure.or_else(|| sounds.find(&sound, true, &list)).map_or("-", |found| found.cmd.id.as_str());
        println!("{}\t{}\t{}\t{}\t{} ms", file.file_name().unwrap_or_default().to_string_lossy(), sound.text, command, how, start.elapsed().as_millis());
    }
    Ok(())
}
