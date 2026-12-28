// What was done a moment ago: "ещё", "ещё тише", "закрой ещё", "эту тоже".
//
// Only successful commands get here, never the words heard in the room. Kept: the id of the command,
// its number, the keys it pressed and the time. A name or a text said in a command is not kept.
// Lives in memory and in context.json next to the settings, so a restart does not lose the thread.
// An action is forgotten by itself in minutes, all of them when the microphone is turned off

use std::path::{Path, PathBuf};

use jarvis_core::{commands::{self, matcher::{self, Found, Slots}, JCommand, JCommandsList, SlotValue}, APP_CONFIG_DIR};
use once_cell::sync::Lazy;
use parking_lot::Mutex;
use serde_json::{json, Value};

// seconds
const FRESH: u64 = 5 * 60;
// closing one more thing by an old memory is worse than asking
const FRESH_CLOSING: u64 = 2 * 60;
// without the name "ещё" is a word of any talk
const FRESH_UNCALLED: u64 = 30;
const KEEP: usize = 8;

#[derive(Clone, Debug, PartialEq)]
pub struct Action {
    pub id: String,
    pub number: Option<f64>,
    // "контрол шифт эс", only for key_press
    pub keys: Option<String>,
    pub at: u64,
}

pub enum Next<'a> {
    // not a continuation
    New,
    // the same once more
    Repeat(Found<'a>),
    // a continuation, but of what? The text is for the person
    Unclear(&'static str),
    // "ещё открой блокнот": a usual command, "ещё" adds nothing
    Plain(String),
}

static HISTORY: Lazy<Mutex<Vec<Action>>> = Lazy::new(|| Mutex::new(file().map(|f| load(&f, now())).unwrap_or_default()));

fn file() -> Option<PathBuf> {
    if commands::rehearsing() {
        return None;
    }
    APP_CONFIG_DIR.get().map(|dir| dir.join("context.json"))
}

pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn load(file: &Path, now: u64) -> Vec<Action> {
    let Some(Value::Array(saved)) = std::fs::read_to_string(file).ok().and_then(|text| serde_json::from_str(&text).ok()) else { return Vec::new() };
    let mut actions: Vec<Action> = saved.iter()
        .filter_map(|a| Some(Action { id: a["id"].as_str()?.to_string(), number: a["number"].as_f64(), keys: a["keys"].as_str().map(String::from), at: a["at"].as_u64()? }))
        .filter(|a| fresh(a, now, FRESH))
        .collect();
    actions.drain(..actions.len().saturating_sub(KEEP));
    actions
}

fn save(file: &Path, actions: &[Action]) -> std::io::Result<()> {
    let list: Vec<Value> = actions.iter().map(|a| json!({ "id": a.id, "number": a.number, "keys": a.keys, "at": a.at })).collect();
    let part = file.with_extension("json.part");
    std::fs::write(&part, Value::Array(list).to_string())?;
    std::fs::rename(part, file)
}

// the clock may be moved back, then the action is from the future
fn fresh(action: &Action, now: u64, limit: u64) -> bool {
    action.at <= now && now - action.at <= limit
}

pub fn remember(cmd: &JCommand, slots: &Slots) {
    // a talk between two "тише" changes nothing, but "говори тише" can be continued
    if (cmd.cmd_type == "voice" && !cmd.repeats()) || cmd.cmd_type == "stop_chaining" {
        return;
    }
    let number = match slots.get("number") {
        Some(SlotValue::Number(number)) => Some(*number),
        _ => None,
    };
    let keys = match slots.get("text") {
        Some(SlotValue::Text(keys)) if cmd.id == "key_press" => Some(keys.clone()),
        _ => None,
    };
    let mut history = HISTORY.lock();
    history.push(Action { id: cmd.id.clone(), number, keys, at: now() });
    let extra = history.len().saturating_sub(KEEP);
    history.drain(..extra);
    store(&history);
}

pub fn forget() {
    let mut history = HISTORY.lock();
    history.clear();
    store(&history);
}

fn store(history: &[Action]) {
    if let Some(Err(e)) = file().map(|file| save(&file, history)) {
        warn!("The context is not saved: {}", e);
    }
}

pub fn continues<'a>(text: &str, called: bool, list: &'a [JCommandsList]) -> Next<'a> {
    let history = HISTORY.lock().clone();
    resolve(text, called, &history, now(), list)
}

// the last action, if it can be repeated
pub fn last_again<'a>(called: bool, list: &'a [JCommandsList]) -> Option<Found<'a>> {
    match continues("еще", called, list) {
        Next::Repeat(found) => Some(found),
        _ => None,
    }
}

// for the model: "volume_down, tab_close", the newest is the last
pub fn describe(list: &[JCommandsList]) -> Option<String> {
    let history = HISTORY.lock();
    let now = now();
    let recent: Vec<&str> = history.iter().filter(|a| fresh(a, now, FRESH) && commands::get_command_by_id(list, &a.id).is_some())
        .map(|a| a.id.as_str()).collect();
    (!recent.is_empty()).then(|| recent[recent.len().saturating_sub(3)..].join(", "))
}

const AGAIN: &[&str] = &["еще", "тоже", "также", "снова", "опять", "повтори", "повторно"];
// words that do not say what to repeat
const EMPTY: &[&str] = &["раз", "разок", "разочек", "один", "одну", "одно", "эту", "этот", "это", "эти", "и", "немного", "немножко", "чуть", "чуточку",
    "чутка", "капельку", "то", "же", "самое", "сделай", "пусть", "столько", "теперь", "вот", "давай", "ну"];
// other ways to say "ещё", only after his name: in a talk they mean anything
const AS_AGAIN: &[&str] = &["в том же духе", "том же духе", "туда же", "столько же", "так же", "мало убавил", "мало прибавил", "мало добавил", "мало уменьшил", "мало увеличил", "этого мало", "маловато"];
const CLOSING: &[&str] = &["закрой", "закрывай", "закрой-ка", "убери", "закрыть"];

fn closes(id: &str) -> bool {
    id.ends_with("_close") || id == "close_by_name"
}

fn resolve<'a>(text: &str, called: bool, history: &[Action], now: u64, list: &'a [JCommandsList]) -> Next<'a> {
    let text = matcher::clean(text);
    if let Some(said) = AS_AGAIN.iter().find(|said| called && format!(" {} ", text).contains(&format!(" {} ", said))) {
        // not a continuation of anything known: the phrase stays as it was
        return match resolve(&text.replacen(said, "еще", 1), called, history, now, list) {
            Next::Plain(_) => Next::New,
            next => next,
        };
    }
    let words: Vec<&str> = text.split_whitespace().collect();
    // "и эту"
    let pointed = words.iter().all(|w| EMPTY.contains(w)) && words.iter().any(|w| ["эту", "этот", "эти"].contains(w));
    if !(words.iter().any(|w| AGAIN.contains(w)) || pointed) || words.contains(&"не") {
        return Next::New;
    }
    let rest: Vec<&str> = words.iter().filter(|w| !AGAIN.contains(w) && !EMPTY.contains(w)).copied().collect();
    let limit = |action: &Action| {
        let limit = if closes(&action.id) { FRESH_CLOSING } else { FRESH };
        if called { limit } else { limit.min(FRESH_UNCALLED) }
    };
    let recent: Vec<(&Action, &'a PathBuf, &'a JCommand)> = history.iter().rev().filter(|a| fresh(a, now, limit(a)))
        .filter_map(|a| commands::get_command_by_id(list, &a.id).map(|(path, cmd)| (a, path, cmd)))
        .collect();
    let again = |(action, path, cmd): &(&Action, &'a PathBuf, &'a JCommand)| Next::Repeat(Found {
        path, cmd,
        slots: action.number.map(|n| ("number".to_string(), SlotValue::Number(n))).into_iter()
            .chain(action.keys.clone().map(|keys| ("text".to_string(), SlotValue::Text(keys)))).collect(),
        how: "context", sure: 1.0,
    });

    // without his name a bare "ещё" may be about tea: it closes nothing. "закрой ещё" says it clearly
    let allowed = |cmd: &JCommand| cmd.repeats() && (called || !closes(&cmd.id));

    // "закрой ещё": only a thing that can be closed one after another, and only if it was the last one closed
    if !rest.is_empty() && rest.iter().all(|w| CLOSING.contains(w)) {
        return match recent.iter().find(|(a, ..)| closes(&a.id)) {
            Some(last) if last.2.repeats() => again(last),
            _ => Next::Unclear("Что закрыть ещё? Назовите программу или скажите «вкладку»"),
        };
    }
    if rest.is_empty() {
        return match recent.first() {
            Some(last) if allowed(last.2) => again(last),
            _ => Next::Unclear("Что повторить?"),
        };
    }
    if let Some(same) = recent.iter().find(|(.., cmd)| cmd.repeats() && rest.iter().all(|w| cmd.again_words().iter().any(|a| a == w))) {
        return if allowed(same.2) { again(same) } else { Next::Unclear("Что закрыть ещё?") };
    }
    // "напечатай я тоже приду": these words belong to the text
    if matcher::find_sure(&text, list).is_some() {
        return Next::New;
    }
    let after = words.iter().skip_while(|w| AGAIN.contains(w) || **w == "и").copied().collect::<Vec<_>>().join(" ");
    if matcher::find_sure(&after, list).is_some() {
        return Next::Plain(after);
    }
    Next::Plain(words.iter().filter(|w| !AGAIN.contains(w)).copied().collect::<Vec<_>>().join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packs() -> Vec<JCommandsList> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resources/commands");
        std::fs::read_dir(root).unwrap().flatten().filter(|e| e.path().is_dir()).map(|e| {
            let mut pack: JCommandsList = toml::from_str(&std::fs::read_to_string(e.path().join("command.toml")).unwrap()).unwrap();
            pack.path = e.path();
            pack
        }).collect()
    }

    // history: "id" or "id:number", every one a second after another, the last one is `ago` seconds old
    fn next(text: &str, called: bool, history: &[&str], ago: u64) -> String {
        let _ = jarvis_core::i18n::init("ru");
        let list = packs();
        let now = 100_000;
        let actions: Vec<Action> = history.iter().rev().enumerate().map(|(i, item)| {
            let (id, number) = item.split_once(':').map_or((*item, None), |(id, n)| (id, n.parse().ok()));
            assert!(commands::get_command_by_id(&list, id).is_some(), "{}", id);
            Action { id: id.to_string(), number, keys: (id == "key_press").then(|| "альт таб".to_string()), at: now - ago - i as u64 }
        }).collect::<Vec<_>>().into_iter().rev().collect();
        let answer = match resolve(text, called, &actions, now, &list) {
            Next::New => "new".to_string(),
            Next::Repeat(found) => match found.slots.get("number") {
                Some(SlotValue::Number(n)) => format!("{}:{}", found.cmd.id, n),
                _ => found.cmd.id.clone(),
            },
            Next::Unclear(_) => "?".to_string(),
            Next::Plain(text) => format!("={}", text),
        };
        answer
    }

    #[test]
    fn once_more() {
        assert_eq!(next("ещё", true, &["volume_down"], 5), "volume_down");
        assert_eq!(next("ещё тише", true, &["volume_down"], 5), "volume_down");
        assert_eq!(next("ещё чуть-чуть потише", true, &["volume_down", "discord_open"], 5), "volume_down");
        assert_eq!(next("ещё раз", true, &["volume_down_by:20"], 5), "volume_down_by:20");
        assert_eq!(next("закрой ещё", true, &["tab_close"], 5), "tab_close");
        assert_eq!(next("закрой ещё одну", true, &["tab_close", "volume_up"], 5), "tab_close");
        assert_eq!(next("эту тоже", true, &["tab_close"], 5), "tab_close");
        assert_eq!(next("закрой эту тоже", true, &["tab_close"], 5), "tab_close");
        assert_eq!(next("и эту", true, &["tab_close"], 5), "tab_close");
        assert_eq!(next("ещё одну вкладку", true, &["tab_new"], 5), "tab_new");
        assert_eq!(next("ещё одну вкладку", true, &["tab_new", "tab_close"], 5), "tab_close");
    }

    #[test]
    fn once_more_in_other_words() {
        assert_eq!(next("давай ещё", true, &["volume_down"], 5), "volume_down");
        assert_eq!(next("давай в том же духе", true, &["volume_down"], 5), "volume_down");
        assert_eq!(next("мало убавил", true, &["volume_down_by:20"], 5), "volume_down_by:20");
        assert_eq!(next("добавь столько же", true, &["volume_up_by:15"], 5), "volume_up_by:15");
        assert_eq!(next("и следующую туда же", true, &["tab_close"], 5), "tab_close");
        assert_eq!(next("в том же духе", false, &["volume_down"], 5), "new");
        assert_eq!(next("закинь файл туда же", true, &["volume_down"], 5), "new");
    }

    #[test]
    fn the_other_way_is_another_command() {
        assert_eq!(next("ещё тише", true, &["volume_up"], 5), "=тише");
        assert_eq!(next("ещё громче", true, &["volume_down"], 5), "=громче");
        assert_eq!(next("и ещё открой блокнот", true, &["tab_close"], 5), "new");
        assert_eq!(next("закрой ещё блендер", true, &["tab_close"], 5), "=закрой блендер");
    }

    #[test]
    fn asks_instead_of_guessing() {
        assert_eq!(next("закрой ещё", true, &["discord_close"], 5), "?");
        assert_eq!(next("закрой ещё", true, &["tab_close", "close_by_name"], 5), "?");
        assert_eq!(next("закрой ещё", true, &["window_close"], 5), "?");
        assert_eq!(next("закрой ещё", true, &[], 5), "?");
        assert_eq!(next("ещё", true, &["volume_down", "discord_open"], 5), "?");
        assert_eq!(next("ещё", true, &[], 5), "?");
    }

    #[test]
    fn a_text_keeps_its_words() {
        for text in ["напечатай я снова приду", "найди ещё один дом", "поручи клоду ещё раз собрать уровень"] {
            assert_eq!(next(text, true, &["volume_down"], 5), "new", "{}", text);
        }
        assert_eq!(next("ещё напечатай я тоже приду", true, &["volume_down"], 5), "=напечатай я тоже приду");
    }

    #[test]
    fn nothing_is_closed_by_a_talk() {
        for text in ["ещё", "ещё раз", "и эту", "ещё одну вкладку"] {
            assert_eq!(next(text, false, &["volume_up", "tab_close"], 5), "?", "{}", text);
        }
        assert_eq!(next("закрой ещё", false, &["tab_close"], 5), "tab_close");
    }

    #[test]
    fn his_own_voice_and_keys() {
        assert_eq!(next("ещё тише", true, &["volume_down", "jarvis_quieter"], 5), "jarvis_quieter");
        let list = packs();
        let get = |id| commands::get_command_by_id(&list, id).unwrap().1;
        assert!(get("jarvis_quieter").repeats() && get("jarvis_quieter").cmd_type == "voice");

        let done = [Action { id: "key_press".into(), number: None, keys: Some("альт таб".into()), at: 100 }];
        let Next::Repeat(found) = resolve("ещё раз", true, &done, 101, &list) else { panic!() };
        assert!(matches!(found.slots.get("text"), Some(SlotValue::Text(keys)) if keys == "альт таб"));
    }

    #[test]
    fn forgets_in_time() {
        assert_eq!(next("ещё", true, &["volume_down"], FRESH - 1), "volume_down");
        assert_eq!(next("ещё", true, &["volume_down"], FRESH + 1), "?");
        assert_eq!(next("закрой ещё", true, &["tab_close"], FRESH_CLOSING - 1), "tab_close");
        assert_eq!(next("закрой ещё", true, &["tab_close"], FRESH_CLOSING + 1), "?");
        // not called by name
        assert_eq!(next("ещё", false, &["volume_down"], FRESH_UNCALLED - 1), "volume_down");
        assert_eq!(next("ещё", false, &["volume_down"], FRESH_UNCALLED + 1), "?");
    }

    #[test]
    fn other_words_are_not_a_continuation() {
        for text in ["открой браузер", "тише", "закрой эту вкладку", "не закрывай ещё", "и сделай тише"] {
            assert_eq!(next(text, true, &["volume_down", "tab_close"], 5), "new", "{}", text);
        }
    }

    #[test]
    fn survives_a_restart() {
        let file = std::env::temp_dir().join(format!("jarvis-context-{}.json", std::process::id()));
        let old = Action { id: "a".into(), number: None, keys: None, at: 10 };
        let new = Action { id: "volume_down_by".into(), number: Some(20.0), keys: Some("альт таб".into()), at: 1000 };
        let future = Action { id: "b".into(), number: None, keys: None, at: 5000 };
        save(&file, &[old, new.clone(), future]).unwrap();
        assert_eq!(load(&file, 1010), [new]);
        std::fs::write(&file, "{broken").unwrap();
        assert!(load(&file, 1010).is_empty());
        std::fs::remove_file(&file).unwrap();
        assert!(load(&file, 1010).is_empty());
    }
}
