// The speech model writes names in Latin letters, the commands have them in Russian

const BRANDS: &[(&str, &str)] = &[
    ("chatgpt", "чат гпт"), ("chat gpt", "чат гпт"), ("gpt", "гпт"), ("gpt", "джипити"), ("discord", "дискорд"), ("telegram", "телеграм"),
    ("viber", "вайбер"), ("spotify", "спотифай"), ("steam", "стим"), ("youtube", "ютуб"), ("google", "гугл"),
    ("github", "гитхаб"), ("git hub", "гитхаб"), ("claude", "клод"), ("gemini", "джемини"), ("photoshop", "фотошоп"),
    ("after effects", "афтер эффектс"), ("da vinci resolve", "давинчи резолв"), ("davinci resolve", "давинчи резолв"),
    ("da vinci", "давинчи"), ("davinci", "давинчи"), ("substance painter", "сабстанс пейнтер"),
    ("substance", "сабстанс"), ("houdini", "гудини"), ("cinema", "синема"), ("maya", "майя"), ("topaz", "топаз"), ("acrobat", "акробат"),
    ("obs", "обс"), ("word", "ворд"), ("chrome", "хром"), ("epic games", "эпик геймс"), ("epic", "эпик"),
    ("xbox", "иксбокс"), ("playstation", "плейстейшен"), ("among us", "амонг ас"), ("twitch", "твич"),
    ("tiktok", "тикток"), ("tik tok", "тикток"), ("wildberries", "вайлдберриз"), ("instagram", "инстаграм"),
    ("pinterest", "пинтерест"), ("gmail", "гмейл"), ("logitech", "логитек"), ("nvidia", "нвидиа"),
    ("powershell", "пауэр шелл"), ("power shell", "пауэр шелл"), ("visual studio", "вижуал студио"),
    ("pureref", "пьюр реф"), ("pure ref", "пьюр реф"), ("sharex", "шарикс"), ("voicemeeter", "войс митер"),
    ("voice meeter", "войс митер"), ("wi fi", "вай фай"), ("wifi", "вай фай"), ("bluetooth", "блютуз"),
    ("vpn", "впн"), ("windows", "виндовс"), ("hd rezka", "эйч ди резка"), ("jarvis", "джарвис"),
];

// other ways to say the same name, only for the comparison by sound
const SPOKEN: &[(&str, &str)] = &[
    ("чат гпт", "чат жпт"), ("чат гпт", "чат шпт"), ("чат гпт", "шат шпт"), ("чат гпт", "чат гэ пэ тэ"),
    ("ютуб", "ютюб"), ("дискорд", "дискорт"), ("телеграм", "телега"), ("телеграм", "телегу"),
];

pub fn spoken(phrase: &str) -> Vec<String> {
    SPOKEN.iter()
        .map(|pair| swap(phrase, std::iter::once(*pair)))
        .filter(|other| other != phrase)
        .collect()
}

// names of one word: latin, russian
pub fn names() -> impl Iterator<Item = (&'static str, &'static str)> {
    BRANDS.iter().copied().filter(|(latin, _)| !latin.contains(' '))
}

// one word: "youtube" -> "ютуб"
pub fn word(word: &str) -> &str {
    BRANDS.iter().find(|(latin, _)| *latin == word).map_or(word, |(_, russian)| *russian)
}

fn swap<'a>(text: &str, pairs: impl Iterator<Item = (&'a str, &'a str)>) -> String {
    let mut padded = format!(" {} ", text);
    for (from, to) in pairs {
        padded = padded.replace(&format!(" {} ", from), &format!(" {} ", to));
    }
    padded.trim().to_string()
}

pub fn to_russian(text: &str) -> String {
    if !text.chars().any(|c| c.is_ascii_alphabetic()) {
        return text.to_string();
    }
    swap(text, BRANDS.iter().copied())
}

// None: there are no such names in the phrase
pub fn to_latin(phrase: &str) -> Option<String> {
    let latin = swap(phrase, BRANDS.iter().map(|(latin, russian)| (*russian, *latin)));
    (latin != phrase).then_some(latin)
}
