use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use jarvis_core::{audio, duck, playback, audio_buffer::AudioRingBuffer, audio_processing, mic_phrase::{self, MicPhrase}, commands::{self, brands, by_sound::Sounds, names, matcher::{self, Found}, JCommandsList, SlotValue}, config, listener, recorder, stt::{self, gigaam::Sound}, COMMANDS_LIST, intent, voices, ipc::{self, IpcEvent}, i18n, slots};
use once_cell::sync::OnceCell;

use crate::{brain, context::{self, Next}, hotkey, programs, should_stop};

// what was said and whether other words may stand before the command
type Said = (Sound, bool);

static MUTED: AtomicBool = AtomicBool::new(false);
// a command is being given
static LISTENING: AtomicBool = AtomicBool::new(false);

const CMD_MIC_OFF: &str = "mic_off";
const CMD_MIC_ON: &str = "mic_on";
const CMD_QUIETER: &str = "jarvis_quieter";
const CMD_LOUDER: &str = "jarvis_louder";
// takes any words
const CMD_SEARCH: &str = "search_google";
// closes any open program
pub const CMD_CLOSE: &str = "close_by_name";
// they close whatever is in front, and he has named something else
const NOT_BY_NAME: &[&str] = &["window_close", "tab_close"];
// tasks for Claude, Gemini and ChatGPT, to the last word, and how their names begin
const TASKS: &[(&str, &[&str])] = &[
    ("claude_task", &["кло", "claude"]),
    ("gemini_task", &["джемин", "гемин", "джимин", "gemini"]),
    ("chatgpt_task", &["гпт", "джипити", "жпт", "gpt", "chatgpt"]),
];

pub fn is_task(id: &str) -> bool {
    TASKS.iter().any(|(task, _)| *task == id)
}
// an answer to any words
const CMD_TALK: &str = "talk_other";

pub fn is_muted() -> bool {
    MUTED.load(Ordering::SeqCst)
}

pub fn is_listening() -> bool {
    LISTENING.load(Ordering::SeqCst)
}

pub fn set_muted(muted: bool) {
    MUTED.store(muted, Ordering::SeqCst);
    if muted {
        context::forget();
    }
    ipc::send(IpcEvent::Muted { muted });
}

// VAD state machine
#[derive(Debug, Clone, Copy, PartialEq)]
enum VadState {
    WaitingForVoice,
    VoiceActive,
}

pub fn start(text_cmd_rx: Receiver<String>, rt: &tokio::runtime::Runtime) -> Result<(), ()> {
    main_loop(text_cmd_rx, rt)
}

fn main_loop(text_cmd_rx: Receiver<String>, rt: &tokio::runtime::Runtime) -> Result<(), ()> {
    let frame_length: usize = 512;
    let sample_rate: usize = 16000;
    let mut frame_buffer: Vec<i16> = vec![0; frame_length];
    
    // ring buffer: keeps last 5 seconds of audio (pre-roll)
    let mut audio_buffer = AudioRingBuffer::new(5.0, frame_length, sample_rate);

    let mut mic_phrase = MicPhrase::new();
    let mut was_muted = false;

    // VAD state
    let mut vad_state = VadState::WaitingForVoice;
    let mut silence_frames: u32 = 0;
    
    // how many frames of silence before we consider speech ended
    // 1.5 seconds = 1.5 * (16000 / 512) ≈ 47 frames
    let silence_threshold: u32 = ((1.5 * sample_rate as f32) / frame_length as f32) as u32;
    
    crate::engine::watch_timers();
    if !playback::playing() {
        voices::play_greet();
    }

    // without a microphone he still obeys the phone, and starts to listen when one is connected
    if recorder::start_recording().is_err() {
        warn!("Cannot start recording, waiting for a microphone.");
    }

    ipc::send(IpcEvent::Idle);

    // ### WAKE WORD DETECTION LOOP
    'wake_word: loop {
        if should_stop() {
            info!("Stop signal received, shutting down...");
            voices::play_goodbye();
            ipc::send(IpcEvent::Stopping);
            break;
        }

        if let Ok(text) = text_cmd_rx.try_recv() {
            process_text_command(&text, &rt);
            continue 'wake_word;
        }

        recorder::read_microphone(&mut frame_buffer);

        // the microphone is read anyway: one phrase turns it on again
        if is_muted() {
            // a press now is not for later
            hotkey::pressed();
            if !was_muted {
                was_muted = true;
                mic_phrase.reset();
            }
            // his own voice cannot turn it on
            if audio::remaining().is_zero() && mic_phrase.hear(&frame_buffer) {
                info!("The phrase that turns the microphone on");
                set_muted(false);
                // he goes on at once: "запусти аудиоканал спутник, открой ютуб"
                let mut heard = mic_phrase.heard();
                audio_processing::reset();
                let mut voiced = 0;
                for _ in 0..GOES_ON {
                    recorder::read_microphone(&mut frame_buffer);
                    voiced += u32::from(audio_processing::process(&frame_buffer).is_voice);
                    heard.push(frame_buffer.clone());
                }
                stt::reset_speech_recognizer();
                if voiced * 2 > GOES_ON {
                    listen_for_command(&mut frame_buffer, &rt, frame_length, sample_rate, Call::MicPhrase(heard));
                } else {
                    if voices::play_event("mic_on").is_err() {
                        voices::play_reply();
                    }
                    listen_for_command(&mut frame_buffer, &rt, frame_length, sample_rate, Call::Ready);
                }
            }
            if vad_state == VadState::VoiceActive {
                stt::reset_wake_recognizer();
                stt::reset_speech_recognizer();
                vad_state = VadState::WaitingForVoice;
            }
            audio_buffer.clear();
            continue 'wake_word;
        }
        was_muted = false;

        if hotkey::pressed() {
            info!("Called by the hotkey");
            voices::stop_announcement();
            ipc::send(IpcEvent::WakeWordDetected);
            stt::reset_wake_recognizer();
            stt::reset_speech_recognizer();
            audio_processing::reset();
            listen_for_command(&mut frame_buffer, &rt, frame_length, sample_rate, Call::Ready);
            vad_state = VadState::WaitingForVoice;
            silence_frames = 0;
            audio_buffer.clear();
            continue 'wake_word;
        }

        let processed = audio_processing::process(&frame_buffer);
        
        match vad_state {
            VadState::WaitingForVoice => {
                // always buffer audio
                audio_buffer.push(&frame_buffer);
                
                if processed.is_voice {
                    // voice started! flush buffer to Vosk
                    info!("VAD: Voice started, flushing {} buffered frames", audio_buffer.len());
                    
                    for buffered_frame in audio_buffer.drain_all() {
                        listener::data_callback(&buffered_frame);
                    }
                    
                    vad_state = VadState::VoiceActive;
                    silence_frames = 0;
                }
            }
            
            VadState::VoiceActive => {
                // dual-feed: speech recognizer gets frames in parallel with wake word detector
                let _ = stt::recognize(&frame_buffer, false);

                // feed to wake word detector
                if let Some(_keyword_index) = listener::data_callback(&frame_buffer) {
                    // WAKE WORD DETECTED!
                    info!("Wake word activated!");
                    duck::quiet();
                    voices::stop_announcement();
                    ipc::send(IpcEvent::WakeWordDetected);
                    
                    stt::reset_wake_recognizer();
                    audio_processing::reset();

                    // brief sniff to keep feeding STT while transitioning
                    let sniff_frames = ((0.3 * sample_rate as f32) / frame_length as f32) as u32;
                    for _ in 0..sniff_frames {
                        recorder::read_microphone(&mut frame_buffer);
                        audio_processing::process(&frame_buffer);
                        stt::recognize(&frame_buffer, false);
                    }

                    listen_for_command(&mut frame_buffer, &rt, frame_length, sample_rate, Call::Name);

                    // reset state after command
                    vad_state = VadState::WaitingForVoice;
                    silence_frames = 0;
                    audio_buffer.clear();
                    
                    continue 'wake_word;
                }
                
                // track silence
                if processed.is_voice {
                    silence_frames = 0;
                } else {
                    silence_frames += 1;
                    
                    if silence_frames > silence_threshold {
                        debug!("VAD: Silence timeout, returning to wait state");
                        vad_state = VadState::WaitingForVoice;
                        silence_frames = 0;
                        stt::reset_wake_recognizer();
                        stt::reset_speech_recognizer(); // reset since we were dual-feeding
                    }
                }
            }
        }
    }

    duck::back_now();
    recorder::stop_recording().ok();
    ipc::send(IpcEvent::Stopping);

    Ok(())
}


// how he was called
enum Call {
    Name,                       // the recognizer has heard the name already, and maybe a command after it
    Ready,                      // the keys, or the phrase of the microphone: the command is still to come
    MicPhrase(Vec<Vec<i16>>),   // the phrase of the microphone with a command after it
}

// about a third of a second: does he go on talking?
const GOES_ON: u32 = 10;

// the sound leaves the speakers a bit later than it is played
const ECHO_FRAMES: u32 = 5;
const FRAME: Duration = Duration::from_millis(32);

// In headphones he does not hear himself, and what is said over his answer is the next command.
// Nobody knows what he is played through, so he finds out: two answers in a row, or the first second
// of this one, have to be without a voice in the microphone
const NO_ECHO: u32 = 2;
const NO_ECHO_FRAMES: usize = 38;
static WITHOUT_ECHO: AtomicU32 = AtomicU32::new(0);
// frames with a voice: a word, not a click
const SOME_VOICE: usize = 5;
const INTERRUPTS: usize = 10;

// Until he has finished talking, or has been interrupted. Returns what the user has said meanwhile,
// if it can be told from his own voice.
// `read`: when the microphone was read last, the frames after it have been waiting
fn hear_out(frame_buffer: &mut [i16], read: Instant) -> Vec<Vec<i16>> {
    // said before he began to answer, so it cannot be his
    let waiting = audio::started().map_or(Duration::ZERO, |at| at.saturating_duration_since(read)).min(recorder::KEPT);
    let before = (waiting.as_millis() / FRAME.as_millis()) as usize;

    let mut frames: Vec<(Vec<i16>, bool)> = Vec::new();
    let mut echo = 0;
    let mut over = 0;
    let mut no_echo = WITHOUT_ECHO.load(Ordering::SeqCst) >= NO_ECHO;
    while (!audio::remaining().is_zero() || echo < ECHO_FRAMES) && !should_stop() {
        echo = if audio::remaining().is_zero() { echo + 1 } else { 0 };
        recorder::read_microphone(frame_buffer);
        let voiced = audio_processing::process(frame_buffer).is_voice;
        frames.push((frame_buffer.to_vec(), voiced));
        if frames.len() <= before {
            continue;
        }
        over += usize::from(voiced);
        no_echo = no_echo || (over == 0 && frames.len() - before >= NO_ECHO_FRAMES);
        let interrupted = no_echo && over >= INTERRUPTS;
        if (interrupted || hotkey::pressed()) && !audio::remaining().is_zero() {
            info!("Interrupted, listening");
            audio::stop();
            break;
        }
    }

    let before = before.min(frames.len());
    // half a second tells nothing about an echo
    if over < SOME_VOICE && frames.len() - before > 30 {
        WITHOUT_ECHO.fetch_add(1, Ordering::SeqCst);
    } else if over >= SOME_VOICE && !no_echo {
        WITHOUT_ECHO.store(0, Ordering::SeqCst);
    }
    if !no_echo {
        frames.truncate(before);
    }
    if frames.iter().filter(|(_, voiced)| *voiced).count() < SOME_VOICE {
        return Vec::new();
    }
    // the beginning of a word is quiet
    let first = frames.iter().position(|(_, voiced)| *voiced).unwrap_or(0).saturating_sub(10);
    info!("The next phrase has begun during the answer");
    frames.drain(..first);
    frames.into_iter().map(|(frame, _)| frame).collect()
}

// his own words from the speakers: it was not headphones after all
fn is_own_line(text: &str) -> bool {
    if !says_the_same(text, &voices::last_line()) {
        return false;
    }
    WITHOUT_ECHO.store(0, Ordering::SeqCst);
    true
}

// most of what was heard is in the line
fn says_the_same(heard: &str, line: &str) -> bool {
    let words = |text: &str| matcher::normalize(&brands::to_russian(&matcher::normalize(text))).split(' ').map(String::from).collect::<Vec<_>>();
    let (heard, line) = (words(heard), words(line));
    let near = |a: &str, b: &str| seqdiff::ratio(&a.chars().collect::<Vec<_>>(), &b.chars().collect::<Vec<_>>()) >= 80.0;
    let known = heard.iter().filter(|word| line.iter().any(|w| near(w, word))).count();
    heard.len() > 1 && known * 10 >= heard.len() * 7
}

// How long the next command needs no name, JARVIS_DIALOG seconds. Zero: the name before every command
fn dialog() -> Duration {
    static DIALOG: OnceCell<Duration> = OnceCell::new();
    *DIALOG.get_or_init(|| Duration::from_secs(std::env::var("JARVIS_DIALOG").ok().and_then(|s| s.trim().parse().ok()).unwrap_or(config::DIALOG_SECONDS).min(60)))
}

// unknown phrases in a row before the assistant goes back to sleep
const MAX_MISSES: u32 = 2;

fn listen_for_command(frame_buffer: &mut [i16], rt: &tokio::runtime::Runtime, frame_length: usize, sample_rate: usize, call: Call) {
    LISTENING.store(true, Ordering::SeqCst);
    duck::quiet();
    recognize_command(frame_buffer, rt, frame_length, sample_rate, call);
    voices::be_brief(false);
    stt::reset_wake_recognizer();
    stt::reset_speech_recognizer(); // NOW reset, after command is done
    audio_processing::reset();
    // he was listening already
    hotkey::pressed();
    LISTENING.store(false, Ordering::SeqCst);
    duck::back();
    ipc::send(IpcEvent::Idle);
}

// Voice recognition for command after wake word
fn recognize_command(
    frame_buffer: &mut [i16],
    rt: &tokio::runtime::Runtime,
    frame_length: usize,
    sample_rate: usize,
    call: Call
) {
    let mut audio_buffer = AudioRingBuffer::new(2.0, frame_length, sample_rate);
    let prefed_audio = matches!(call, Call::Name);
    let mut after_mic_phrase = matches!(call, Call::MicPhrase(_));
    // what was said while he was talking, it is heard before the microphone
    let mut waiting: VecDeque<Vec<i16>> = match call {
        Call::MicPhrase(frames) => frames.into(),
        _ => VecDeque::new(),
    };
    let mut vad_state = if prefed_audio {
        VadState::VoiceActive
    } else {
        VadState::WaitingForVoice
    };
    let mut silence_frames: u32 = 0;
    let mut start = Instant::now();
    let mut read = Instant::now();
    // a command is done, and the next one may follow without the name
    let mut dialog_goes_on = false;
    let mut told: Option<bool> = None;
    let mut first_recognition = prefed_audio;
    // the words are meant for him
    let mut called = true;
    let mut misses = 0;
    
    // longer silence threshold for commands (user might pause to think)
    let frames_in = |time: Duration| (time.as_secs_f32() * sample_rate as f32 / frame_length as f32) as u32;
    
    loop {
        if crate::should_stop() || is_muted() {
            return;
        }
        
        // he hears himself through the microphone and takes his own words for a command
        if !audio::remaining().is_zero() {
            waiting.extend(hear_out(frame_buffer, read));
            read = Instant::now();
            stt::reset_speech_recognizer();
            audio_processing::reset();
            audio_buffer.clear();
            vad_state = VadState::WaitingForVoice;
            silence_frames = 0;
            start = Instant::now();
            continue;
        }

        // he is all ears only now, not while he was talking
        if told != Some(dialog_goes_on) {
            told = Some(dialog_goes_on);
            ipc::send(if dialog_goes_on { IpcEvent::Waiting } else { IpcEvent::Listening });
        }
        let silence_threshold = frames_in(if dialog_goes_on { dialog() } else { config::COMMAND_SILENCE });

        match waiting.pop_front() {
            Some(frame) => frame_buffer.copy_from_slice(&frame),
            None => {
                recorder::read_microphone(frame_buffer);
                read = Instant::now();
            }
        }
        let processed = audio_processing::process(frame_buffer);
        
        match vad_state {
            VadState::WaitingForVoice => {
                audio_buffer.push(frame_buffer);
                
                if processed.is_voice {
                    // flush buffer to STT
                    for buffered_frame in audio_buffer.drain_all() {
                        stt::recognize(&buffered_frame, false);
                    }
                    vad_state = VadState::VoiceActive;
                    silence_frames = 0;
                } else {
                    silence_frames += 1;
                    
                    if silence_frames > silence_threshold {
                        info!("Long silence detected, returning to wake word mode.");
                        return;
                    }
                }
            }
            
            VadState::VoiceActive => {
                // feed to STT
                if let Some(mut recognized_voice) = stt::recognize(frame_buffer, false) {
                    if !recognized_voice.is_empty() {
                        ipc::send(IpcEvent::Processing);
                        told = None;
                    }
                    let sound = stt::listen_again();
                    if let Some(sound) = &sound {
                        recognized_voice = sound.text.clone();
                    }
                    // a talk in the room is not written down
                    if called {
                        info!("Recognized voice: {}", recognized_voice);
                    }
                    if is_own_line(&recognized_voice) {
                        info!("It was his own voice");
                        continue;
                    }

                    recognized_voice = recognized_voice.to_lowercase();
                    
                    // check if wake word repeated (reactivate)
                    let wake_phrases = config::get_wake_phrases(&i18n::get_language());
                    let after_phrase = std::mem::take(&mut after_mic_phrase).then(|| mic_phrase::after(&recognized_voice)).flatten();
                    let addressed = after_wake_word(&recognized_voice, wake_phrases).or(after_phrase);

                    // the first phrase is the call itself: it may hold words said before
                    // the name, or the name misheard. Nothing useful in it = just a call
                    let words = |text: &str| text.split_whitespace().count();
                    let said: Option<Said> = sound.map(|sound| match addressed {
                        Some(rest) => (sound.skip_words(words(&recognized_voice) - words(rest)), false),
                        None => (sound, first_recognition),
                    });
                    called = called || addressed.is_some();
                    let only_called = match addressed {
                        Some(rest) => rest.is_empty(),
                        None => first_recognition && !is_known_command(&recognized_voice, said.as_ref(), rt),
                    };
                    first_recognition = false;

                    if only_called {
                        // over a film the lit reactor is enough of an answer
                        let silent = playback::playing();
                        info!("Called by name, waiting for a command{}", if silent { ", without a word: something is playing" } else { "" });
                        if !silent {
                            voices::play_reply();
                        }
                        stt::reset_speech_recognizer();
                        dialog_goes_on = false;

                        vad_state = VadState::WaitingForVoice;
                        silence_frames = 0;
                        start = Instant::now();
                        audio_buffer.clear();
                        continue;
                    }

                    if let Some(rest) = addressed {
                        info!("Wake word + command: '{}'", rest);
                        recognized_voice = rest.to_string();
                    }
                    
                    recognized_voice = recognized_voice.trim().to_string();
                    
                    if recognized_voice.len() < 5 {
                        debug!("Ignoring too short recognition: '{}'", recognized_voice);
                        continue;
                    }

                    if recognized_voice.is_empty() {
                        continue;
                    }
                    
                    // execute command and check if we should chain
                    let outcome = execute_command(&recognized_voice, said.as_ref(), called, rt);

                    if outcome == Outcome::NotFound && !called {
                        // somebody talks in the room. It neither ends the dialog nor makes it longer
                        stt::reset_speech_recognizer();
                        vad_state = VadState::WaitingForVoice;
                        audio_buffer.clear();
                        continue;
                    }
                    // after a command he hears other people too, so only a clear command counts
                    called = outcome == Outcome::NotFound;

                    // misheard once: let the user repeat without calling again
                    if outcome == Outcome::NotFound {
                        misses += 1;
                    }
                    let keep_listening = (outcome == Outcome::Chain && !dialog().is_zero())
                        || (outcome == Outcome::NotFound && misses < MAX_MISSES);
                    
                    if keep_listening {
                        // chain: reset and continue listening
                        if outcome == Outcome::Chain {
                            info!("Waiting for the next command, no name needed");
                            dialog_goes_on = true;
                            misses = 0;
                            voices::be_brief(true);
                        }
                        stt::reset_speech_recognizer();
                        vad_state = VadState::WaitingForVoice;
                        silence_frames = 0;
                        start = Instant::now();
                        audio_buffer.clear();
                        continue;
                    } else {
                        // no chain: return to wake word
                        info!("No chain, returning to wake word mode.");
                        return;
                    }
                }
                
                // track silence
                if processed.is_voice {
                    silence_frames = 0;
                } else {
                    silence_frames += 1;
                    
                    if silence_frames > silence_threshold {
                        info!("Long silence detected, returning to wake word mode.");
                        return;
                    }
                }
            }
        }
        
        // timeout
        if waiting.is_empty() && start.elapsed() > config::CMS_WAIT_DELAY.max(if dialog_goes_on { dialog() } else { Duration::ZERO }) {
            info!("Command timeout, returning to wake word mode.");
            return;
        }
    }
}


fn process_text_command(text: &str, rt: &tokio::runtime::Runtime) {
    info!("Processing text command: {}", text);
    
    let filtered = text.trim();
    
    if filtered.is_empty() {
        ipc::send(IpcEvent::Idle);
        return;
    }
    
    // text commands never chain
    execute_command(filtered, None, true, rt);
    ipc::send(IpcEvent::Idle);
}


// Find a command by what was said (or written from the phone)
pub fn find_command<'a>(
    text: &str,
    said: Option<&Said>,
    commands_list: &'a [JCommandsList],
    rt: &tokio::runtime::Handle,
) -> Option<Found<'a>> {
    static SOUNDS: OnceCell<Sounds> = OnceCell::new();
    let by_sound = || {
        let (sound, any_start) = said?;
        SOUNDS.get_or_init(|| Sounds::new(commands_list)).find(sound, *any_start, commands_list)
    };
    let text = &matcher::plain_time(text, commands_list);
    // before the guesses: "закрой ворд" with Word open is not "закрой зону"
    let found = matcher::find_sure(text, commands_list)
        .or_else(|| open_program(text, commands_list))
        .or_else(by_sound)
        .or_else(|| matcher::find_similar(text, commands_list));
    if found.is_some() {
        return found;
    }

    // the classifier always has some answer, so it is only a hint
    let (intent_id, confidence) = rt.block_on(intent::classify(text))?;
    let (path, cmd) = intent::get_command_by_intent(commands_list, &intent_id)?;
    let trusted = matcher::plausible(text, cmd) && !cmd.needs_words();
    info!("Intent: {} (confidence: {:.2}, accepted: {})", intent_id, confidence, trusted);

    trusted.then(|| Found { path, cmd, slots: matcher::slots(text, cmd), how: "classifier", sure: confidence as f64 })
}

// The same, but the meaning counts too: "открой искусственный интеллект"
pub fn understand<'a>(
    text: &str,
    said: Option<&Said>,
    addressed: bool,
    commands_list: &'a [JCommandsList],
    rt: &tokio::runtime::Handle,
) -> Option<Found<'a>> {
    match find_command(text, said, commands_list, rt) {
        Some(found) if found.cmd.id == CMD_SEARCH => brain::better_search(text, commands_list).or(Some(found)),
        // "принтер не работает" only looks like the talk about something broken
        Some(found) if is_talk(found.cmd) && !found.cmd.get_phrases("ru").iter().any(|p| p == text) =>
            brain::find(text, addressed, commands_list).or(Some(found)),
        Some(found) => Some(found),
        None => {
            let found = brain::find(text, addressed, commands_list)
                // "не закрывай оперу": the model sees only "закрывай"
                .filter(|found| !text.starts_with("не ") || found.cmd.cmd_type == "voice")
                // "убери блендер": good if there is such a program
                .filter(|found| found.cmd.id != CMD_CLOSE || said_name(&found.slots)
                    .and_then(|name| names::closing(&format!("закрой {}", name)))
                    .is_some_and(|closing| !programs::by_words(&closing).is_empty()));
            // he named what to close: some other command of this kind would close a wrong thing
            match names::closing(text).filter(|closing| closing.sure && addressed) {
                Some(closing) if found.as_ref().is_none_or(|f| NOT_BY_NAME.contains(&f.cmd.id.as_str())) =>
                    close_command(&closing, commands_list),
                _ => found,
            }
        }
    }
}

fn open_program<'a>(text: &str, list: &'a [JCommandsList]) -> Option<Found<'a>> {
    let closing = names::closing(text)?;
    (!programs::by_words(&closing).is_empty()).then(|| close_command(&closing, list)).flatten()
}

fn said_name(slots: &matcher::Slots) -> Option<&str> {
    match slots.get("text") {
        Some(SlotValue::Text(name)) => Some(name),
        _ => None,
    }
}

fn close_command<'a>(closing: &names::Closing, list: &'a [JCommandsList]) -> Option<Found<'a>> {
    let (path, cmd) = commands::get_command_by_id(list, CMD_CLOSE)?;
    let name = if closing.any_game { "игру".to_string() } else { closing.name.clone() };
    if name.is_empty() {
        return None;
    }
    Some(Found { path, cmd, slots: matcher::Slots::from([("text".to_string(), SlotValue::Text(name))]), how: "open programs", sure: 1.0 })
}

// "закрой блендер" -> what was closed. The error is for the person
pub fn close_by_name(text: &str) -> Result<String, String> {
    let closing = names::closing(text)
        .or_else(|| names::closing(&format!("закрой {}", text)))
        .ok_or("Не сказано, что закрыть")?;
    let mut found = programs::by_words(&closing);
    if found.is_empty() && closing.sure {
        found.extend(programs::by_meaning(text, &closing));
    }
    if found.is_empty() {
        return Err(if closing.any_game { "Не вижу открытой игры".into() } else { format!("Не вижу открытой программы «{}»", closing.name) });
    }
    for program in &found {
        info!("Closing {}", program.label);
        programs::close(program)?;
    }
    Ok(found.into_iter().map(|p| p.label).collect::<Vec<_>>().join(", "))
}

fn is_talk(cmd: &commands::JCommand) -> bool {
    cmd.id.starts_with("talk_")
}

// Said without the name: it may be any talk in the room, so a likeness is not enough.
// "асо крутя заблокируеть на экран" once locked the computer
fn is_clear(found: &Found) -> bool {
    const LOSES: &[&str] = &["pc_", "jarvis_restart", "jarvis_terminate", "mic_", "trash_", "window_close", "tab_close", "close_", "explorer_restart"];
    let sure = match found.how {
        "sound" => found.sure >= 0.5,
        "similar" => found.sure >= 0.9,
        "classifier" => false,
        _ => true,
    };
    // these are done only for the very words
    let exact = found.how == "words" || found.how == "context" || found.how == "open programs";
    sure && !is_talk(found.cmd) && (exact || !LOSES.iter().any(|start| found.cmd.id.starts_with(start)))
}

#[derive(PartialEq, Debug)]
enum Outcome {
    Chain,      // done, keep listening for the next command
    Done,       // done or failed, back to the wake word
    NotFound,
}

fn is_known_command(text: &str, said: Option<&Said>, rt: &tokio::runtime::Runtime) -> bool {
    COMMANDS_LIST.get().is_some_and(|list| matches!(context::continues(text, false, list), Next::Repeat(_)) || understand(text, said, false, list, rt.handle()).is_some_and(|found| is_talk(found.cmd) || is_clear(&found)))
}

// What was said after the name. None if the name was not said
fn after_wake_word<'a>(text: &'a str, wake_phrases: &[&str]) -> Option<&'a str> {
    let mut rest = None;
    let mut pos = 0;

    for word in text.split_whitespace() {
        let end = pos + text[pos..].find(word)? + word.len();
        pos = end;

        let chars: Vec<char> = brands::word(word).chars().collect();
        let is_name = wake_phrases.iter().any(|phrase| {
            seqdiff::ratio(&phrase.chars().collect::<Vec<_>>(), &chars) >= config::VOSK_MIN_RATIO
        });
        if is_name {
            rest = Some(text[end..].trim());
        }
    }

    rest
}

// after a long line (a joke) the assistant waits for the name again
const LONG_SOUND: Duration = Duration::from_secs(8);
// a command repeated within this time is the same one again
const SAME_TALK: Duration = Duration::from_secs(5 * 60);

// what was said in place of {number} and {text}
pub fn values(text: &str, cmd: &commands::JCommand) -> matcher::Slots {
    let mut slots = matcher::slots(text, cmd);
    if let Some((_, names)) = TASKS.iter().find(|(id, _)| *id == cmd.id) {
        // "собери уровень с рекой" is a task as a whole, "поручи Клоду …" is one without the first words
        let count = |text: &str| text.split_whitespace().count();
        let first = count(text).saturating_sub(said_name(&slots).map_or(0, count));
        if !text.to_lowercase().split_whitespace().take(first).any(|w| names.iter().any(|name| w.starts_with(name))) || slots.is_empty() {
            slots.insert("text".into(), SlotValue::Text(text.to_string()));
        }
    }
    slots
}

// `called`: the words are meant for him, he was called by name
fn execute_command(text: &str, said: Option<&Said>, called: bool, rt: &tokio::runtime::Runtime) -> Outcome {
    let Some(commands_list) = COMMANDS_LIST.get() else {
        ipc::send(IpcEvent::Error { message: "Commands not loaded".to_string() });
        return Outcome::Done;
    };

    let text = matcher::plain_time(text, commands_list);
    let (text, again) = match context::continues(&text, called, commands_list) {
        Next::Repeat(found) => (text, Some(vec![(String::new(), found)])),
        Next::Plain(rest) => (rest, None),
        Next::New => (text, None),
        // a phrase of its own: "еще анекдот"
        Next::Unclear(question) => match matcher::find_sure(&text, commands_list) {
            Some(_) => (text, None),
            None => return ask_back(question, &text, called, commands_list),
        },
    };
    let text = text.as_str();

    // several commands in one phrase: "сверни окна и сделай тише"
    let task = || matcher::find_sure(text, commands_list).filter(|f| is_task(&f.cmd.id)).map(|mut f| {
        f.slots = values(text, f.cmd);
        vec![(text.to_string(), f)]
    });
    let found = again.or_else(task).or_else(|| matcher::split_by(text, |part| matcher::find_sure(part, commands_list)
            .or_else(|| open_program(part, commands_list))
            .or_else(|| matcher::find_similar(part, commands_list))))
        .or_else(|| understand(text, said, called, commands_list, rt.handle()).map(|f| vec![(text.to_string(), f)]))
        .filter(|found| called || found.iter().all(|(_, f)| is_clear(f)));

    let Some(found) = found else {
        if !called {
            // the words were not for him, so they are not written down
            decide("", None, "not addressed, ignored");
            return Outcome::NotFound;
        }
        ipc::send(IpcEvent::SpeechRecognized { text: text.to_string() });
        decide(text, None, if brain::ready() { "no command" } else { "no command, the model is not running" });
        // the model has read it and there is nothing to do: just an answer to his words
        match commands::get_command_by_id(commands_list, CMD_TALK) {
            Some((_, talk)) if brain::ready() => voices::play_for_command(&talk.id, &talk.get_sounds(&i18n::get_language())),
            _ => voices::play_not_found(),
        }
        ipc::send(IpcEvent::Error { message: format!("Command not found: {}", text) });
        return Outcome::NotFound;
    };

    ipc::send(IpcEvent::SpeechRecognized { text: text.to_string() });
    let mut outcome = Outcome::Done;
    let count = found.len();
    for (index, (part, found)) in found.into_iter().enumerate() {
        // let the previous one finish: the scripts work with the active window
        if index > 0 {
            std::thread::sleep(Duration::from_millis(700));
        }
        outcome = run_found(&part, found, index + 1 == count);
        if outcome == Outcome::Done {
            break;
        }
    }

    if outcome == Outcome::Chain && audio::remaining() > LONG_SOUND {
        return Outcome::Done;
    }
    outcome
}

// one line about every decision: what was heard, what was chosen, on what ground and what came of it
fn decide(heard: &str, chosen: Option<(&str, f64, &str)>, result: &str) {
    let (intent, sure, basis) = chosen.unwrap_or(("-", 0.0, "-"));
    // the text being dictated is nobody's business
    let heard = if intent == "type_text" { "..." } else { heard };
    info!("Decision: heard='{}' intent={} sure={:.2} basis={} result={}", heard, intent, sure, basis, result);
}

// it is not clear what to repeat or to close: he asks, and nothing is done
fn ask_back(question: &str, text: &str, called: bool, list: &[JCommandsList]) -> Outcome {
    if !called {
        decide("", None, "not addressed, ignored");
        return Outcome::NotFound;
    }
    ipc::send(IpcEvent::SpeechRecognized { text: text.to_string() });
    decide(text, None, &format!("asked back: {}", question));
    if let Some((path, cmd)) = commands::get_command_by_id(list, CMD_CLOSE) {
        show(path, cmd, question);
    }
    if voices::play_event("unclear").is_err() {
        voices::play_not_found();
    }
    ipc::send(IpcEvent::Error { message: question.to_string() });
    Outcome::NotFound
}

pub fn change_own_volume(id: &str) {
    if commands::rehearsing() {
        return;
    }
    match id {
        CMD_QUIETER => crate::engine::change_volume(-15),
        CMD_LOUDER => crate::engine::change_volume(15),
        _ => {}
    }
}

// the same command for the third time, the fifth and so on, with no more than a few minutes between them
fn asked_again(id: &str) -> bool {
    static LAST: parking_lot::Mutex<Option<(String, u32, std::time::Instant)>> = parking_lot::Mutex::new(None);
    let mut last = LAST.lock();
    let times = match &*last {
        Some((before, times, when)) if before == id && when.elapsed() < SAME_TALK => times + 1,
        _ => 1,
    };
    *last = Some((id.to_string(), times, std::time::Instant::now()));
    times >= 3 && times % 2 == 1 && voices::may_tease(id)
}

fn show(path: &std::path::PathBuf, cmd: &commands::JCommand, message: &str) {
    let slots = matcher::Slots::from([("text".to_string(), SlotValue::Text(message.to_string()))]);
    if let Err(e) = commands::execute_command(path, cmd, None, Some(&slots)) {
        warn!("The message is not shown: {}", e);
    }
}

fn run_found(text: &str, found: Found, with_sound: bool) -> Outcome {
    let Found { path, cmd, mut slots, how, sure } = found;
    info!("Command found: {} ({:?})", cmd.id, path);

    if slots.is_empty() && !cmd.slots.is_empty() {
        slots = slots::extract(text, &cmd.slots);
    }
    if !slots.is_empty() {
        info!("Slots: {:?}", slots);
    }

    crate::engine::restart_if_asked(cmd, with_sound);

    let done = if cmd.id == CMD_CLOSE && !commands::rehearsing() {
        // the words may be "убери блендер", the name is already found in them
        close_by_name(&said_name(&slots).map_or(text.to_string(), |name| format!("закрой {}", name))).map(|_| true)
    } else { commands::execute_command(path, cmd, Some(text), Some(&slots)) };
    match done {
        Ok(chain) => {
            decide(text, Some((&cmd.id, sure, how)), "done");
            context::remember(cmd, &slots);
            // before the answer, so that it is heard already in the new way
            change_own_volume(&cmd.id);
            // other speakers: he may hear himself in them
            if cmd.id.starts_with("sound_") {
                WITHOUT_ECHO.store(0, Ordering::SeqCst);
            }
            let teased = with_sound && asked_again(&cmd.id) && voices::play_event("repeat").is_ok();
            if with_sound && !teased {
                voices::play_for_command(&cmd.id, cmd.get_sounds(&i18n::get_language()).as_slice());
            }
            ipc::send(IpcEvent::CommandExecuted { id: cmd.id.clone(), success: true });
            match cmd.id.as_str() {
                CMD_MIC_OFF => set_muted(true),
                CMD_MIC_ON => set_muted(false),
                _ => {}
            }
            if chain { Outcome::Chain } else { Outcome::Done }
        }
        Err(msg) => {
            error!("Error executing command: {}", msg);
            decide(text, Some((&cmd.id, sure, how)), &format!("failed: {}", msg));
            // there is no recorded answer that fits, so it is written on the screen
            if cmd.id == CMD_CLOSE {
                show(path, cmd, &msg);
            } else {
                voices::play_error();
            }
            ipc::send(IpcEvent::CommandExecuted { id: cmd.id.clone(), success: false });
            ipc::send(IpcEvent::Error { message: msg });
            Outcome::Done
        }
    }
}


pub fn close(code: i32) {
    info!("Closing application.");
    voices::play_goodbye();
    ipc::send(IpcEvent::Stopping);
    duck::back_now();
    std::process::exit(code);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(text: &str) -> Option<&str> {
        after_wake_word(text, config::get_wake_phrases("ru"))
    }

    #[test]
    fn a_task_for_claude_is_whole() {
        let _ = i18n::init("ru");
        let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../../resources/commands/claude/command.toml");
        let pack: JCommandsList = toml::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
        let cmd = pack.commands.iter().find(|c| c.id == "claude_task").unwrap();
        for (text, task) in [
            ("собери уровень с клоунами", "собери уровень с клоунами"),
            ("собери уровень с рекой и мостом", "собери уровень с рекой и мостом"),
            ("поручи клоду починить скрипт", "починить скрипт"),
            ("клод собери уровень с клоунами", "собери уровень с клоунами"),
        ] {
            assert_eq!(said_name(&values(text, cmd)), Some(task));
        }
    }

    #[test]
    fn a_task_for_the_others_is_whole() {
        let _ = i18n::init("ru");
        let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../../resources/commands/ai/command.toml");
        let pack: JCommandsList = toml::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
        for (id, text, task) in [
            ("gemini_task", "нарисуй кота и собаку", "нарисуй кота и собаку"),
            ("gemini_task", "сгенерируй картинку замка на горе", "сгенерируй картинку замка на горе"),
            ("gemini_task", "поручи джемини нарисовать дракона", "нарисовать дракона"),
            ("chatgpt_task", "напиши сценарий про робота", "напиши сценарий про робота"),
            ("chatgpt_task", "чат гпт напиши сценарий про робота", "напиши сценарий про робота"),
            ("chatgpt_task", "спроси у гпт почему небо синее", "почему небо синее"),
        ] {
            let cmd = pack.commands.iter().find(|c| c.id == id).unwrap();
            assert_eq!(said_name(&values(text, cmd)), Some(task), "{}", text);
        }
    }

    #[test]
    fn words_before_the_name_are_not_a_command() {
        assert_eq!(after("пытаетесь добиться с джарвис"), Some(""));
        assert_eq!(after("любой попробуем и ардис"), Some(""));
        assert_eq!(after("ну что джарвис открой браузер"), Some("открой браузер"));
    }

    #[test]
    fn the_last_name_counts() {
        assert_eq!(after("джарвис джарвис сверни все окна"), Some("сверни все окна"));
        assert_eq!(after("джарвис"), Some(""));
    }

    #[test]
    fn no_name_no_split() {
        assert_eq!(after("доброе утро дорос"), None);
        assert_eq!(after(""), None);
    }

    #[test]
    fn command_words_do_not_look_like_the_name() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resources/commands");
        let mut checked = 0;
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let Ok(text) = std::fs::read_to_string(entry.path().join("command.toml")) else { continue };
            let text: String = text.lines().filter(|l| !l.starts_with("means.")).collect::<Vec<_>>().join("\n");
            for phrase in text.split('"').filter(|p| p.chars().any(|c| ('а'..='я').contains(&c))) {
                if phrase.to_lowercase().contains("джарвис") { continue }
                assert_eq!(after(phrase), None, "{}", phrase);
                checked += 1;
            }
        }
        assert!(checked > 100);
    }

    #[test]
    fn a_talk_in_the_room_is_not_a_command() {
        let command = |id: &str| -> commands::JCommand { toml::from_str(&format!("id = '{}'\ntype = 'ahk'", id)).unwrap() };
        let path = std::path::PathBuf::new();
        let clear = |id: &str, how: &'static str, sure: f64| is_clear(&Found { path: &path, cmd: &command(id), slots: matcher::Slots::new(), how, sure });
        // what really happened
        assert!(!clear("pc_lock", "sound", 0.32));
        assert!(!clear("weather", "sound", 0.37));
        assert!(!clear("edit_paste", "sound", 0.22));
        // and what was meant for him
        assert!(clear("unreal_open", "sound", 0.57));
        assert!(clear("sound_headphones", "sound", 0.61));
        assert!(clear("tab_close", "words", 1.0));
        assert!(!clear("tab_close", "meaning", 0.99));
        assert!(!clear("talk_how", "words", 1.0));
    }

    #[test]
    fn his_own_words_are_not_a_command() {
        let line = "Запускаю Telegram. Надеюсь, на этот раз там что-нибудь важнее очередного…";
        assert!(says_the_same("запускаю телеграм надеюсь", line));
        assert!(says_the_same("громкость увеличена", "Громкость увеличена"));
        for text in ["открой телеграм", "сделай тише", "закрой вкладку", "громче"] {
            assert!(!says_the_same(text, line) && !says_the_same(text, "Громкость увеличена"), "{}", text);
        }
    }
}
