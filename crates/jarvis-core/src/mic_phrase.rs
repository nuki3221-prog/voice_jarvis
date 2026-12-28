// The microphone is off: nothing is recognized, written down or executed. The only thing
// he still catches is one phrase that turns the microphone on again.
//
// Two models have to agree. A tiny Vosk grammar knows this phrase alone and listens all
// the time, then the strong model checks the last seconds. At a party one of them is easy to fool

use crate::{audio_buffer::AudioRingBuffer, commands::matcher::normalize, stt::{self, gigaam::{self, Sound}}};

pub const PHRASE: &str = "запусти аудиоканал спутник";
// the small model does not know the word "аудиоканал"
pub const GRAMMAR: &[&str] = &["запусти аудио канал спутник", "[unk]"];
const LAST_WORD: &str = "спутник";
const GRAMMAR_PHRASE: &str = "запусти аудио канал спутник";

const FRAME: usize = 512;
const RATE: usize = 16000;
const KEEP_SECONDS: f32 = 5.0;
// Vosk guesses the last word when it has only begun, so the strong model checks a few times
const CHECK_EVERY: u32 = 11;
const CHECKS: u32 = 4;
// letters that may differ, out of 24
const MAX_TYPOS: usize = 4;
const WORST_SOUND: f32 = -0.5;

pub struct MicPhrase {
    recent: AudioRingBuffer,
    since_guess: Option<u32>,
}

impl MicPhrase {
    pub fn new() -> Self {
        Self { recent: AudioRingBuffer::new(KEEP_SECONDS, FRAME, RATE), since_guess: None }
    }

    // the sound of the phrase, and of what came after it
    pub fn heard(&mut self) -> Vec<Vec<i16>> {
        self.recent.drain_all()
    }

    pub fn reset(&mut self) {
        self.recent.clear();
        self.since_guess = None;
        stt::reset_mic_phrase();
    }

    // true: the phrase was said
    pub fn hear(&mut self, frame: &[i16]) -> bool {
        self.recent.push(frame);
        let heard = stt::recognize_mic_phrase(frame);

        if !gigaam::is_ready() {
            return heard.is_some_and(|text| text == GRAMMAR_PHRASE);
        }
        let Some(frames) = self.since_guess.as_mut() else {
            if heard.is_some_and(|text| text.contains(LAST_WORD)) {
                self.since_guess = Some(0);
            }
            return false;
        };
        *frames += 1;
        if *frames % CHECK_EVERY != 0 {
            return false;
        }
        let last = *frames == CHECK_EVERY * CHECKS;
        if gigaam::listen(&self.recent.samples()).is_some_and(|sound| is_phrase(&sound)) {
            self.since_guess = None;
            stt::reset_mic_phrase();
            return true;
        }
        if last {
            self.since_guess = None;
            stt::reset_mic_phrase();
        }
        false
    }
}

impl Default for MicPhrase {
    fn default() -> Self {
        Self::new()
    }
}

// "запусти аудиоканал спутник открой ютуб" -> "открой ютуб". None: there is no such phrase
pub fn after(text: &str) -> Option<&str> {
    let mut pos = 0;
    for word in text.split_whitespace() {
        pos += text[pos..].find(word)? + word.len();
        let letters = |text: &str| normalize(text).chars().collect::<Vec<_>>();
        if typos(&letters(LAST_WORD), &letters(word)) <= 1 && is_text(&text[..pos]) {
            return Some(text[pos..].trim());
        }
    }
    None
}

fn is_phrase(sound: &Sound) -> bool {
    if is_text(&sound.text) {
        return true;
    }
    let gap = |text: &str| gigaam::spell(text)
        .map_or(f32::NEG_INFINITY, |letters| sound.gaps(std::iter::once(letters.as_slice()), true)[0]);
    gap(PHRASE) >= WORST_SOUND && gap(LAST_WORD) >= WORST_SOUND
}

fn is_text(text: &str) -> bool {
    let letters = |text: &str| normalize(text).chars().filter(|c| *c != ' ').collect::<Vec<_>>();
    let text = letters(text);
    // "аудиоканал бета" differs in the last word only
    typos(&letters(PHRASE), &text) <= MAX_TYPOS && typos(&letters(LAST_WORD), &text) <= 1
}

// how many letters to change to find the phrase somewhere in the text
fn typos(phrase: &[char], text: &[char]) -> usize {
    let mut row = vec![0; text.len() + 1];
    for (i, a) in phrase.iter().enumerate() {
        let mut corner = row[0];
        row[0] = i + 1;
        for (j, b) in text.iter().enumerate() {
            let change = corner + usize::from(a != b);
            corner = row[j + 1];
            row[j + 1] = change.min(corner + 1).min(row[j] + 1);
        }
    }
    row.into_iter().min().unwrap_or(phrase.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_whole_phrase() {
        for text in ["запусти аудиоканал спутник", "джарвис запусти аудио канал спутник", "ну давай джарвис запусти аудиоканал спутник пожалуйста", "запустий аудиоканал спутник"] {
            assert!(is_text(text), "{}", text);
        }
        for text in ["", "спутник", "аудиоканал спутник", "запусти аудиоканал", "запусти аудиоканал альфа", "запусти аудиоканал бета", "запусти канал спутник", "включи микрофон", "джарвис", "запусти музыку на канале"] {
            assert!(!is_text(text), "{}", text);
        }
    }

    #[test]
    fn a_command_after_the_phrase() {
        assert_eq!(after("запусти аудиоканал спутник открой ютуб"), Some("открой ютуб"));
        assert_eq!(after("джарвис запусти аудио канал спутник"), Some(""));
        assert_eq!(after("открой спутник"), None);
    }
}
