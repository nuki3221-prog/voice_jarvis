// New phrases out of recorded words: "температура процессора шестьдесят семь градусов".
//
// The archive of a voice is two files next to its sounds: words.wav and words.tsv. A line of words.tsv is one recorded
// phrase, "word|start|end" separated by tabs, in samples of words.wav. The longest recorded pieces are taken, so that
// there are as few joins as possible. If even one word is missing, nothing is said: the caller has another answer.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

const MOST_WORDS: usize = 24;
// how long two pieces overlap, seconds
const FADE: f32 = 0.012;

#[derive(Debug, Clone, PartialEq)]
struct Word {
    text: String,
    from: usize,
    to: usize,
}

struct Archive {
    phrases: Vec<Vec<Word>>,
    // word -> (phrase, place in it)
    places: HashMap<String, Vec<(usize, usize)>>,
}

pub fn plain(text: &str) -> Vec<String> {
    text.to_lowercase().replace('ё', "е").split(|c: char| !c.is_alphanumeric() && c != '-').filter(|w| !w.is_empty()).map(String::from).collect()
}

impl Archive {
    fn parse(table: &str) -> Self {
        let word = |cell: &str| {
            let mut parts = cell.split('|');
            let (text, from, to) = (parts.next()?, parts.next()?.trim().parse().ok()?, parts.next()?.trim().parse().ok()?);
            (from < to).then(|| Word { text: text.to_string(), from, to })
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

    // pieces of words.wav, or the first word that was never recorded
    fn pieces(&self, words: &[String]) -> Result<Vec<(usize, usize)>, String> {
        if let Some(missing) = words.iter().find(|w| !self.places.contains_key(*w)) {
            return Err(missing.clone());
        }
        // the cheapest way to every place: its price, where it came from, the piece
        let mut best: Vec<Option<(f32, usize, (usize, usize))>> = vec![None; words.len() + 1];
        best[0] = Some((0.0, 0, (0, 0)));
        for i in 0..words.len() {
            let Some((price, ..)) = best[i] else { continue };
            for &(p, start) in &self.places[&words[i]] {
                let phrase = &self.phrases[p];
                let same = phrase[start..].iter().zip(&words[i..]).take_while(|(a, b)| a.text == **b).count();
                for n in 1..=same {
                    let (end, to) = (start + n, i + n);
                    // the voice falls at the end of a phrase and starts anew at its beginning
                    let price = price + 1.0
                        + if (to == words.len()) != (end == phrase.len()) { 0.5 } else { 0.0 }
                        + if (i == 0) != (start == 0) { 0.3 } else { 0.0 };
                    if best[to].as_ref().is_none_or(|(old, ..)| price < *old) {
                        best[to] = Some((price, i, (phrase[start].from, phrase[end - 1].to)));
                    }
                }
            }
        }
        let (mut at, mut result) = (words.len(), Vec::new());
        while at > 0 {
            let (_, before, piece) = best[at].ok_or("?")?;
            result.push(piece);
            at = before;
        }
        result.reverse();
        Ok(result)
    }
}

fn join(sound: &[i16], pieces: &[(usize, usize)], rate: u32) -> Vec<i16> {
    let fade = ((rate as f32 * FADE) as usize).max(2);
    let mut out: Vec<f32> = Vec::new();
    for &(from, to) in pieces {
        let part = &sound[from.saturating_sub(fade / 2).min(sound.len())..(to + fade / 2).min(sound.len())];
        let edge = fade.min(part.len() / 2).max(1);
        let start = out.len().saturating_sub(edge);
        out.resize(start + part.len(), 0.0);
        for (i, &sample) in part.iter().enumerate() {
            let volume = (i as f32 / edge as f32).min((part.len() - 1 - i) as f32 / edge as f32).min(1.0);
            out[start + i] += sample as f32 * volume;
        }
    }
    out.into_iter().map(|s| s.clamp(i16::MIN as f32, i16::MAX as f32) as i16).collect()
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
    // the archive is half an hour long: only the pieces are read, with a margin for the joins
    let (margin, length) = (spec.sample_rate as usize / 10, reader.duration() as usize);
    let (mut sound, mut near) = (Vec::<i16>::new(), Vec::new());
    for (from, to) in pieces {
        let (start, end) = (from.saturating_sub(margin).min(length), (to + margin).min(length));
        reader.seek(start as u32).map_err(|e| e.to_string())?;
        near.push((sound.len() + from.min(length) - start, sound.len() + to.min(length) - start));
        for sample in reader.samples::<i16>().take(end - start) {
            sound.push(sample.map_err(|e| e.to_string())?);
        }
    }

    let path = std::env::temp_dir().join("jarvis-phrase.wav");
    let mut writer = hound::WavWriter::create(&path, spec).map_err(|e| e.to_string())?;
    for sample in join(&sound, &near, spec.sample_rate) {
        writer.write_sample(sample).map_err(|e| e.to_string())?;
    }
    writer.finalize().map_err(|e| e.to_string())?;
    info!("A phrase of {} words from {} pieces", words.len(), near.len());
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &str = "температура|0|100\tпроцессора|100|200\tповышена|200|300\n\
                         температура|300|400\tвидеокарты|400|500\tшестьдесят|500|600\tсемь|600|700\tградусов|700|800\n\
                         семь|800|900\nвосемь|900|1000\n";

    fn pieces(text: &str) -> Result<Vec<(usize, usize)>, String> {
        Archive::parse(TABLE).pieces(&plain(text))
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
        // two pieces, 200 and 300 samples, and one overlap
        assert!((480..=900).contains(&length), "{}", length);
        assert!(make(dir.path(), "").is_err());
    }
}
