// The words did not make a command: which command sounds the most like what was said?
// "открой чад же пяти", "закрой дизкорт"

use super::{brands, matcher::{contradicts, normalize, Found, Slots}, JCommand, JCommandsList};
use crate::{i18n, stt::gigaam::{self, Sound}};

struct Phrase {
    pack: usize,
    command: usize,
    text: String,
    letters: Vec<u8>,
}

pub struct Sounds {
    phrases: Vec<Phrase>,
}

// (the worst likeness, how much worse the next command must be)
const CLEAR: (f32, f32) = (-1.6, 0.3);
const UNCLEAR: (f32, f32) = (-2.5, 0.6);
// "закрой доту" must not close "Зона": closing the wrong program is worse than asking again
const CLOSING: (f32, f32) = (-1.2, 0.3);
// commands like shutdown
const EXACT: (f32, f32) = (-0.4, 0.8);
// a short phrase is a part of any talk
const MIN_LETTERS: usize = 8;

impl Sounds {
    pub fn new(commands: &[JCommandsList]) -> Self {
        let lang = i18n::get_language();
        let mut phrases = Vec::new();
        for (pack, list) in commands.iter().enumerate() {
            for (command, cmd) in list.commands.iter().enumerate() {
                for text in cmd.get_phrases(&lang).iter().map(|p| normalize(p)) {
                    let others = brands::spoken(&text).into_iter().chain(brands::to_latin(&text)).collect::<Vec<_>>();
                    phrases.extend(std::iter::once(text).chain(others).filter_map(|text| {
                        let letters = gigaam::spell(&text)?;
                        Some(Phrase { pack, command, text, letters })
                    }));
                }
            }
        }
        Self { phrases }
    }

    // `any_start`: the name is somewhere before the command
    pub fn find<'a>(&self, sound: &Sound, any_start: bool, commands: &'a [JCommandsList]) -> Option<Found<'a>> {
        if sound.text.is_empty() {
            return None;
        }
        let heard = normalize(&sound.text);
        let gaps = sound.gaps(self.phrases.iter().map(|p| p.letters.as_slice()), any_start);

        let suitable = |p: &Phrase| !contradicts(&heard, &p.text) && (!any_start || p.letters.len() >= MIN_LETTERS);
        let mut best: Option<(&Phrase, f32)> = None;
        for (phrase, gap) in self.phrases.iter().zip(&gaps).filter(|(p, _)| suitable(p)) {
            if best.is_none_or(|(_, b)| *gap > b) {
                best = Some((phrase, *gap));
            }
        }
        let (phrase, gap) = best?;
        let next = self.phrases.iter().zip(&gaps)
            .filter(|(p, _)| (p.pack, p.command) != (phrase.pack, phrase.command) && suitable(p))
            .map(|(_, gap)| *gap)
            .fold(f32::NEG_INFINITY, f32::max);

        let pack = &commands[phrase.pack];
        let cmd: &JCommand = &pack.commands[phrase.command];
        let passes = |(worst, lead): (f32, f32)| gap >= worst && gap - next >= lead;
        let closing = ["закрой", "выключи", "отключи", "удали", "очисти"].iter().any(|verb| phrase.text.starts_with(verb));
        let accepted = if cmd.exact { passes(EXACT) } else if closing { passes(CLOSING) } else { passes(CLEAR) || passes(UNCLEAR) };
        info!("By sound: '{}' -> '{}' ({:.2}, next {:.2}, accepted: {})", heard, phrase.text, gap, next, accepted);

        accepted.then(|| Found { path: &pack.path, cmd, slots: Slots::new(), how: "sound", sure: f64::from(gap.min(0.0).exp()) })
    }
}
