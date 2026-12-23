use std::fs;
use std::path::{Path, PathBuf};
use rand::prelude::*;
use once_cell::sync::OnceCell;
use parking_lot::RwLock;
// use chrono::Timelike;

use crate::{DB, SOUND_DIR, audio, config, time};

mod structs;
pub use structs::*;

const FALLBACK_LANGUAGE: &str = "ru";

static VOICES: OnceCell<Vec<structs::VoiceConfig>> = OnceCell::new();
static CURRENT_VOICE_ID: OnceCell<RwLock<String>> = OnceCell::new();

pub fn init(default_voice: &str, language: &str) -> Result<(), String> {
    let voices = scan_voices()?;
    
    if voices.is_empty() {
        return Err("No voices found".into());
    }
    
    info!("Loaded {} voice(s): {:?}", 
        voices.len(), 
        voices.iter().map(|v| &v.voice.id).collect::<Vec<_>>()
    );

    // resolve which voice to use
    let voice_id = if !default_voice.is_empty() && voices.iter().any(|v| v.voice.id == default_voice) {
        default_voice.to_string()
    } else {
        // auto-detect: pick the first voice that supports the active language
        let auto = voices.iter()
            .find(|v| v.voice.languages.contains(&language.to_string()))
            .or_else(|| voices.first());

        match auto {
            Some(v) => {
                if default_voice.is_empty() {
                    info!("No voice configured, auto-selected '{}' for language '{}'", v.voice.id, language);
                } else {
                    warn!("Voice '{}' not found, auto-selected '{}'", default_voice, v.voice.id);
                }
                v.voice.id.clone()
            }
            None => return Err("No compatible voice found".into()),
        }
    };

    CURRENT_VOICE_ID.get_or_init(|| RwLock::new(voice_id));
    VOICES.set(voices).map_err(|_| "Voices already initialized")?;
    
    Ok(())
}

pub fn scan_voices() -> Result<Vec<structs::VoiceConfig>, String> {
    let voices_dir = SOUND_DIR.join(&config::VOICES_PATH);
    
    if !voices_dir.exists() {
        return Err(format!("Voices directory not found: {:?}", voices_dir));
    }
    
    let mut voices = Vec::new();
    
    let entries = fs::read_dir(&voices_dir)
        .map_err(|e| format!("Failed to read voices directory: {}", e))?;
    
    for entry in entries.flatten() {
        let voice_path = entry.path();
        if !voice_path.is_dir() {
            continue;
        }
        
        let toml_path = voice_path.join("voice.toml");
        if !toml_path.exists() {
            warn!("Voice folder {:?} missing voice.toml, skipping", voice_path);
            continue;
        }
        
        match load_voice_config(&toml_path, &voice_path) {
            Ok(config) => voices.push(config),
            Err(e) => warn!("Failed to load voice {:?}: {}", voice_path, e),
        }
    }
    
    Ok(voices)
}

fn load_voice_config(toml_path: &Path, voice_path: &Path) -> Result<structs::VoiceConfig, String> {
    let content = fs::read_to_string(toml_path)
        .map_err(|e| format!("Failed to read voice.toml: {}", e))?;
    
    let mut config: structs::VoiceConfig = toml::from_str(&content)
        .map_err(|e| format!("Failed to parse voice.toml: {}", e))?;
    
    config.path = voice_path.to_path_buf();
    
    Ok(config)
}



pub fn list_voices() -> &'static [structs::VoiceConfig] {
    VOICES.get().map(|v| v.as_slice()).unwrap_or(&[])
}

pub fn get_voice(voice_id: &str) -> Option<&'static structs::VoiceConfig> {
    VOICES.get()?.iter().find(|v| v.voice.id == voice_id)
}

pub fn get_current_voice() -> Option<&'static structs::VoiceConfig> {
    let current_id = CURRENT_VOICE_ID.get()?.read().clone();
    get_voice(&current_id)
}

pub fn set_current_voice(voice_id: &str) {
    if let Some(lock) = CURRENT_VOICE_ID.get() {
        *lock.write() = voice_id.to_string();
    }
}

fn get_current_language() -> String {
    DB.get()
        .map(|db| db.read().language.clone())
        .unwrap_or_else(|| "ru".to_string())
}



fn find_sound_file(voice_path: &Path, lang: &str, sound_name: &str) -> Option<PathBuf> {
    const EXTENSIONS: &[&str] = &["mp3", "wav", "ogg"];
    let lang_path = voice_path.join(lang);
    
    // try language subfolder first (/en, /ua, /ru, etc)
    for ext in EXTENSIONS {
        let file_path = lang_path.join(format!("{}.{}", sound_name, ext));
        if file_path.exists() {
            return Some(file_path);
        }
    }
    
    // fallback to root voice folder
    for ext in EXTENSIONS {
        let file_path = voice_path.join(format!("{}.{}", sound_name, ext));
        if file_path.exists() {
            return Some(file_path);
        }
    }
    
    None
}

// only the sounds that really exist, so a gap in a voice never means silence
fn existing_sounds(voice_path: &Path, lang: &str, sounds: &[String]) -> Vec<PathBuf> {
    sounds.iter()
        .filter_map(|name| find_sound_file(voice_path, lang, name))
        .collect()
}

// sounds of the active language, or the Russian ones if it has no files for them.
// an empty list in voice.toml means "stay silent" and is respected
fn reaction_sounds(
    voice: &structs::VoiceConfig,
    lang: &str,
    pick: impl Fn(&structs::VoiceReactions) -> &Vec<String>,
) -> Vec<PathBuf> {
    if let Some(reactions) = voice.reactions.get(lang) {
        let names = pick(reactions);
        let found = existing_sounds(&voice.path, lang, names);
        if names.is_empty() || !found.is_empty() {
            return found;
        }
    }

    voice.reactions.get(FALLBACK_LANGUAGE)
        .map(|r| existing_sounds(&voice.path, FALLBACK_LANGUAGE, pick(r)))
        .unwrap_or_default()
}

fn play_random_path(sounds: &[PathBuf]) {
    if let Some(path) = sounds.choose(&mut rand::thread_rng()) {
        debug!("Playing: {:?}", path);
        audio::play_sound(path);
    }
}

pub fn play(reaction: structs::Reaction) {
    let voice = match get_current_voice() {
        Some(v) => v,
        None => {
            warn!("No current voice set");
            return;
        }
    };
    
    let lang = get_current_language();
    
    let sounds = reaction_sounds(voice, &lang, |reactions| match reaction {
        structs::Reaction::Greet => {
            // try time-specific first
            let time_specific = match time::TimeOfDay::now() {
                time::TimeOfDay::Morning => &reactions.greet_morning,
                time::TimeOfDay::Day => &reactions.greet_day,
                time::TimeOfDay::Evening => &reactions.greet_evening,
                time::TimeOfDay::Night => &reactions.greet_night,
            };

            if time_specific.is_empty() {
                &reactions.greet
            } else {
                time_specific
            }
        }
        structs::Reaction::Reply => &reactions.reply,
        structs::Reaction::Ok => &reactions.ok,
        structs::Reaction::NotFound => &reactions.not_found,
        structs::Reaction::Thanks => &reactions.thanks,
        structs::Reaction::Error => &reactions.error,
        structs::Reaction::Goodbye => &reactions.goodbye,
    });

    if sounds.is_empty() {
        debug!("Voice '{}' has no sound for {:?} (lang: {})", voice.voice.id, reaction, lang);
    }
    play_random_path(&sounds);
}

pub fn play_random_from(sounds: &[String]) {
    let voice = match get_current_voice() {
        Some(v) => v,
        None => {
            warn!("No current voice set");
            return;
        }
    };
    
    let lang = get_current_language();
    let mut found = existing_sounds(&voice.path, &lang, sounds);
    if found.is_empty() {
        found = existing_sounds(&voice.path, FALLBACK_LANGUAGE, sounds);
    }
    // not every voice has jokes: better another voice than silence
    if found.is_empty() {
        found = list_voices().iter()
            .map(|v| existing_sounds(&v.path, FALLBACK_LANGUAGE, sounds))
            .find(|f| !f.is_empty())
            .unwrap_or_default();
    }
    if found.is_empty() && !sounds.is_empty() {
        warn!("Sounds not found: {:?} (lang: {})", sounds, lang);
    }
    play_random_path(&found);
}

// Play a preview sound for a specific voice
pub fn play_preview(voice_id: &str) {
    let voice = match get_voice(voice_id) {
        Some(v) => v,
        None => {
            warn!("Voice not found for preview: {}", voice_id);
            return;
        }
    };
    
    let lang = get_current_language();
    
    let reactions = match voice.reactions.get(&lang) {
        Some(r) => r,
        None => {
            warn!("No reactions for language {} in voice {}", lang, voice_id);
            return;
        }
    };
    
    // pick from reply, ok, or greet sounds for preview
    let sounds: Vec<&String> = reactions.reply.iter()
        .chain(reactions.ok.iter())
        .chain(reactions.greet.iter())
        .collect();
    
    if sounds.is_empty() {
        warn!("No preview sounds for voice: {}", voice_id);
        return;
    }
    
    let sound_name = sounds.choose(&mut rand::thread_rng()).unwrap();
    
    if let Some(path) = find_sound_file(&voice.path, &lang, sound_name) {
        debug!("Playing preview: {:?}", path);
        audio::play_sound(&path);
    }
}


// shortcuts
pub fn play_greet() { play(structs::Reaction::Greet); } // app startup
pub fn play_reply() { play(structs::Reaction::Reply); } // wake word detected
pub fn play_ok() { play(structs::Reaction::Ok); } // command executed
pub fn play_not_found() { play(structs::Reaction::NotFound); }
pub fn play_thanks() { play(structs::Reaction::Thanks); }
pub fn play_error() { play(structs::Reaction::Error); }
pub fn play_goodbye() { play(structs::Reaction::Goodbye); }

#[cfg(test)]
mod tests {
    use super::*;

    fn shipped_voices() -> Vec<structs::VoiceConfig> {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resources/sound/voices");
        fs::read_dir(dir).unwrap().flatten()
            .filter(|e| e.path().join("voice.toml").exists())
            .map(|e| load_voice_config(&e.path().join("voice.toml"), &e.path()).unwrap())
            .collect()
    }

    #[test]
    fn every_voice_answers_in_every_language() {
        let voices = shipped_voices();
        assert!(!voices.is_empty());
        for voice in &voices {
            for lang in crate::i18n::SUPPORTED_LANGUAGES {
                assert!(!reaction_sounds(voice, lang, |r| &r.reply).is_empty(), "{} {}: reply", voice.voice.id, lang);
                assert!(!reaction_sounds(voice, lang, |r| &r.ok).is_empty(), "{} {}: ok", voice.voice.id, lang);
            }
        }
    }

    #[test]
    fn empty_list_stays_silent() {
        let voice = shipped_voices().into_iter().find(|v| v.voice.id == "jarvis-remaster").unwrap();
        assert!(reaction_sounds(&voice, "en", |r| &r.greet).is_empty());
    }
}
