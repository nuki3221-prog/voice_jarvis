// GigaAM v4 (CTC): recognizes a finished phrase much better than the small Vosk model,
// Russian and English words together. Vosk still hears the name and finds the end of a phrase.
//
// The model gives the probability of every letter every 40 ms. That is enough to ask
// "how much does this sound like the phrase X?" for every known phrase, see `Sound::gaps`.

use std::path::Path;

use once_cell::sync::OnceCell;
use ort::{session::Session, value::Tensor};
use parking_lot::Mutex;

use crate::commands::brands;

const RATE: f32 = 16000.0;
const WINDOW: usize = 320;
const HOP: usize = 160;
const BINS: usize = WINDOW / 2 + 1;
const MELS: usize = 64;
// shorter sounds are clicks
const MIN_SAMPLES: usize = 3200;
const SPACE: char = ' ';

struct Model {
    session: Mutex<Session>,
    vocab: Vec<char>,       // the last one is the CTC blank
    front: Front,
}

static MODEL: OnceCell<Model> = OnceCell::new();

pub fn is_ready() -> bool {
    MODEL.get().is_some()
}

pub fn load(dir: &Path) -> Result<(), String> {
    let vocab = std::fs::read_to_string(dir.join("vocab.txt")).map_err(|e| e.to_string())?;
    let vocab = vocab.lines()
        .filter_map(|line| line.rsplit_once(' ').map(|(token, _)| token))
        .map(|token| match token {
            "▁" => SPACE,
            "<blk>" => '\0',
            _ => token.chars().next().unwrap_or('\0'),
        })
        .collect();

    let threads = std::thread::available_parallelism().map_or(4, |n| (n.get() / 2).clamp(1, 8));
    let session = Session::builder()
        .and_then(|b| b.with_intra_threads(threads))
        .and_then(|b| b.commit_from_file(dir.join("model.onnx")))
        .map_err(|e| e.to_string())?;

    let model = Model { session: Mutex::new(session), vocab, front: Front::new() };
    model.listen(&[0; 16000])?;     // the first run is slow
    MODEL.set(model).map_err(|_| "Already loaded".to_string())
}

pub fn listen(samples: &[i16]) -> Option<Sound> {
    let model = MODEL.get()?;
    match model.listen(samples) {
        Ok(sound) => Some(sound),
        Err(e) => {
            error!("Speech model: {}", e);
            None
        }
    }
}

impl Model {
    fn listen(&self, samples: &[i16]) -> Result<Sound, String> {
        if samples.len() < MIN_SAMPLES {
            return Ok(Sound::default());
        }
        let features = self.front.features(samples);
        let frames = features.len() / MELS;
        let features = Tensor::from_array(([1, MELS, frames], features)).map_err(|e| e.to_string())?;
        let lengths = Tensor::from_array(([1], vec![frames as i64])).map_err(|e| e.to_string())?;

        let mut session = self.session.lock();
        let outputs = session.run(ort::inputs! { "features" => features, "feature_lengths" => lengths })
            .map_err(|e| e.to_string())?;
        let (shape, letters) = outputs["raw_log_probs"].try_extract_tensor::<f32>().map_err(|e| e.to_string())?;
        let (_, count) = outputs["encoded_lengths"].try_extract_tensor::<i64>().map_err(|e| e.to_string())?;

        let size = shape[2] as usize;
        if size != self.vocab.len() {
            return Err(format!("{} letters in the model, {} in vocab.txt", size, self.vocab.len()));
        }
        Ok(Sound::new(&self.vocab, letters.chunks(size).take(count[0] as usize)))
    }
}

// ### SOUND -> FEATURES

struct Front {
    window: Vec<f32>,
    mel: Vec<[f32; MELS]>,      // by frequency
    waves: Vec<(f32, f32)>,
}

impl Front {
    fn new() -> Self {
        use std::f32::consts::TAU;
        let to_mel = |hz: f32| 2595.0 * (1.0 + hz / 700.0).log10();
        let to_hz = |mel: f32| 700.0 * (10f32.powf(mel / 2595.0) - 1.0);
        let top = to_mel(RATE / 2.0);
        let edges: Vec<f32> = (0..MELS + 2).map(|i| to_hz(top * i as f32 / (MELS + 1) as f32)).collect();

        let mel = (0..BINS).map(|bin| {
            let hz = bin as f32 * RATE / WINDOW as f32;
            std::array::from_fn(|m| {
                let up = (hz - edges[m]) / (edges[m + 1] - edges[m]);
                let down = (edges[m + 2] - hz) / (edges[m + 2] - edges[m + 1]);
                up.min(down).max(0.0)
            })
        }).collect();

        let angle = |i: usize| TAU * i as f32 / WINDOW as f32;
        Self {
            window: (0..WINDOW).map(|i| 0.5 - 0.5 * angle(i).cos()).collect(),
            mel,
            waves: (0..WINDOW).map(|i| (angle(i).cos(), angle(i).sin())).collect(),
        }
    }

    // logarithms of 64 mel bands every 10 ms, band after band
    fn features(&self, samples: &[i16]) -> Vec<f32> {
        // a quiet microphone is made louder
        let peak = samples.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0).max(1) as f32;
        let gain = (0.5 / peak).min(20.0 / 32768.0);

        let frames = (samples.len() - WINDOW) / HOP + 1;
        let mut result = vec![0.0; frames * MELS];
        for frame in 0..frames {
            let part: Vec<f32> = samples[frame * HOP..][..WINDOW].iter().zip(&self.window)
                .map(|(s, w)| *s as f32 * gain * w)
                .collect();
            let mut bands = [0f32; MELS];
            for (bin, weights) in self.mel.iter().enumerate() {
                let (mut re, mut im) = (0.0, 0.0);
                for (i, sample) in part.iter().enumerate() {
                    let (cos, sin) = self.waves[bin * i % WINDOW];
                    re += sample * cos;
                    im += sample * sin;
                }
                let power = re * re + im * im;
                bands.iter_mut().zip(weights).for_each(|(band, w)| *band += power * w);
            }
            for (m, band) in bands.iter().enumerate() {
                result[m * frames + frame] = band.clamp(1e-9, 1e9).ln();
            }
        }
        result
    }
}

// ### LETTERS

// letters that sound alike: the model writes "сuбsтaнce" and "discord" as it likes
const ALIKE: &[(char, &str)] = &[
    ('а', "a"), ('б', "b"), ('в', "vwb"), ('г', "g"), ('д', "d"), ('е', "eе"), ('ж', "jg"), ('з', "zs"),
    ('и', "iey"), ('й', "yij"), ('к', "kcq"), ('л', "l"), ('м', "m"), ('н', "nh"), ('о', "o"), ('п', "p"),
    ('р', "rp"), ('с', "sc"), ('т', "t"), ('у', "uwy"), ('ф', "f"), ('х', "hx"), ('ц', "c"), ('ч', "c"),
    ('ш', "s"), ('ы', "iy"), ('э', "ea"), ('ю', "u"), ('я', "a"),
];

fn alike(letter: char) -> Vec<char> {
    let mut found = vec![letter];
    for (russian, latin) in ALIKE {
        if *russian == letter {
            found.extend(latin.chars());
        } else if latin.starts_with(letter) {
            found.push(*russian);
        }
    }
    found
}

// a word written with both alphabets becomes Russian
fn one_alphabet(word: &str) -> String {
    let word = word.trim_matches('\'');
    let latin = |c: char| c.is_ascii_alphabetic();
    if !(word.chars().any(latin) && word.chars().any(|c| c.is_alphabetic() && !latin(c))) {
        return youtube(word).unwrap_or_else(|| word.to_string());
    }
    let word = russian_letters(word);
    // "в youtubе", "из discordа": a name with a Russian ending
    brands::names()
        .filter(|(name, _)| name.len() >= 4)
        .filter_map(|(name, russian)| Some((russian, word.strip_prefix(&russian_letters(name))?)))
        .filter(|(_, ending)| ending.chars().count() <= MAX_ENDING)
        .min_by_key(|(_, ending)| ending.len())
        .map(|(russian, ending)| format!("{}{}", russian, ending))
        .or_else(|| youtube(&word))
        .unwrap_or(word)
}

// "йюутубе", "йоутуб", "йотубе", "ютьюб"
fn youtube(word: &str) -> Option<String> {
    let (start, ending) = word.split_once("утуб").or_else(|| word.split_once("отуб")).or_else(|| word.split_once("ютьюб")).or_else(|| word.split_once("ютюб"))?;
    (start.chars().all(|c| "йюоу".contains(c)) && ending.chars().count() <= MAX_ENDING)
        .then(|| format!("ютуб{}", ending))
}

const MAX_ENDING: usize = 3;

fn russian_letters(word: &str) -> String {
    word.chars()
        .filter(|c| c.is_alphanumeric())
        .map(|c| ALIKE.iter().find(|(_, l)| c.is_ascii_alphabetic() && l.starts_with(c)).map_or(c, |(russian, _)| *russian))
        .collect()
}

const LETTERS: &str = " абвгдежзийклмнопрстуфхцчшщъыьэюяabcdefghijklmnopqrstuvwxyz";

// a phrase to compare a sound with. None: something in it cannot be said
pub fn spell(phrase: &str) -> Option<Vec<u8>> {
    let letters: Option<Vec<u8>> = phrase.chars()
        .map(|c| LETTERS.chars().position(|l| l == c).map(|i| i as u8 + 1))
        .collect();
    letters.filter(|l| !l.is_empty())
}

// ### WHAT WAS HEARD

#[derive(Default, Clone)]
pub struct Sound {
    pub text: String,
    starts: Vec<usize>,         // the first frame of every word
    frames: Vec<Vec<f32>>,      // [silence, then LETTERS]: how likely, logarithms
}

impl Sound {
    fn new<'a>(vocab: &[char], letters: impl Iterator<Item = &'a [f32]>) -> Self {
        let groups: Vec<Vec<usize>> = std::iter::once(vec![vocab.len() - 1])
            .chain(LETTERS.chars().map(|letter| {
                let same = alike(letter);
                (0..vocab.len() - 1).filter(|i| same.contains(&vocab[*i])).collect()
            }))
            .collect();

        let mut words: Vec<(String, usize)> = Vec::new();
        let mut frames = Vec::new();
        let mut last = vocab.len() - 1;
        let mut new_word = true;
        for (index, row) in letters.enumerate() {
            let best = (0..row.len()).max_by(|a, b| row[*a].total_cmp(&row[*b])).unwrap_or(0);
            if best != last && best != vocab.len() - 1 {
                if vocab[best] == SPACE {
                    new_word = true;
                } else {
                    if new_word {
                        words.push((String::new(), index));
                        new_word = false;
                    }
                    if let Some(word) = words.last_mut() {
                        word.0.push(vocab[best]);
                    }
                }
            }
            last = best;
            frames.push(groups.iter().map(|group| group.iter().map(|i| row[*i].exp()).sum::<f32>().max(1e-30).ln()).collect());
        }
        Self {
            text: words.iter().map(|(word, _)| one_alphabet(word)).collect::<Vec<_>>().join(" "),
            starts: words.iter().map(|(_, start)| *start).collect(),
            frames,
        }
    }

    // the sound without the first words
    pub fn skip_words(&self, count: usize) -> Self {
        let from = if count == 0 { 0 } else { self.starts.get(count).copied().unwrap_or(self.frames.len()) };
        Self {
            text: self.text.split(' ').skip(count).collect::<Vec<_>>().join(" "),
            starts: self.starts.iter().skip(count).map(|start| start - from).collect(),
            frames: self.frames[from..].to_vec(),
        }
    }

    // For every phrase: how much worse it explains the sound than the best possible text,
    // per letter. 0 = exactly this was said, -1 = said unclearly, below -3 = something else.
    // `any_start`: there may be other words before the phrase
    pub fn gaps<'a>(&self, phrases: impl Iterator<Item = &'a [u8]>, any_start: bool) -> Vec<f32> {
        let best: Vec<f32> = self.frames.iter()
            .map(|row| row.iter().copied().fold(f32::NEG_INFINITY, f32::max))
            .collect();
        phrases.map(|phrase| self.gap(phrase, &best, any_start)).collect()
    }

    // the usual CTC alignment: silence may stand between any letters
    fn gap(&self, phrase: &[u8], best: &[f32], any_start: bool) -> f32 {
        const NEVER: f32 = -1e9;
        let states = phrase.len() * 2 + 1;
        let label = |state: usize| if state % 2 == 0 { 0 } else { phrase[state / 2] as usize };
        let mut score = vec![NEVER; states];

        for (index, row) in self.frames.iter().enumerate() {
            let start = if index == 0 || any_start { 0.0 } else { NEVER };
            for state in (0..states).rev() {
                let mut from = score[state];
                if state > 0 {
                    from = from.max(score[state - 1]);
                } else {
                    from = from.max(start);
                }
                if state == 1 {
                    from = from.max(start);
                }
                if state > 2 && state % 2 == 1 && label(state) != label(state - 2) {
                    from = from.max(score[state - 2]);
                }
                // compared with the best text at once
                score[state] = from + row[label(state)] - best[index];
            }
        }
        score[states - 1].max(score[states - 2]).max(NEVER) / phrase.len() as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // a sound where every letter is said clearly for two frames
    fn said(text: &str) -> Sound {
        let vocab: Vec<char> = LETTERS.chars().chain(['\0']).collect();
        let rows: Vec<Vec<f32>> = text.chars()
            .flat_map(|c| {
                let at = vocab.iter().position(|v| *v == c).unwrap();
                [at, at, vocab.len() - 1]
            })
            .map(|at| (0..vocab.len()).map(|i| if i == at { 0.9f32 } else { 0.1 / vocab.len() as f32 }.ln()).collect())
            .collect();
        Sound::new(&vocab, rows.iter().map(|r| r.as_slice()))
    }

    fn gap(sound: &Sound, phrase: &str, any_start: bool) -> f32 {
        sound.gaps([spell(phrase).unwrap().as_slice()].into_iter(), any_start)[0]
    }

    #[test]
    fn text_and_words() {
        let sound = said("джарвис открой ютуб");
        assert_eq!(sound.text, "джарвис открой ютуб");
        assert_eq!(sound.skip_words(1).text, "открой ютуб");
        assert_eq!(sound.skip_words(3).text, "");
        assert!(gap(&sound.skip_words(1), "открой ютуб", false) > -0.3);
    }

    #[test]
    fn the_closest_phrase() {
        let sound = said("открой шат гпт");
        assert!(gap(&said("открой чат гпт"), "открой чат гпт", false) > -0.01);
        assert!(gap(&sound, "открой чат гпт", false) > gap(&sound, "открой стим", false));
        assert!(gap(&sound, "открой чат гпт", false) < -0.1);
    }

    #[test]
    fn words_before() {
        let sound = said("жарес открой ютуб");
        assert!(gap(&sound, "открой ютуб", false) < -1.0);
        assert!(gap(&sound, "открой ютуб", true) > -0.01);
    }

    #[test]
    fn two_alphabets() {
        assert_eq!(one_alphabet("сuбsтaн"), "субстан");
        assert_eq!(one_alphabet("youtube"), "youtube");
        // the last letters are Russian
        assert_eq!(one_alphabet("youtub\u{435}"), "ютуб");
        assert_eq!(one_alphabet("youtube'\u{435}"), "ютубе");
        assert_eq!(one_alphabet("йoutube"), "ютуб");
        assert_eq!(one_alphabet("youtube'"), "youtube");
        assert_eq!(one_alphabet("йюутубе"), "ютубе");
        for heard in ["йотубе", "ютьюбе", "ютюбе"] {
            assert_eq!(one_alphabet(heard), "ютубе");
        }
        assert_eq!(one_alphabet("тубе"), "тубе");
        assert_eq!(one_alphabet("йюutub\u{435}"), "ютубе");
        assert_eq!(one_alphabet("discord\u{430}"), "дискорда");
        assert_eq!(one_alphabet("steam\u{435}"), "стиме");
        assert!(gap(&said("discord"), "дискорд", false) > -0.01);
        assert_eq!(spell("громкость {number}"), None);
    }

    #[test]
    fn features_of_a_tone() {
        let tone: Vec<i16> = (0..16000).map(|i| ((i as f32 * 1000.0 * std::f32::consts::TAU / RATE).sin() * 9000.0) as i16).collect();
        let features = Front::new().features(&tone);
        assert_eq!(features.len(), 99 * MELS);
        let loudest = (0..MELS).max_by(|a, b| features[a * 99 + 50].total_cmp(&features[b * 99 + 50])).unwrap();
        // 1000 Hz is a third of the mel scale
        assert!((21..=23).contains(&loudest), "{}", loudest);
    }
}
