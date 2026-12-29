use crate::config;
use serde::{Deserialize, Serialize};

use crate::config::structs::SpeechToTextEngine;
use crate::config::structs::WakeWordEngine;
use crate::config::structs::NoiseSuppressionBackend;
use crate::models::vosk_models::model_language;

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Settings {
    pub microphone: i32,
    // numbers change when devices come and go
    #[serde(default)]
    pub microphone_name: String,
    pub voice: String,

    pub wake_word_engine: WakeWordEngine,

    // backend selections (string IDs matching model or code backend IDs)
    #[serde(default = "default_intent_backend")]
    pub intent_backend: String,
    #[serde(default = "default_slots_backend")]
    pub slots_backend: String,
    #[serde(default = "default_vad_backend")]
    pub vad_backend: String,

    pub gliner_model: String,

    pub speech_to_text_engine: SpeechToTextEngine,
    pub vosk_model: String,

    // audio processing
    pub noise_suppression: NoiseSuppressionBackend,
    pub gain_normalizer: bool,

    // how loud the assistant speaks, percent
    #[serde(default = "default_sound_volume")]
    pub sound_volume: u8,

    // name of the output he speaks through, empty: the usual one of Windows
    #[serde(default)]
    pub sound_output: String,

    #[serde(default = "default_language")]
    pub language: String,

    pub api_keys: ApiKeys,
}

fn default_intent_backend() -> String { config::DEFAULT_INTENT_BACKEND.to_string() }
fn default_slots_backend() -> String { config::DEFAULT_SLOTS_BACKEND.to_string() }
fn default_vad_backend() -> String { config::DEFAULT_VAD_BACKEND.to_string() }
fn default_sound_volume() -> u8 { config::DEFAULT_SOUND_VOLUME }
fn default_language() -> String { crate::i18n::detect_system_language().to_string() }

// ### KEY-VALUE ACCESS

impl Settings {
    /// read a setting by key. returns None for unknown keys.
    pub fn get(&self, key: &str) -> Option<String> {
        match key {
            "selected_microphone"       => Some(self.microphone.to_string()),
            "microphone_name"           => Some(self.microphone_name.clone()),
            "assistant_voice"           => Some(self.voice.clone()),
            "selected_wake_word_engine" => Some(format!("{:?}", self.wake_word_engine)),
            "intent_backend"            => Some(self.intent_backend.clone()),
            "slots_backend"             => Some(self.slots_backend.clone()),
            "vad_backend"               => Some(self.vad_backend.clone()),
            "selected_gliner_model"     => Some(self.gliner_model.clone()),
            "selected_vosk_model"       => Some(self.vosk_model.clone()),
            "speech_to_text_engine"     => Some(format!("{:?}", self.speech_to_text_engine)),
            "noise_suppression"         => Some(format!("{:?}", self.noise_suppression)),
            "gain_normalizer"           => Some(self.gain_normalizer.to_string()),
            "sound_volume"              => Some(self.sound_volume.to_string()),
            "sound_output"              => Some(self.sound_output.clone()),
            "language"                  => Some(self.language.clone()),
            "api_key__picovoice"        => Some(self.api_keys.picovoice.clone()),
            "api_key__openai"           => Some(self.api_keys.openai.clone()),
            _ => None,
        }
    }

    /// write a setting by key. returns Err for unknown keys or invalid values.
    pub fn set(&mut self, key: &str, val: &str) -> Result<(), String> {
        match key {
            "selected_microphone" => {
                self.microphone = val.parse::<i32>()
                    .map_err(|_| format!("invalid integer: '{}'", val))?;
                self.microphone_name.clear(); // of the previous one
            }
            "microphone_name" => {
                self.microphone_name = val.to_string();
            }
            "assistant_voice" => {
                self.voice = val.to_string();
            }
            "selected_wake_word_engine" => {
                self.wake_word_engine = match val.to_lowercase().as_str() {
                    "rustpotter" => WakeWordEngine::Rustpotter,
                    "vosk"       => WakeWordEngine::Vosk,
                    "porcupine"  => WakeWordEngine::Porcupine,
                    _ => return Err(format!("unknown wake word engine: '{}'", val)),
                };
            }
            "intent_backend" => {
                self.intent_backend = val.to_string();
            }
            "slots_backend" => {
                self.slots_backend = val.to_string();
            }
            "vad_backend" => {
                self.vad_backend = val.to_string();
            }
            "selected_gliner_model" => {
                self.gliner_model = val.to_string();
            }
            // language and speech model always match: the last choice wins
            "selected_vosk_model" => {
                self.vosk_model = val.to_string();
                self.follow_vosk_model();
            }
            "noise_suppression" => {
                self.noise_suppression = match val.to_lowercase().as_str() {
                    "none"        => NoiseSuppressionBackend::None,
                    "nnnoiseless" => NoiseSuppressionBackend::Nnnoiseless,
                    _ => return Err(format!("unknown noise suppression backend: '{}'", val)),
                };
            }
            "gain_normalizer" => {
                self.gain_normalizer = match val.to_lowercase().as_str() {
                    "true"  => true,
                    "false" => false,
                    _ => return Err(format!("expected 'true' or 'false', got: '{}'", val)),
                };
            }
            "sound_volume" => {
                self.sound_volume = val.parse::<u8>().ok().filter(|v| *v <= 100)
                    .ok_or_else(|| format!("expected 0-100, got: '{}'", val))?;
            }
            "sound_output" => {
                self.sound_output = val.to_string();
            }
            "language" => {
                self.language = val.to_string();
                if model_language(&self.vosk_model).is_some_and(|l| l != val) {
                    self.vosk_model.clear(); // auto-detect
                }
            }
            "api_key__picovoice" => {
                self.api_keys.picovoice = val.to_string();
            }
            "api_key__openai" => {
                self.api_keys.openai = val.to_string();
            }
            _ => return Err(format!("unknown setting: '{}'", key)),
        }
        Ok(())
    }

    /// switch to the language of the selected speech model
    pub fn follow_vosk_model(&mut self) {
        if let Some(lang) = model_language(&self.vosk_model) {
            self.language = lang.to_string();
        }
    }

    /// all valid setting keys (for enumeration, debugging, etc.)
    pub fn keys() -> &'static [&'static str] {
        &[
            "selected_microphone",
            "microphone_name",
            "assistant_voice",
            "selected_wake_word_engine",
            "intent_backend",
            "slots_backend",
            "vad_backend",
            "selected_gliner_model",
            "selected_vosk_model",
            "speech_to_text_engine",
            "noise_suppression",
            "gain_normalizer",
            "sound_volume",
            "sound_output",
            "language",
            "api_key__picovoice",
            "api_key__openai",
        ]
    }
}

// ### DEFAULT

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            microphone: -1,
            microphone_name: String::new(),
            voice: String::from(""),

            wake_word_engine: config::DEFAULT_WAKE_WORD_ENGINE,

            intent_backend: config::DEFAULT_INTENT_BACKEND.to_string(),
            slots_backend: config::DEFAULT_SLOTS_BACKEND.to_string(),
            vad_backend: config::DEFAULT_VAD_BACKEND.to_string(),

            gliner_model: String::new(),
            speech_to_text_engine: config::DEFAULT_SPEECH_TO_TEXT_ENGINE,
            vosk_model: String::from(""),

            noise_suppression: config::DEFAULT_NOISE_SUPPRESSION,
            gain_normalizer: config::DEFAULT_GAIN_NORMALIZER,
            sound_volume: config::DEFAULT_SOUND_VOLUME,
            sound_output: String::new(),

            language: crate::i18n::detect_system_language().to_string(),

            api_keys: ApiKeys {
                picovoice: String::from(""),
                openai: String::from(""),
            },
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ApiKeys {
    pub picovoice: String,
    pub openai: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    const RU: &str = "vosk-model-small-ru-0.22";

    #[test]
    fn choosing_a_model_sets_its_language() {
        let mut s = Settings { language: "en".into(), ..Default::default() };
        s.set("selected_vosk_model", RU).unwrap();
        assert_eq!(s.language, "ru");

        s.set("selected_vosk_model", "vosk-model-en-us-0.22-lgraph").unwrap();
        assert_eq!(s.language, "en");

        s.set("selected_vosk_model", "").unwrap();
        assert_eq!(s.language, "en");
    }

    #[test]
    fn choosing_a_language_drops_a_foreign_model() {
        let mut s = Settings { language: "ru".into(), vosk_model: RU.into(), ..Default::default() };
        s.set("language", "ru").unwrap();
        assert_eq!(s.vosk_model, RU);

        s.set("language", "ua").unwrap();
        assert_eq!((s.language.as_str(), s.vosk_model.as_str()), ("ua", ""));
    }
}
