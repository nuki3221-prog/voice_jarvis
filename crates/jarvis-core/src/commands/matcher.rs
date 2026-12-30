// Which command was asked for. From the surest way to the least sure one:
// the phrase itself, a phrase with a gap ("громкость {number}"), a phrase inside
// a longer sentence, and only then a similar phrase

use std::collections::HashMap;
use std::path::PathBuf;

use seqdiff::ratio;

use super::{brands, numbers, JCommand, JCommandsList, SlotValue};
use crate::{config, i18n};

pub type Slots = HashMap<String, SlotValue>;

pub struct Found<'a> {
    pub path: &'a PathBuf,
    pub cmd: &'a JCommand,
    pub slots: Slots,
    // how it was found and how sure that is, for the log
    pub how: &'static str,
    pub sure: f64,
}

// commands marked "exact" (shutdown and the like) need a nearly perfect match
const EXACT_THRESHOLD: f64 = 90.0;
const MAX_WORDS_BEFORE: usize = 4;

pub fn normalize(text: &str) -> String {
    let clean: String = text.to_lowercase().chars()
        .map(|c| match c {
            'ё' => 'е',
            c if c.is_alphanumeric() || matches!(c, '{' | '}' | '_' | '\'') => c,
            _ => ' ',
        })
        .collect();
    clean.split_whitespace().collect::<Vec<_>>().join(" ")
}

// words that change nothing: "открой пожалуйста браузер"
fn strip_fillers(text: &str, lang: &str) -> String {
    let fillers = config::get_filler_words(lang);
    let mut words: Vec<&str> = text.split(' ').filter(|w| !fillers.contains(w)).collect();

    // the recognizer turns a breath or a click into a tiny word at the edges
    const NOISE: &[&str] = &["в", "и", "с", "к"];
    if words.len() > 1 && NOISE.contains(&words[0]) {
        words.remove(0);
    }
    if words.len() > 1 && NOISE.contains(&words[words.len() - 1]) {
        words.pop();
    }
    words.join(" ")
}

// ready to be compared: small letters, no "пожалуйста"
pub fn clean(text: &str) -> String {
    strip_fillers(&normalize(text), &i18n::get_language())
}

fn compact(text: &str) -> String {
    text.replace(' ', "")
}

pub fn find<'a>(text: &str, commands: &'a [JCommandsList]) -> Option<Found<'a>> {
    find_sure(text, commands).or_else(|| find_similar(text, commands))
}

pub fn find_similar<'a>(text: &str, commands: &'a [JCommandsList]) -> Option<Found<'a>> {
    let lang = i18n::get_language();
    let short = strip_fillers(&brands::to_russian(&normalize(text)), &lang);
    let all = commands.iter().flat_map(|pack| pack.commands.iter().map(move |cmd| (&pack.path, cmd)));
    if short.is_empty() {
        return None;
    }
    similar(&short, &lang, all).map(|(path, cmd, score)| Found { path, cmd, slots: Slots::new(), how: "similar", sure: score / 100.0 })
}

pub fn find_sure<'a>(text: &str, commands: &'a [JCommandsList]) -> Option<Found<'a>> {
    let lang = i18n::get_language();
    let full = normalize(text);
    if full.is_empty() {
        return None;
    }
    let short = strip_fillers(&full, &lang);

    let all = || commands.iter().flat_map(|pack| pack.commands.iter().map(move |cmd| (&pack.path, cmd)));
    // "закрой {text}" would take everything, it has its own search among the open programs
    let with_gap = |cmd: &JCommand| cmd.id != "close_by_name";
    let plain = |(path, cmd)| Found { path, cmd, slots: Slots::new(), how: "words", sure: 1.0 };

    for text in [&full, &short] {
        if text.is_empty() {
            return None;
        }
        // the recognizer splits unknown words: "вай фай", "с тим"
        let text_ru = brands::to_russian(text);
        let joined = compact(&text_ru);
        let same = |phrase: &String| {
            let phrase = normalize(phrase);
            phrase == **text || phrase == text_ru || compact(&phrase) == joined
        };
        if let Some(found) = all().find(|(_, c)| c.get_phrases(&lang).iter().any(same)) {
            return Some(plain(found));
        }
        if let Some(found) = all().find(|(_, c)| c.get_heard(&lang).iter().any(same)) {
            return Some(plain(found));
        }

        let best = all().filter(|(_, cmd)| with_gap(cmd))
            .filter_map(|(path, cmd)| fill(text, cmd, &lang).map(|(score, slots)| (score, Found { path, cmd, slots, how: "words", sure: 1.0 })))
            .filter(|(_, found)| found.cmd.id != "key_press" || matches!(found.slots.get("text"), Some(SlotValue::Text(keys)) if are_keys(keys)))
            .max_by_key(|(score, _)| *score);
        if let Some((_, found)) = best {
            return Some(found);
        }
    }

    contained(&brands::to_russian(&short), &lang, all()).map(plain)
}

// "полтора часа" -> "90 минут": the timers count in whole minutes and hours
// A text being typed or looked for stays as it was said
pub fn plain_time(text: &str, commands: &[JCommandsList]) -> String {
    match find_sure(text, commands) {
        Some(found) if found.slots.contains_key("text") && !found.cmd.id.starts_with("remind") => text.to_string(),
        _ => minutes(text),
    }
}

pub(super) fn minutes(text: &str) -> String {
    const ABOUT_TIME: &[&str] = &["таймер", "напомн", "засек", "через", "будильник", "выключ"];
    let clean = normalize(text);
    let words: Vec<&str> = clean.split(' ').collect();
    if !words.iter().any(|w| ABOUT_TIME.iter().any(|a| w.starts_with(a))) {
        return text.to_string();
    }
    let hour = |w: Option<&&str>| w.is_some_and(|w| ["час", "часа", "часов"].contains(w));
    let minute = |w: Option<&&str>| w.is_some_and(|w| w.starts_with("минут"));
    for start in 0..words.len() {
        let rest = &words[start..];
        let (minutes, used) = if rest.starts_with(&["полтора", "часа"]) || rest.starts_with(&["полтора", "час"]) {
            (90, 2)
        } else if rest.starts_with(&["три", "четверти", "часа"]) {
            (45, 3)
        } else if rest.starts_with(&["четверть", "часа"]) {
            (15, 2)
        } else {
            // "час", "два часа", "два с половиной часа"
            let (hours, mut used) = match (1..=2).rev().find_map(|n| Some((numbers::parse(&rest.get(..n)?.join(" "))?, n))) {
                Some(found) => found,
                None if hour(rest.first()) => (1, 0),
                None => continue,
            };
            let half = |at: usize| rest.get(at..at + 2) == Some(&["с", "половиной"][..]);
            if half(used) && hour(rest.get(used + 2)) {
                (hours * 60 + 30, used + 3)
            } else if hour(rest.get(used)) {
                used += 1;
                if half(used) {
                    (hours * 60 + 30, used + 2)
                } else {
                    let skip = usize::from(rest.get(used) == Some(&"и"));
                    let after = &rest[(used + skip).min(rest.len())..];
                    let Some((more, n)) = (1..=2).rev().find_map(|n| Some((numbers::parse(&after.get(..n)?.join(" "))?, n)))
                        .filter(|(more, n)| (1..60).contains(more) && (*more >= 10 || minute(after.get(*n)))) else { continue };
                    (hours * 60 + more, used + skip + n + usize::from(minute(after.get(n))))
                }
            } else {
                continue;
            }
        };
        let mut out: Vec<String> = words[..start].iter().map(|w| w.to_string()).collect();
        out.push(format!("{} минут", minutes));
        out.extend(rest[used..].iter().map(|w| w.to_string()));
        return out.join(" ");
    }
    text.to_string()
}

// the words Press.ahk knows. "нажми паузу" is not about the keyboard
pub(super) const KEYS: &[&str] = &[
    "контрол", "контроль", "кантрол", "кантрал", "контрл", "ctrl", "control", "шифт", "шифте", "shift", "альт", "альта", "alt", "вин", "винда",
    "виндовс", "windows", "win", "энтер", "интер", "enter", "ввод", "таб", "tab", "эскейп", "искейп", "эск", "escape", "esc", "пробел", "space",
    "спейс", "делит", "дел", "delete", "бэкспейс", "бекспейс", "backspace", "инсерт", "insert", "хоум", "home", "энд", "end", "вверх", "вниз",
    "влево", "вправо", "плюс", "минус", "равно", "точка", "запятая", "тильда", "эй", "а", "би", "бэ", "бе", "б", "си", "це", "цэ", "ц", "ди", "де",
    "дэ", "д", "и", "е", "эф", "ф", "джи", "же", "г", "эйч", "аш", "ай", "джей", "йот", "кей", "ка", "к", "эл", "эль", "л", "эм", "м", "эн", "н", "о",
    "оу", "пи", "пэ", "пе", "п", "кью", "ку", "ар", "эр", "р", "эс", "с", "ти", "тэ", "те", "т", "ю", "у", "ви", "вэ", "ве", "в", "дабл", "икс", "х",
    "уай", "игрек", "зет", "зэт", "з",
];

fn are_keys(text: &str) -> bool {
    const LINKS: &[&str] = &["на", "клавишу", "клавиши", "кнопку"];
    let latin = |w: &str| w.len() == 1 && w.is_ascii() || w.strip_prefix('f').is_some_and(|n| n.parse::<u8>().is_ok());
    text.split(' ').filter(|w| !LINKS.contains(w)).all(|w| KEYS.contains(&w) || latin(w) || numbers::parse(w).is_some())
}

// slots of a known command
pub fn slots(text: &str, cmd: &JCommand) -> Slots {
    let lang = i18n::get_language();
    let full = normalize(text);
    fill(&full, cmd, &lang)
        .or_else(|| fill(&strip_fillers(&full, &lang), cmd, &lang))
        .map(|(_, slots)| slots)
        .unwrap_or_default()
}

// a value named apart from the phrase: "30 выключить плиту", "два часа".
// None if something is missing
pub fn slots_from(value: &str, cmd: &JCommand) -> Option<Slots> {
    let wants = |name: &str| cmd.exe_args.iter().any(|arg| arg.contains(name));
    let value = normalize(value);
    let mut words: Vec<&str> = value.split_whitespace().collect();
    let mut slots = Slots::new();

    if wants("{number}") {
        // the longest number: "двадцать пять", not "двадцать"
        let (start, end, number) = (0..words.len())
            .flat_map(|start| (start + 1..=words.len()).rev().map(move |end| (start, end)))
            .find_map(|(start, end)| Some((start, end, numbers::parse(&words[start..end].join(" "))?)))?;
        slots.insert("number".into(), SlotValue::Number(number as f64));
        words.drain(start..end);
        const UNITS: &[&str] = &["минут", "час", "секунд", "процент"];
        words.retain(|word| !UNITS.iter().any(|unit| word.starts_with(unit)));
    }
    if wants("{text}") {
        if words.is_empty() {
            return None;
        }
        slots.insert("text".into(), SlotValue::Text(words.join(" ")));
    }
    Some(slots)
}

// "громкость {number}" + "громкость тридцать" -> number = 30.
// the score is the number of matched words
fn fill(text: &str, cmd: &JCommand, lang: &str) -> Option<(usize, Slots)> {
    cmd.get_phrases(lang).iter().chain(cmd.get_heard(lang))
        .filter(|p| p.contains('{'))
        .filter_map(|p| fill_phrase(text, &normalize(p)))
        .max_by_key(|(score, _)| *score)
}

fn fill_phrase(text: &str, phrase: &str) -> Option<(usize, Slots)> {
    let words: Vec<&str> = text.split(' ').collect();
    let pattern: Vec<&str> = phrase.split(' ').collect();
    let mut slots = Slots::new();
    let score = fill_from(&words, &pattern, &mut slots)?;
    Some((score, slots))
}

fn fill_from(words: &[&str], pattern: &[&str], slots: &mut Slots) -> Option<usize> {
    let Some((first, rest)) = pattern.split_first() else {
        return words.is_empty().then_some(0);
    };

    let Some(name) = first.strip_prefix('{').and_then(|s| s.strip_suffix('}')) else {
        let (word, others) = words.split_first()?;
        return same_word(word, first).then(|| fill_from(others, rest, slots)).flatten().map(|s| s + 1);
    };

    // the shortest value that lets the rest match
    for len in 1..=words.len() {
        let value = words[..len].join(" ");
        let value = if name == "number" {
            match numbers::parse(&value) {
                Some(n) => SlotValue::Number(n as f64),
                None => continue,
            }
        } else {
            SlotValue::Text(value)
        };
        if let Some(score) = fill_from(&words[len..], rest, slots) {
            slots.insert(name.to_string(), value);
            return Some(score);
        }
    }
    None
}

fn chars(text: &str) -> Vec<char> {
    text.chars().collect()
}

// the same word in another form: "минуту" and "минут"
fn same_word(a: &str, b: &str) -> bool {
    let a = brands::word(a);
    if a == b {
        return true;
    }
    let (a, b) = (chars(a), chars(b));
    a.len() > 3 && b.len() > 3 && {
        let alike = ratio(&a, &b);
        // or misheard: "окрой" and "открой"
        (a[..3] == b[..3] && alike >= 80.0) || (alike >= 88.0 && !contradict(&[&a.iter().collect::<String>()], &[&b.iter().collect::<String>()]))
    }
}

// a few words before the command: "ой забыл открой браузер". Words after it change
// the meaning: "открой настройки" and "открой настройки звука".
// one word is too little: "пауза" may be a part of any talk
fn contained<'a>(
    text: &str,
    lang: &str,
    all: impl Iterator<Item = (&'a PathBuf, &'a JCommand)>,
) -> Option<(&'a PathBuf, &'a JCommand)> {
    let padded = format!(" {} ", text);
    let mut best = None;
    let mut best_len = 0;

    for (path, cmd) in all.filter(|(_, c)| !c.exact) {
        for phrase in cmd.get_phrases(lang).iter().filter(|p| !p.contains('{')) {
            let phrase = normalize(phrase);
            if phrase.split(' ').count() < 2 || phrase.len() <= best_len {
                continue;
            }
            let Some(before) = padded.strip_suffix(&format!(" {} ", phrase)) else { continue };
            if before.ends_with(" не") || before.split_whitespace().count() > MAX_WORDS_BEFORE {
                continue;
            }
            best = Some((path, cmd));
            best_len = phrase.len();
        }
    }
    best
}

fn similar<'a>(
    text: &str,
    lang: &str,
    all: impl Iterator<Item = (&'a PathBuf, &'a JCommand)>,
) -> Option<(&'a PathBuf, &'a JCommand, f64)> {
    let mut best = None;
    let mut best_score = 0.0;

    for (path, cmd) in all {
        let limit = if cmd.exact { EXACT_THRESHOLD } else { config::CMD_RATIO_THRESHOLD };
        for phrase in cmd.get_phrases(lang).iter().filter(|p| !p.contains('{')) {
            let score = similarity(text, &normalize(phrase));
            if score >= limit && score > best_score {
                best = Some((path, cmd));
                best_score = score;
            }
        }
    }

    match best {
        Some((_, cmd)) => info!("Similar: '{}' -> '{}' ({:.0}%)", text, cmd.id, best_score),
        None => debug!("Nothing similar to '{}'", text),
    }
    best.map(|(path, cmd)| (path, cmd, best_score))
}

// 0 when the phrases are about different things, however alike the letters are
fn similarity(text: &str, phrase: &str) -> f64 {
    let words: Vec<&str> = text.split(' ').collect();
    let phrase_words: Vec<&str> = phrase.split(' ').collect();
    if contradict(&words, &phrase_words) {
        return 0.0;
    }
    // just "открой": there is nothing to choose by
    if words.iter().all(|w| is_verb(w)) && !phrase_words.iter().all(|w| is_verb(w)) {
        return 0.0;
    }

    // "приложение", "окно": not a word about what to do with it
    const THINGS: &[&str] = &["прилож", "окн", "програм", "вклад", "страниц", "текущ", "это", "эту", "этой"];
    if words.iter().all(|w| !is_verb(w) && THINGS.iter().any(|t| w.starts_with(t))) && phrase_words.len() > 1 {
        return 0.0;
    }
    // a lone "приложение" once closed the window he worked in: to close, "закрой" has to be heard, at least roughly
    if let Some(off) = phrase_words.iter().find(|w| TURN_OFF.iter().any(|v| w.starts_with(v))) {
        if !words.iter().any(|w| TURN_OFF.iter().any(|v| w.starts_with(v)) || ratio(&chars(w), &chars(off)) >= 60.0) {
            return 0.0;
        }
    }

    // "открой" fits everything, what matters is what to open
    let joined = ratio(&chars(&compact(text)), &chars(&compact(phrase)));
    const LINKS: &[&str] = &["в", "на", "и", "с", "по", "из", "от", "до", "о", "к"];
    let same_thing = phrase_words.iter()
        .filter(|w| !is_verb(w) && !LINKS.contains(w))
        .all(|w| words.iter().any(|t| ratio(&chars(t), &chars(w)) >= 70.0));
    if !same_thing && joined < 88.0 {
        return 0.0;
    }

    // extra words make the match weaker
    let extra = words.len().abs_diff(phrase_words.len()).saturating_sub(1) as f64;
    joined - extra * 5.0
}

const TURN_ON: &[&str] = &["включ", "запус", "откро", "сверн", "покаж", "увімк", "відкр", "open", "launch", "start"];
const TURN_OFF: &[&str] = &["выключ", "отключ", "закро", "развер", "выруб", "убер", "вимкн", "закри", "close", "exit", "stop"];

fn is_verb(word: &str) -> bool {
    let starts = |list: &[&str]| list.iter().any(|v| word.starts_with(v));
    starts(TURN_ON) || starts(TURN_OFF) || starts(&["сдела", "постав", "перекл", "зайди", "найди", "установ"])
}

// words of one line exclude each other: "включи компьютер" must not shut the PC down
const OPPOSITES: &[&[&[&str]]] = &[
    &[TURN_ON, TURN_OFF],
    &[&["громч", "погромч", "приба", "увелич", "больш"], &["тише", "потиш", "убав", "уменьш", "меньш"]],
    &[&["следующ"], &["предыдущ", "прошл"]],
    &[&["вперед"], &["назад"]],
    &[&["вверх", "верх"], &["вниз", "низ"]],
    &[&["вправо", "право", "прав"], &["влево", "лево", "лев"]],
    &[&["темн"], &["светл"]],
    &[&["русск"], &["английск"]],
    &[&["минимум", "минимал"], &["максимум", "максимал", "полн"]],
    &[&["скопир"], &["встав"], &["вырез"]],
    &[&["перв"], &["втор"], &["трет"], &["четверт"], &["пят"], &["шест"], &["седьм"], &["восьм"], &["послед"]],
    &[&["наушник"], &["колонк", "динамик"]],
    &[&["отмен"], &["верни", "повтор"]],
];

fn contradict(text: &[&str], phrase: &[&str]) -> bool {
    let side = |words: &[&str], group: &[&[&str]]| {
        group.iter().position(|stems| words.iter().any(|w| stems.iter().any(|s| w.starts_with(s))))
    };
    let negated = |words: &[&str]| words.contains(&"не");

    // three outputs: "маленькие колонки" are not simply "колонки"
    let small = |words: &[&str]| words.iter().any(|w| w.starts_with("маленьк"));

    negated(text) != negated(phrase)
        || small(text) != small(phrase)
        || OPPOSITES.iter().any(|group| {
            matches!((side(text, group), side(phrase, group)), (Some(a), Some(b)) if a != b)
        })
}

// "включи" and "выключи", "вперед" and "назад"
pub fn contradicts(text: &str, phrase: &str) -> bool {
    contradict(&text.split(' ').collect::<Vec<_>>(), &phrase.split(' ').collect::<Vec<_>>())
}

// is this command a reasonable answer to the phrase? checks the guess of the classifier
pub fn plausible(text: &str, cmd: &JCommand) -> bool {
    let lang = i18n::get_language();
    let text = strip_fillers(&normalize(text), &lang);
    !cmd.exact && cmd.get_phrases(&lang).iter()
        .filter(|p| !p.contains('{'))
        .any(|p| similarity(&text, &normalize(p)) >= 60.0)
}

// "сверни окна и сделай тише" -> two commands. None if any part is not a command
pub fn split<'a>(text: &str, commands: &'a [JCommandsList]) -> Option<Vec<(String, Found<'a>)>> {
    split_by(text, |part| find(part, commands))
}

pub fn split_by<'a>(text: &str, find: impl Fn(&str) -> Option<Found<'a>>) -> Option<Vec<(String, Found<'a>)>> {
    let text = normalize(text);
    let mut parts = vec![Vec::new()];
    for word in text.split(' ') {
        if matches!(word, "и" | "потом" | "затем" | "and" | "then" | "та") {
            parts.push(Vec::new());
        } else {
            parts.last_mut().unwrap().push(word);
        }
    }
    let parts: Vec<String> = parts.into_iter().filter(|p| !p.is_empty()).map(|p| p.join(" ")).collect();
    if parts.len() < 2 {
        return None;
    }
    parts.into_iter().map(|part| find(&part).map(|f| (part, f))).collect()
}
