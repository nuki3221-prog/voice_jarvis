// New phrases out of recorded words: "температура процессора шестьдесят семь градусов".
//
// The archive of a voice is two files next to its sounds: words.wav and words.tsv. A line of words.tsv is one recorded
// phrase, "word|start|end" separated by tabs, in samples of words.wav. The longest recorded pieces are taken, so that
// there are as few joins as possible. If even one word is missing, nothing is said: the caller has another answer.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

const MOST_WORDS: usize = 24;
// silence between two pieces and where the text has a comma, seconds
const PAUSE: f32 = 0.06;
const COMMA: f32 = 0.28;
// a piece begins and ends smoothly, seconds
const FADE_IN: f32 = 0.008;
const FADE_OUT: f32 = 0.03;
// a word cut out of the middle of flowing speech sounds torn: any other recording of it is better
const TORN: f32 = 1.5;

#[derive(Debug, Clone, PartialEq)]
struct Word {
    text: String,
    from: usize,
    to: usize,
    // is there silence before and after it in the recording
    whole: (bool, bool),
}

struct Archive {
    phrases: Vec<Vec<Word>>,
    // word -> (phrase, place in it)
    places: HashMap<String, Vec<(usize, usize)>>,
}

// words, and is there a pause after each
pub fn plain(text: &str) -> Vec<(String, bool)> {
    let mut words: Vec<(String, bool)> = Vec::new();
    let mut inside = false;
    for c in text.to_lowercase().replace('ё', "е").chars() {
        if c.is_alphanumeric() || (c == '-' && inside) {
            if !inside {
                words.push((String::new(), false));
                inside = true;
            }
            words.last_mut().unwrap().0.push(c);
        } else {
            inside = false;
            if let (Some(last), true) = (words.last_mut(), ",.;:!?—–".contains(c)) {
                last.1 = true;
            }
        }
    }
    words
}

impl Archive {
    fn parse(table: &str) -> Self {
        let word = |cell: &str| {
            let mut parts = cell.split('|');
            let (text, from, to) = (parts.next()?, parts.next()?.trim().parse().ok()?, parts.next()?.trim().parse().ok()?);
            let whole = parts.next().map_or((true, true), |edges| (edges.starts_with('1'), edges.trim_end().ends_with('1')));
            (from < to).then(|| Word { text: text.to_string(), from, to, whole })
        };
        let phrases: Vec<Vec<Word>> = table.lines().filter_map(|line| line.split('\t').map(word).collect()).collect();
        let mut places: HashMap<String, Vec<(usize, usize)>> = HashMap::new();
        for (p, phrase) in phrases.iter().enumerate() {
            for (i, word) in phrase.iter().enumerate() {
                places.entry(word.text.clone()).or_default().push((p, i));
            }
        }
        Self { phrases, places }
    }

    // pieces of words.wav and the last word of each, or the first word that was never recorded
    fn pieces(&self, words: &[(String, bool)]) -> Result<Vec<(usize, usize, usize)>, String> {
        if let Some((missing, _)) = words.iter().find(|(w, _)| !self.places.contains_key(w)) {
            return Err(missing.clone());
        }
        // the cheapest way to every place: its price, where it came from, the piece
        let mut best: Vec<Option<(f32, usize, (usize, usize))>> = vec![None; words.len() + 1];
        best[0] = Some((0.0, 0, (0, 0)));
        for i in 0..words.len() {
            let Some((price, ..)) = best[i] else { continue };
            for &(p, start) in &self.places[&words[i].0] {
                let phrase = &self.phrases[p];
                let same = phrase[start..].iter().zip(&words[i..]).take_while(|(a, b)| a.text == b.0).count();
                for n in 1..=same {
                    let (end, to) = (start + n, i + n);
                    let closed = to == words.len() || words[to - 1].1;
                    let torn = [phrase[start].whole.0, phrase[end - 1].whole.1].into_iter().filter(|whole| !whole).count();
                    // the voice falls at the end of a phrase and starts anew at its beginning
                    let price = price + 1.0 + TORN * torn as f32
                        + if closed != (end == phrase.len()) { 0.5 } else { 0.0 }
                        + if (i == 0) != (start == 0) { 0.3 } else { 0.0 };
                    if best[to].as_ref().is_none_or(|(old, ..)| price < *old) {
                        best[to] = Some((price, i, (phrase[start].from, phrase[end - 1].to)));
                    }
                }
            }
        }
        let (mut at, mut result) = (words.len(), Vec::new());
        while at > 0 {
            let (_, before, (from, to)) = best[at].ok_or("?")?;
            result.push((from, to, at - 1));
            at = before;
        }
        result.reverse();
        Ok(result)
    }
}

// every piece fades in and out, then comes the silence after it, seconds
fn join(pieces: &[(Vec<i16>, f32)], rate: u32) -> Vec<i16> {
    let samples = |seconds: f32| (rate as f32 * seconds) as usize;
    let mut out = Vec::new();
    for (index, (part, pause)) in pieces.iter().enumerate() {
        let (up, down) = (samples(FADE_IN).clamp(1, part.len() / 2 + 1), samples(FADE_OUT).clamp(1, part.len() / 2 + 1));
        // half a cosine: no clicks and no sudden end
        let smooth = |x: f32| 0.5 - 0.5 * (x.min(1.0) * std::f32::consts::PI).cos();
        out.extend(part.iter().enumerate().map(|(i, &s)| {
            (s as f32 * smooth(i as f32 / up as f32) * smooth((part.len() - 1 - i) as f32 / down as f32)) as i16
        }));
        if index + 1 < pieces.len() {
            out.resize(out.len() + samples(*pause), 0);
        }
    }
    out
}

// makes the phrase from the archive in `folder` and returns the file with it
pub fn make(folder: &Path, text: &str) -> Result<PathBuf, String> {
    let words = plain(text);
    if words.is_empty() || words.len() > MOST_WORDS {
        return Err("Nothing to say".into());
    }
    let table = std::fs::read_to_string(folder.join("words.tsv")).map_err(|_| "Nothing to say")?;
    let pieces = Archive::parse(&table).pieces(&words).map_err(|word| format!("No word: {}", word))?;

    let mut reader = hound::WavReader::open(folder.join("words.wav")).map_err(|e| e.to_string())?;
    let spec = reader.spec();
    if spec.channels != 1 || spec.bits_per_sample != 16 {
        return Err("words.wav must be 16 bit mono".into());
    }
    // the archive is half an hour long: only the pieces are read
    let length = reader.duration() as usize;
    let mut parts = Vec::new();
    for (from, to, last) in pieces {
        let (from, to) = (from.min(length), to.min(length));
        reader.seek(from as u32).map_err(|e| e.to_string())?;
        let part = reader.samples::<i16>().take(to - from).collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?;
        parts.push((part, if words[last].1 { COMMA } else { PAUSE }));
    }

    let path = std::env::temp_dir().join("jarvis-phrase.wav");
    let mut writer = hound::WavWriter::create(&path, spec).map_err(|e| e.to_string())?;
    for sample in join(&parts, spec.sample_rate) {
        writer.write_sample(sample).map_err(|e| e.to_string())?;
    }
    writer.finalize().map_err(|e| e.to_string())?;
    info!("A phrase of {} words from {} pieces", words.len(), parts.len());
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &str = "температура|0|100\tпроцессора|100|200\tповышена|200|300\n\
                         температура|300|400\tвидеокарты|400|500\tшестьдесят|500|600\tсемь|600|700\tградусов|700|800\n\
                         семь|800|900\nвосемь|900|1000\n";

    fn pieces(text: &str) -> Result<Vec<(usize, usize)>, String> {
        pieces_of(TABLE, text)
    }

    fn pieces_of(table: &str, text: &str) -> Result<Vec<(usize, usize)>, String> {
        Ok(Archive::parse(table).pieces(&plain(text))?.into_iter().map(|(from, to, _)| (from, to)).collect())
    }

    #[test]
    fn a_whole_word_is_better_than_a_torn_one() {
        let table = "семь|0|100|10\tградусов|100|200|01\nпроцентов|200|300|11\nсемь|300|400|11\n";
        assert_eq!(pieces_of(table, "семь процентов"), Ok(vec![(300, 400), (200, 300)]));
        assert_eq!(pieces_of(table, "семь градусов"), Ok(vec![(0, 200)]));
    }

    #[test]
    fn a_pause_after_a_comma() {
        assert_eq!(plain("Сорок градусов, что-то ещё."), [("сорок", false), ("градусов", true), ("что-то", false), ("еще", true)].map(|(w, p)| (w.to_string(), p)));
        let parts = [(vec![1000i16; 1000], COMMA), (vec![1000i16; 1000], PAUSE)];
        let sound = join(&parts, 10000);
        assert_eq!(sound.len(), 1000 + 2800 + 1000);
        assert!(sound[0] == 0 && sound[999] == 0 && sound[500] == 1000);
    }

    #[test]
    fn long_pieces_first() {
        assert_eq!(pieces("Температура видеокарты шестьдесят семь градусов."), Ok(vec![(300, 800)]));
        assert_eq!(pieces("температура процессора шестьдесят семь градусов"), Ok(vec![(0, 200), (500, 800)]));
        // a word said alone sounds better alone
        assert_eq!(pieces("семь"), Ok(vec![(800, 900)]));
    }

    #[test]
    fn a_missing_word_is_named() {
        assert_eq!(pieces("температура процессора девяносто градусов"), Err("девяносто".into()));
    }

    #[test]
    fn makes_a_file() {
        let dir = tempfile::tempdir().unwrap();
        assert!(make(dir.path(), "семь").is_err());

        std::fs::write(dir.path().join("words.tsv"), TABLE).unwrap();
        let spec = hound::WavSpec { channels: 1, sample_rate: 24000, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
        let mut writer = hound::WavWriter::create(dir.path().join("words.wav"), spec).unwrap();
        (0..1000).for_each(|_| writer.write_sample(1000i16).unwrap());
        writer.finalize().unwrap();

        let made = make(dir.path(), "температура процессора шестьдесят семь градусов").unwrap();
        let length = hound::WavReader::open(made).unwrap().duration();
        // two pieces, 200 and 300 samples, and the silence between them
        assert_eq!(length, 200 + 1440 + 300);
        assert!(make(dir.path(), "").is_err());
    }
}
