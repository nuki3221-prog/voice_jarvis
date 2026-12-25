#[cfg(feature = "vosk")]
mod vosk;
#[cfg(feature = "ort")]
pub mod gigaam;

use crate::config;
use once_cell::sync::OnceCell;
use parking_lot::Mutex;

use crate::config::structs::SpeechToTextEngine;
pub use self::vosk::init_vosk;
pub use self::vosk::recognize_wake_word;
pub use self::vosk::recognize_speech;
pub use self::vosk::reset_wake_recognizer;
pub use self::vosk::{recognize_mic_phrase, reset_mic_phrase};

// the phrase that is being said and the last finished one
static SPOKEN: Mutex<Vec<i16>> = Mutex::new(Vec::new());
static FINISHED: Mutex<Vec<i16>> = Mutex::new(Vec::new());
const LONGEST: usize = 16000 * 20;

static STT_TYPE: OnceCell<SpeechToTextEngine> = OnceCell::new();

pub fn init() -> Result<(), String> {
    if STT_TYPE.get().is_some() {
        return Ok(());
    }

    STT_TYPE.set(config::DEFAULT_SPEECH_TO_TEXT_ENGINE)
        .map_err(|_| "STT type already set".to_string())?;

    match STT_TYPE.get().unwrap() {
        SpeechToTextEngine::Vosk => {
            info!("Initializing Vosk STT backend.");
            vosk::init_vosk()?;
            info!("STT backend initialized.");
            load_speech_model();
        }
    }

    Ok(())
}

pub fn recognize(data: &[i16], include_partial: bool) -> Option<String> {
    if include_partial {
        vosk::recognize_wake_word(data).map(|(text, _)| text)
    } else {
        let mut spoken = SPOKEN.lock();
        spoken.extend_from_slice(data);
        let extra = spoken.len().saturating_sub(LONGEST);
        spoken.drain(..extra);

        let text = vosk::recognize_speech(data);
        if text.is_some() {
            *FINISHED.lock() = std::mem::take(&mut *spoken);
        }
        text
    }
}

pub fn reset_speech_recognizer() {
    vosk::reset_speech_recognizer();
    SPOKEN.lock().clear();
}

// The last finished phrase, heard by the strong model. None: there is no such model
pub fn listen_again() -> Option<gigaam::Sound> {
    let samples = std::mem::take(&mut *FINISHED.lock());
    gigaam::listen(&samples)
}

// it is big, meanwhile Vosk works alone
fn load_speech_model() {
    let dir = crate::APP_DIR.join(config::SPEECH_MODEL_PATH);
    if !dir.join("model.onnx").is_file() || !["ru", "en"].contains(&crate::i18n::get_language().as_str()) {
        warn!("No speech model in {}, Vosk recognizes everything", dir.display());
        return;
    }
    std::thread::spawn(move || {
        let start = std::time::Instant::now();
        match gigaam::load(&dir) {
            Ok(()) => info!("Speech model is ready in {:.1} s", start.elapsed().as_secs_f32()),
            Err(e) => error!("Speech model: {}", e),
        }
    });
}
