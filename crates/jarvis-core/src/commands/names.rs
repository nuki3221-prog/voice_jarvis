// "закрой киберпанк" and the window "Cyberpunk 2077": the same name said in Russian and written in English

use seqdiff::ratio;

use super::matcher;

// how sure it must be. Closing the wrong program is worse than asking again
const ENOUGH: f64 = 80.0;
const SHORT_NAME: f64 = 90.0;
const LEAD: f64 = 8.0;

const VERBS: &[&str] = &["закрой", "закройте", "закрыть", "прикрой", "заверши"];
// these are said about lamps and kettles too
const UNSURE_VERBS: &[&str] = &["убери", "выключи", "отключи", "выруби", "останови"];
// they say what it is, not which one
const KINDS: &[&str] = &["игру", "игра", "программу", "приложение", "окно", "окошко", "эту", "это", "мою", "мой", "наш", "мне"];
// parts of names that mean nothing by themselves
const COMMON: &[&str] = &["windows", "microsoft", "adobe", "google", "steam", "the", "and", "for", "app", "application", "desktop", "internet",
    "browser", "client", "host", "service", "studio", "game", "launcher", "tool", "win64", "win32", "shipping", "edition", "version", "release", "beta"];

// names that are translated or not read by the rules. The beginning of the word is enough
const KNOWN: &[(&str, &str)] = &[
    ("киберпанк", "cyberpunk"), ("ведьмак", "witcher"), ("витчер", "witcher"), ("витчир", "witcher"), ("блокнот", "notepad"), ("калькулятор", "calculator"),
    ("дота", "dota"), ("доту", "dota"), ("доты", "dota"), ("доте", "dota"), ("танки", "tanks"), ("нвидиа", "nvidia"),
    ("джемини", "gemini"), ("батлфилд", "battlefield"), ("палворлд", "palworld"), ("сайберпанк", "cyberpunk"),
];
const SAME_LETTERS: f64 = 60.0;

#[derive(Debug, PartialEq)]
pub struct Closing {
    // what to close, without "игру"
    pub name: String,
    // "закрой игру", nothing else is said
    pub any_game: bool,
    // it is about a program for sure
    pub sure: bool,
}

// None: he does not ask to close something
pub fn closing(text: &str) -> Option<Closing> {
    let text = matcher::clean(text);
    let mut words = text.split_whitespace().peekable();
    let verb = words.next()?;
    let mut sure = VERBS.contains(&verb);
    if ["выйди", "выйти"].contains(&verb) && words.peek().is_some_and(|w| ["из", "с"].contains(w)) {
        words.next();
        sure = true;
    } else if !sure && !UNSURE_VERBS.contains(&verb) {
        return None;
    }

    let rest: Vec<&str> = words.collect();
    if rest.is_empty() {
        return None;
    }
    let named = rest.iter().skip_while(|w| KINDS.contains(w)).copied().collect::<Vec<_>>().join(" ");
    Some(Closing {
        any_game: named.is_empty() && rest.iter().any(|w| w.starts_with("игр")),
        name: named,
        sure,
    })
}

// which of the programs are meant, each one has several names. Empty: it is not clear
pub fn choose(said: &str, programs: &[Vec<String>]) -> Vec<usize> {
    if let Some(one) = choose_one(said, programs) {
        return vec![one];
    }
    // "закрой блендер и фотошоп": all of them or none
    let parts: Vec<&str> = said.split(" и ").collect();
    if parts.len() < 2 {
        return Vec::new();
    }
    let mut found: Vec<usize> = match parts.iter().map(|part| choose_one(part, programs)).collect::<Option<_>>() {
        Some(found) => found,
        None => return Vec::new(),
    };
    found.sort();
    found.dedup();
    found
}

fn choose_one(said: &str, programs: &[Vec<String>]) -> Option<usize> {
    let mut scores: Vec<(usize, f64)> = programs.iter().enumerate()
        .map(|(i, names)| (i, names.iter().map(|name| likeness(said, name)).fold(0.0, f64::max)))
        .collect();
    scores.sort_by(|a, b| b.1.total_cmp(&a.1));

    let (best, score) = *scores.first()?;
    let next = scores.get(1).map_or(0.0, |(_, score)| *score);
    let enough = if consonants(&sound(said)).len() < 3 { SHORT_NAME } else { ENOUGH };
    (score >= enough && score - next >= LEAD).then_some(best)
}

// 0-100. A part of the name is enough: nobody says "Batman Arkham Knight" to the end
pub fn likeness(said: &str, name: &str) -> f64 {
    const NUMBERS: &[&str] = &["один", "два", "три", "четыре", "пять", "шесть", "семь"];
    let is_number = |word: &str| word.chars().all(|c| c.is_ascii_digit()) || NUMBERS.contains(&word);
    let said_words: Vec<String> = matcher::normalize(said).split(' ').filter(|w| !is_number(w))
        .map(|w| KNOWN.iter().find(|(russian, _)| w.starts_with(russian)).map_or(w, |(_, latin)| *latin).to_string()).collect();
    let name = split_joined(name);
    let words: Vec<String> = matcher::normalize(&name).split(' ')
        .filter(|w| !w.is_empty() && !is_number(w)).map(str::to_string).collect();
    let said = sound(&said_words.join(" "));
    if said.len() < 2 {
        return 0.0;
    }

    let mut best = 0.0;
    for start in 0..words.len() {
        for end in start + 1..=words.len().min(start + 5) {
            let part = &words[start..end];
            if part.iter().all(|w| COMMON.contains(&w.as_str())) && part.len() < words.len() {
                continue;
            }
            best = alike(&said, &sound(&part.join(" "))).max(best);
        }
    }
    best
}

fn alike(a: &[char], b: &[char]) -> f64 {
    let (hard_a, hard_b) = (consonants(a), consonants(b));
    if hard_a.is_empty() || hard_b.is_empty() || hard_a[0] != hard_b[0] {
        return 0.0;
    }
    let all = ratio(without_ending(a), without_ending(b));
    // "ворота" and "word": there is too little in a short name
    if all < if hard_a.len().min(hard_b.len()) <= 3 { 90.0 } else { SAME_LETTERS } {
        return 0.0;
    }
    0.35 * all + 0.65 * ratio(&hard_a, &hard_b)
}

// "GenshinImpact" -> "Genshin Impact"
fn split_joined(name: &str) -> String {
    let mut out = String::new();
    let mut before = ' ';
    for c in name.chars() {
        if c.is_uppercase() && before.is_lowercase() {
            out.push(' ');
        }
        out.push(c);
        before = c;
    }
    out
}

// one letter for a sound, whatever alphabet it was written in. q is "ч", w is "ш"
fn sound(text: &str) -> Vec<char> {
    let mut out = Vec::new();
    for word in text.split_whitespace() {
        let latin = word.chars().any(|c| c.is_ascii_alphabetic());
        let spelled = if latin { latin_sound(word) } else { russian_sound(word) };
        for c in spelled.chars() {
            if out.last() != Some(&c) {
                out.push(c);
            }
        }
    }
    out
}

fn russian_sound(word: &str) -> String {
    word.replace("дж", "j").replace("тч", "ч").replace("кс", "ks").chars().map(|c| match c {
        'а' | 'я' => "a", 'б' => "b", 'в' => "v", 'г' => "g", 'д' => "d", 'е' | 'э' => "e", 'ж' => "j", 'з' => "z",
        'и' | 'й' | 'ы' => "i", 'к' => "k", 'л' => "l", 'м' => "m", 'н' => "n", 'о' => "o", 'п' => "p", 'р' => "r",
        'с' => "s", 'т' => "t", 'у' | 'ю' => "u", 'ф' => "f", 'х' => "h", 'ц' => "ts", 'ч' => "q", 'ш' | 'щ' => "w",
        'j' => "j", 'k' => "k", 's' => "s",
        _ => "",
    }).collect()
}

fn latin_sound(word: &str) -> String {
    let mut word = word.to_string();
    if word.len() > 3 && word.ends_with('e') {
        word.pop();
    }
    for (from, to) in [("tch", "Q"), ("ch", "Q"), ("sh", "W"), ("ph", "f"), ("th", "t"), ("ck", "k"), ("wh", "v"), ("qu", "kv"),
                       ("igh", "ai"), ("oo", "u"), ("ee", "i"), ("ea", "i"), ("ou", "u"), ("x", "ks"),
                       ("ce", "se"), ("ci", "si"), ("cy", "si"), ("au", "o")] {
        word = word.replace(from, to);
    }
    word.chars().map(|c| match c {
        'c' | 'q' => 'k', 'w' => 'v', 'y' => 'i', 'Q' => 'q', 'W' => 'w', c => c,
    }).collect()
}

// "оперу" and "опера"
fn without_ending(sound: &[char]) -> &[char] {
    match sound.split_last() {
        Some((last, rest)) if rest.len() > 2 && "aeiou".contains(*last) => rest,
        _ => sound,
    }
}

// what is left of a name in a bad microphone. "д" and "т", "б" and "п" are the same there
fn consonants(sound: &[char]) -> Vec<char> {
    let mut out: Vec<char> = Vec::new();
    for c in sound {
        let c = match c {
            'a' | 'e' | 'i' | 'o' | 'u' | 'h' => continue,
            'b' => 'p', 'd' => 't', 'g' => 'k', 'z' => 's', 'v' => 'f', 'j' => 'w',
            c => *c,
        };
        if out.last() != Some(&c) {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPEN: &[&[&str]] = &[
        &["claude", "Claude"], &["opera", "Opera GX Internet Browser"], &["dota2", "Dota 2", "dota 2 beta"], &["Telegram", "Telegram Desktop"],
        &["Cyberpunk2077", "Cyberpunk 2077"], &["blender", "Blender"], &["witcher3", "The Witcher 3"], &["BatmanAK", "Batman Arkham Knight"],
        &["Among Us"], &["aces", "War Thunder"], &["Photoshop", "Adobe Photoshop 2026"], &["GenshinImpact", "Genshin Impact"],
        &["cs2", "Counter-Strike 2"], &["eldenring", "ELDEN RING"], &["Rainmeter", "Rainmeter desktop customization tool"],
        &["notepad", "Notepad"], &["Minecraft", "Minecraft Launcher"], &["GTA5", "Grand Theft Auto V"], &["vlc", "VLC media player"],
        &["7DaysToDie", "7 Days To Die"], &["WINWORD", "Microsoft Word"], &["RobloxPlayerBeta", "Roblox"], &["zoom", "Zoom Meetings"],
        &["Super Bunny Man"], &["Twinkle Tray"], &["qbittorrent", "qBittorrent"], &["Подсчёт", "Калькулятор"],
    ];

    fn chosen(said: &str) -> Vec<&'static str> {
        let open: Vec<Vec<String>> = OPEN.iter().map(|names| names.iter().map(|n| n.to_string()).collect()).collect();
        choose(said, &open).into_iter().map(|i| OPEN[i][0]).collect()
    }

    #[test]
    fn said_in_russian_written_in_english() {
        let mut wrong = Vec::new();
        for (said, expected) in [
            ("киберпанк", "Cyberpunk2077"), ("cyberpunk", "Cyberpunk2077"), ("блендер", "blender"), ("блэндер", "blender"),
            ("бэтмена", "BatmanAK"), ("бэтмен аркхем найт", "BatmanAK"), ("амонг ас", "Among Us"), ("вар тандер", "aces"), ("фотошоп", "Photoshop"),
            ("геншин импакт", "GenshinImpact"), ("геншин", "GenshinImpact"), ("контр страйк", "cs2"), ("элден ринг", "eldenring"),
            ("рейнметр", "Rainmeter"), ("майнкрафт", "Minecraft"), ("роблокс", "RobloxPlayerBeta"), ("зум", "zoom"),
            ("оперу", "opera"), ("доту", "dota2"), ("дота два", "dota2"), ("телеграм", "Telegram"), ("клод", "claude"),
            ("ворд", "WINWORD"), ("супер банни мэн", "Super Bunny Man"), ("калькулятор", "Подсчёт"), ("битторрент", "qbittorrent"),
            ("витчер", "witcher3"),
        ] {
            if chosen(said) != [expected] {
                let best = OPEN.iter().map(|names| (names.iter().map(|n| likeness(said, n)).fold(0.0, f64::max) as i32, names[0])).max();
                let right = OPEN.iter().find(|names| names[0] == expected).unwrap().iter().map(|n| likeness(said, n) as i32).max();
                wrong.push((said, right, best));
            }
        }
        assert!(wrong.is_empty(), "{:#?}", wrong);
        assert_eq!(chosen("блендер и фотошоп"), ["blender", "Photoshop"]);
    }

    #[test]
    fn other_things_are_not_programs() {
        let mut wrong = Vec::new();
        for said in ["дверь", "свет", "чайник", "звук", "музыку", "рот", "глаза", "тему", "кран", "окно на кухне", "телевизор", "микрофон", "интернет",
                     "компьютер", "браузер", "вкладку", "блендер и дверь", "вопрос", "зону", "кондиционер", "холодильник", "дело", "магазин", "плиту",
                     "скайп", "дискорд", "гудини", "стим", "спотифай", "лампу", "ворота", "экран", "монитор", "уведомления"] {
            if !chosen(said).is_empty() {
                wrong.push((said, chosen(said)));
            }
        }
        assert!(wrong.is_empty(), "{:?}", wrong);
    }

    #[test]
    fn what_to_close() {
        let _ = crate::i18n::init("ru");
        let name = |text: &str| closing(text).map(|c| (c.name, c.any_game, c.sure));
        assert_eq!(name("закрой пожалуйста киберпанк"), Some(("киберпанк".into(), false, true)));
        assert_eq!(name("закрой игру киберпанк"), Some(("киберпанк".into(), false, true)));
        assert_eq!(name("выйди из блендера"), Some(("блендера".into(), false, true)));
        assert_eq!(name("закрой игру"), Some((String::new(), true, true)));
        assert_eq!(name("выключи чайник"), Some(("чайник".into(), false, false)));
        assert_eq!(name("не закрывай блендер"), None);
        assert_eq!(name("закрой"), None);
        assert_eq!(name("открой блендер"), None);
    }
}
