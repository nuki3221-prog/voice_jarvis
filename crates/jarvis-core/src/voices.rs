use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use rand::prelude::*;
use once_cell::sync::OnceCell;
use parking_lot::{Mutex, RwLock};
// use chrono::Timelike;

use crate::{DB, SOUND_DIR, audio, config, playback, time, words};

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

// lines of one situation: usual, sarcastic and dark. A single file is a pool too
#[derive(Clone, Default)]
struct Pool([Vec<PathBuf>; 3]);

// how often the assistant is sarcastic and how often it is dark, percent
const SARCASTIC: u32 = 20;
const DARK: u32 = 8;
// how often the answer to his name is a short one, percent
const SHORT_REPLIES: u32 = 85;

fn files_in(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(dir).into_iter().flatten().flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|e| ["mp3", "wav", "ogg"].iter().any(|x| e.eq_ignore_ascii_case(x))))
        .collect();
    files.sort();
    files
}

// a sound name is a file or a folder with files
fn pool(voice: &structs::VoiceConfig, lang: &str, name: &str) -> Option<Pool> {
    if name.is_empty() {
        return None;
    }
    if let Some(file) = find_sound_file(&voice.path, lang, name) {
        return Some(Pool([vec![file], vec![], vec![]]));
    }

    let dir = voice.path.join(lang).join(name);
    let level = |sub: &str| if sub.is_empty() { vec![] } else { files_in(&dir.join(sub)) };
    let pool = Pool([files_in(&dir), level(&voice.voice.sarcastic), level(&voice.voice.dark)]);
    pool.0.iter().any(|files| !files.is_empty()).then_some(pool)
}

// only the sounds that really exist, so a gap in a voice never means silence
fn existing_sounds(voice: &structs::VoiceConfig, lang: &str, names: &[String]) -> Vec<Pool> {
    names.iter().filter_map(|name| pool(voice, lang, name)).collect()
}

// sounds of a command: ok1, ok2... become one folder if the voice has it
fn command_sounds(voice: &structs::VoiceConfig, lang: &str, names: &[String]) -> Vec<Pool> {
    let Some(folders) = voice.sounds.get(lang) else {
        return existing_sounds(voice, lang, names);
    };

    let mut stems: Vec<&str> = names.iter().map(|n| n.trim_end_matches(|c: char| c.is_ascii_digit())).collect();
    stems.sort();
    stems.dedup();
    stems.into_iter()
        .flat_map(|stem| folders.get(stem).into_iter().flatten().filter_map(move |f| pool(voice, lang, f)).map(move |p| (stem, p)))
        // "Opening" fits better than "Done"
        .flat_map(|(stem, p)| vec![p; if stem == "ok" { 1 } else { 2 }])
        .collect()
}

fn choose(pools: &[Pool], serious: bool, recent: &[PathBuf]) -> Option<PathBuf> {
    let mut rng = rand::thread_rng();
    let level = match rng.gen_range(0..100) {
        _ if serious => 0,
        n if n < DARK => 2,
        n if n < DARK + SARCASTIC => 1,
        _ => 0,
    };

    for level in [level, 0, 1, 2] {
        if serious && level > 0 {
            break;
        }
        let with_lines: Vec<&Pool> = pools.iter().filter(|p| !p.0[level].is_empty()).collect();
        // not what he has just said. The longer ago he said it, the better
        let age = |file: &PathBuf| recent.iter().rev().position(|r| r == file).unwrap_or(usize::MAX);
        let oldest_in = |pool: &Pool| pool.0[level].iter().map(age).max().unwrap_or(0);
        let Some(oldest) = with_lines.iter().map(|p| oldest_in(p)).max() else { continue };
        let fresh: Vec<&Pool> = with_lines.into_iter().filter(|p| oldest_in(p) == oldest).collect();
        let pool = fresh.choose(&mut rng)?;
        let files: Vec<&PathBuf> = pool.0[level].iter().filter(|f| age(f) == oldest).collect();
        return files.choose(&mut rng).map(|f| f.to_path_buf());
    }
    None
}

// sounds of the active language, or the Russian ones if it has no files for them.
// an empty list in voice.toml means "stay silent" and is respected
fn reaction_sounds(
    voice: &structs::VoiceConfig,
    lang: &str,
    pick: impl Fn(&structs::VoiceReactions) -> &Vec<String>,
) -> Vec<Pool> {
    if let Some(reactions) = voice.reactions.get(lang) {
        let names = pick(reactions);
        let found = existing_sounds(voice, lang, names);
        if names.is_empty() || !found.is_empty() {
            return found;
        }
    }

    voice.reactions.get(FALLBACK_LANGUAGE)
        .map(|r| existing_sounds(voice, FALLBACK_LANGUAGE, pick(r)))
        .unwrap_or_default()
}

// what he has said lately
static RECENT: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
const REMEMBER: usize = 40;

// commands go one after another: a long line would only hold the next one up
static BRIEF: AtomicBool = AtomicBool::new(false);
const BRIEF_LINE: f32 = 2.5; // seconds

pub fn be_brief(brief: bool) {
    BRIEF.store(brief, Ordering::SeqCst);
}

fn is_brief(file: &Path) -> bool {
    hound::WavReader::open(file).is_ok_and(|wav| wav.duration() as f32 / wav.spec().sample_rate as f32 <= BRIEF_LINE)
}

// the short lines, or all of them if there is no short one
fn brief_lines(pools: &[Pool]) -> Vec<Pool> {
    let short: Vec<Pool> = pools.iter()
        .map(|pool| Pool(pool.0.clone().map(|files| files.into_iter().filter(|file| is_brief(file)).collect())))
        .filter(|pool| pool.0.iter().any(|files| !files.is_empty()))
        .collect();
    if short.is_empty() { pools.to_vec() } else { short }
}

// the words of the last line: files are named after what is said in them
pub fn last_line() -> String {
    RECENT.lock().last().and_then(|path| path.file_stem()).map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
}

fn play_random_path(pools: &[Pool], serious: bool) {
    play_random_lower(pools, serious, 0.0);
}

fn play_random_lower(pools: &[Pool], serious: bool, lower: f32) {
    let short = BRIEF.load(Ordering::SeqCst).then(|| brief_lines(pools));
    let mut recent = RECENT.lock();
    if let Some(path) = choose(short.as_deref().unwrap_or(pools), serious, &recent) {
        debug!("Playing: {:?}", path);
        ANNOUNCING.store(false, Ordering::SeqCst);
        audio::play_lower(&path, lower);
        recent.push(path);
        if recent.len() > REMEMBER {
            recent.remove(0);
        }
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
    let short = rand::thread_rng().gen_range(0..100) < SHORT_REPLIES;
    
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
        structs::Reaction::Reply if short && !reactions.reply_short.is_empty() => &reactions.reply_short,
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
    play_random_path(&sounds, false);
}

// "Время/{hour}": the folder depends on the clock. The hour is the nearest one
fn fill(name: &str, now: chrono::NaiveDateTime) -> String {
    use chrono::{Datelike, Timelike};
    const DAYS: [&str; 7] = ["Понедельник", "Вторник", "Среда", "Четверг", "Пятница", "Суббота", "Воскресенье"];
    let part = match time::TimeOfDay::now() {
        time::TimeOfDay::Morning => "Утро",
        time::TimeOfDay::Day => "День",
        time::TimeOfDay::Evening => "Вечер",
        time::TimeOfDay::Night => "Ночь",
    };
    name.replace("{hour}", &(now + chrono::Duration::minutes(30)).hour().to_string())
        .replace("{weekday}", DAYS[now.weekday().num_days_from_monday() as usize])
        .replace("{part}", part)
}

pub fn play_for_command(id: &str, sounds: &[String]) {
    let voice = match get_current_voice() {
        Some(v) => v,
        None => {
            warn!("No current voice set");
            return;
        }
    };
    if sounds.is_empty() {
        return;
    }
    
    let lang = get_current_language();
    for lang in [lang.as_str(), FALLBACK_LANGUAGE] {
        let Some(name) = voice.commands.get(lang).and_then(|c| c.get(id)) else { continue };
        let own = pool(voice, lang, &fill(name, chrono::Local::now().naive_local()));
        if let Some(own) = own {
            return play_random_path(&[own], false);
        }
    }

    let mut found = command_sounds(voice, &lang, sounds);
    if found.is_empty() {
        found = command_sounds(voice, FALLBACK_LANGUAGE, sounds);
    }
    // not every voice has jokes: better another voice than silence
    if found.is_empty() {
        found = list_voices().iter()
            .map(|v| command_sounds(v, FALLBACK_LANGUAGE, sounds))
            .find(|f| !f.is_empty())
            .unwrap_or_default();
    }
    if found.is_empty() {
        warn!("Sounds not found: {:?} (lang: {})", sounds, lang);
    }
    let serious = voice.voice.serious.iter().any(|start| id.starts_with(start.as_str()));
    play_random_path(&found, serious);
}

// he may joke about this command being repeated
pub fn may_tease(id: &str) -> bool {
    // "thank you" and a talk are not requests, checks have their own report
    const NOT_REQUESTS: [&str; 5] = ["talk_", "jarvis_", "check_", "mic_", "counter"];
    if NOT_REQUESTS.iter().any(|start| id.starts_with(start)) {
        return false;
    }
    get_current_voice().is_some_and(|voice| !voice.voice.serious.iter().any(|start| id.starts_with(start.as_str())))
}

const EVENT_HOUR: &str = "hour";
// the hour is told quieter in the evening and at night, decibels
const LATE_LOWER: f32 = 10.0;

fn is_late(hour: u32) -> bool {
    !(8..20).contains(&hour)
}
// what is being said now was not asked for
static ANNOUNCING: AtomicBool = AtomicBool::new(false);

// Something he says by himself. It never talks over a film, music or a command being given
pub fn announce(event: &str, listening: bool) -> Result<(), &'static str> {
    if listening || playback::quiet_for() < playback::QUIET {
        return Err("Busy");
    }
    play_event(event)?;
    ANNOUNCING.store(true, Ordering::SeqCst);
    Ok(())
}

// he was called: what he was telling by himself can wait
pub fn stop_announcement() {
    if ANNOUNCING.swap(false, Ordering::SeqCst) && !audio::remaining().is_zero() {
        info!("Called by name, the announcement is cut short");
        audio::stop();
    }
}

// a remark about something that has happened on the computer.
pub fn play_event(event: &str) -> Result<(), &'static str> {
    const NOTHING: &str = "Nothing to say";
    if !audio::remaining().is_zero() {
        return Err("Busy");
    }
    let voice = get_current_voice().ok_or(NOTHING)?;
    let lang = get_current_language();

    let pools = [lang.as_str(), FALLBACK_LANGUAGE].into_iter()
        .filter_map(|lang| {
            let names: Vec<String> = voice.events.get(lang)?.get(event)?.iter().map(|name| fill(name, chrono::Local::now().naive_local())).collect();
            Some(existing_sounds(voice, lang, &names))
        })
        .find(|pools| !pools.is_empty());
    // a joke about the time is good once, not every hour
    let hour = event == EVENT_HOUR;
    let lower = if hour && is_late(chrono::Timelike::hour(&chrono::Local::now())) { LATE_LOWER } else { 0.0 };
    play_random_lower(&pools.ok_or(NOTHING)?, hour, lower);
    Ok(())
}

// any text, if the voice has an archive with all of its words
pub fn speak(text: &str) -> Result<(), String> {
    let voice = get_current_voice().ok_or("Nothing to say")?;
    let folder = [get_current_language().as_str(), FALLBACK_LANGUAGE].into_iter()
        .map(|lang| voice.path.join(lang)).find(|dir| dir.join("words.tsv").is_file()).ok_or("Nothing to say")?;
    let phrase = words::make(&folder, text)?;
    if !audio::remaining().is_zero() {
        return Err("Busy".into());
    }
    ANNOUNCING.store(false, Ordering::SeqCst);
    audio::play_sound(&phrase);
    Ok(())
}

// events the current voice has words for
pub fn list_events() -> Vec<String> {
    get_current_voice()
        .and_then(|v| {
            let lang = Some(get_current_language()).filter(|lang| v.events.contains_key(lang)).unwrap_or(FALLBACK_LANGUAGE.to_string());
            Some((v, v.events.get(&lang)?, lang))
        })
        // a line may be described before it is recorded
        .map(|(v, events, lang)| events.iter()
            .filter(|(_, names)| names.iter().any(|name| name.contains('{') || pool(v, &lang, name).is_some()))
            .map(|(event, _)| event.clone()).collect())
        .unwrap_or_default()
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
    let names: Vec<String> = [&reactions.reply, &reactions.ok, &reactions.greet].into_iter().flatten().cloned().collect();
    let sounds = existing_sounds(voice, &lang, &names);
    if sounds.is_empty() {
        warn!("No preview sounds for voice: {}", voice_id);
        return;
    }
    play_random_path(&sounds, false);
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
    fn hour_and_day_of_the_line() {
        let at = |text: &str| chrono::NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M").unwrap();
        for (now, hour) in [("2026-12-26 12:25", "12"), ("2026-12-26 12:40", "13"), ("2026-12-26 12:30", "13"), ("2026-12-26 23:45", "0"), ("2026-12-27 00:10", "0")] {
            assert_eq!(fill("Время/{hour}", at(now)), format!("Время/{}", hour));
        }
        assert_eq!(fill("День недели/{weekday}", at("2026-12-26 23:45")), "День недели/Суббота");
        assert_eq!(fill("Houdini", at("2026-12-26 23:45")), "Houdini");
    }

    #[test]
    fn silent_over_a_film_but_not_to_a_request() {
        // there is no voice in a test, so what is let through ends with "Nothing to say"
        std::env::set_var("JARVIS_PLAYBACK", "on");
        assert_eq!(announce("hour", false), Err("Busy"));
        assert_eq!(play_event("check_start"), Err("Nothing to say"));
        std::env::set_var("JARVIS_PLAYBACK", "off");
        assert_eq!(announce("hour", false), Err("Nothing to say"));
        assert_eq!(announce("hour", true), Err("Busy"));
        std::env::remove_var("JARVIS_PLAYBACK");
    }

    #[test]
    fn says_everything_before_repeating() {
        let names = ["a", "b", "c", "d", "e"].map(PathBuf::from);
        let pools: Vec<Pool> = names.iter().map(|n| Pool([vec![n.clone()], vec![], vec![]])).collect();
        let mut said: Vec<PathBuf> = Vec::new();
        for _ in 0..10 {
            said.push(choose(&pools, false, &said).unwrap());
        }
        for part in said.chunks(5) {
            let mut part = part.to_vec();
            part.sort();
            assert_eq!(part, names);
        }
    }

    #[test]
    fn the_hour_is_quieter_from_eight_to_eight() {
        assert!([20, 21, 23, 0, 7].into_iter().all(is_late));
        assert!(![8, 12, 19].into_iter().any(is_late));
    }

    #[test]
    fn short_lines_between_commands() {
        let dir = std::env::temp_dir().join(format!("jarvis-brief-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let spec = hound::WavSpec { channels: 1, sample_rate: 8000, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
        let line = |name: &str, seconds: u32| {
            let mut wav = hound::WavWriter::create(dir.join(name), spec).unwrap();
            (0..8000 * seconds).for_each(|_| wav.write_sample(0i16).unwrap());
            wav.finalize().unwrap();
            dir.join(name)
        };
        let (short, long) = (line("short.wav", 1), line("long.wav", 5));
        let both = Pool([vec![short.clone(), long.clone()], vec![long.clone()], vec![]]);
        assert_eq!(brief_lines(&[both])[0].0, [vec![short], vec![], vec![]]);
        // "Houdini" has one long line: it is still better than silence
        assert_eq!(brief_lines(&[Pool([vec![long.clone()], vec![], vec![]])])[0].0[0], [long]);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn empty_list_stays_silent() {
        let voice = shipped_voices().into_iter().find(|v| v.voice.id == "jarvis-remaster").unwrap();
        assert!(reaction_sounds(&voice, "en", |r| &r.greet).is_empty());
    }

    #[test]
    fn lines_from_folders() {
        let dir = std::env::temp_dir().join(format!("jarvis-voice-{}", std::process::id()));
        for file in ["Done/yes.wav", "Done/joke/a.wav", "Done/dark/b.wav", "Open/open.wav", "Open/readme.txt", "Houdini/h.wav"] {
            let path = dir.join("ru").join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "").unwrap();
        }
        let mut voice: structs::VoiceConfig = toml::from_str(r#"
            [voice]
            id = "v"
            name = "V"
            languages = ["ru"]
            serious = ["volume_"]
            sarcastic = "joke"
            dark = "dark"
            [reactions.ru]
            ok = ["Done"]
            [sounds.ru]
            ok = ["Done"]
            open = ["Open"]
            [commands.ru]
            houdini_open = "Houdini"
        "#).unwrap();
        voice.path = dir.clone();
        let names = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let share = |pools: &[Pool], serious, name: &str| (0..4000)
            .filter(|_| choose(pools, serious, &[]).unwrap().file_stem().unwrap() == name).count() / 40;

        let done = command_sounds(&voice, "ru", &names(&["ok1", "ok2", "ok30"]));
        assert_eq!(done.len(), 1);
        assert!((16..=24).contains(&share(&done, false, "a")));
        assert!((5..=11).contains(&share(&done, false, "b")));
        assert_eq!(share(&done, true, "yes"), 100);

        // the folder has one file: a repeat is better than silence
        let last = dir.join("ru/Open/open.wav");
        let open = command_sounds(&voice, "ru", &names(&["open1", "unknown7"]));
        assert_eq!(choose(&open, false, &[last.clone()]), Some(last));
        assert_eq!(reaction_sounds(&voice, "ru", |r| &r.ok).len(), 1);
        assert!(command_sounds(&voice, "ru", &names(&["joke1"])).is_empty());

        fs::remove_dir_all(dir).unwrap();
    }
}
