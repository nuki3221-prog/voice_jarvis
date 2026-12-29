// Understands what was meant when the words did not make a command: "открой искусственный интеллект".
// A small language model chooses one command from the list, it cannot answer anything else.
// It works in llama-server, a separate process on this computer, and never goes to the internet.
//
// JARVIS_BRAIN: the path of the model. The file may appear later, while the main program downloads it

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use jarvis_core::{commands::{self, matcher::{self, Found}, names, JCommand, JCommandsList, SlotValue}, i18n, APP_DIR};
use once_cell::sync::{Lazy, OnceCell};
use parking_lot::Mutex;
use serde_json::{json, Value};

use crate::context;

const SERVER: &str = "llama/llama-server.exe";
// a phrase takes less than a second. An answer later than this is of no use
const PATIENCE: Duration = Duration::from_secs(2);
// the list of commands is read once, at the start
const FIRST_READING: Duration = Duration::from_secs(300);
const NONE: &str = "none";
// tokens: the list of commands takes most of it
const CONTEXT: &str = "16384";
// typing needs the exact words. The microphone is turned on by its own phrase
const NOT_OFFERED: &[&str] = &["type_text", "mic_on", "jarvis_got_it"];

// "once more", offered only when something was done a moment ago
const AGAIN: &str = "again";

// The constant instructions, read at every start. What changes from phrase to phrase never gets into them:
// it stands next to the phrase itself, see `question`
const INSTRUCTIONS: &str = "instructions.ru.txt";
const BUILT_IN: &str = include_str!("../../../resources/commands/instructions.ru.txt");

fn instructions() -> String {
    let file = APP_DIR.join(jarvis_core::config::COMMANDS_PATH).join(INSTRUCTIONS);
    std::fs::read_to_string(&file).ok().map(|text| text.trim_start_matches('\u{feff}').replace("\r\n", "\n"))
        .filter(|text| !text.trim().is_empty())
        .unwrap_or_else(|| {
            warn!("No {}, the built-in instructions are used", file.display());
            BUILT_IN.to_string()
        })
}

// the changing part: the context, if there is one, and the phrase
fn question(text: &str, context: Option<&str>) -> String {
    match context {
        Some(done) => format!("Недавно выполнено: {}\nФраза: {}", done, text),
        None => format!("Фраза: {}", text),
    }
}

struct Brain {
    client: reqwest::blocking::Client,
    url: String,
    key: String,
    // around the phrase
    prompt: (String, String),
    grammar: String,
    // the same with "again"
    grammar_again: String,
}

#[derive(Clone, Debug)]
struct Guess {
    id: String,
    value: String,
    sure: f64,
}

static BRAIN: OnceCell<Brain> = OnceCell::new();
// the same phrase is asked about twice: is it a command, and which one
// a failure is remembered for the same utterance only, said again it is asked again
const FAILED_FOR: Duration = Duration::from_secs(3);
static LAST: Lazy<Mutex<Option<(String, Option<Guess>, Instant)>>> = Lazy::new(|| Mutex::new(None));

// starts in the background, until it is ready the commands are found only by their words
pub fn start(list: &'static [JCommandsList]) {
    let Some(model) = std::env::var_os("JARVIS_BRAIN").map(PathBuf::from) else { return };
    std::thread::spawn(move || {
        while !model.is_file() {
            std::thread::sleep(Duration::from_secs(5));
        }
        if let Err(e) = run(&model, list) {
            error!("Understanding by meaning is off: {}", e);
        }
    });
}

pub fn ready() -> bool {
    BRAIN.get().is_some()
}

fn run(model: &Path, list: &[JCommandsList]) -> Result<(), String> {
    let started = Instant::now();
    let port = std::net::TcpListener::bind("127.0.0.1:0").and_then(|l| l.local_addr()).map_err(|e| e.to_string())?.port();
    let key = format!("{:032x}", rand::random::<u128>());
    let mut server = spawn(model, port, &key)?;

    let mut brain = Brain {
        client: reqwest::blocking::Client::builder().no_proxy().build().map_err(|e| e.to_string())?,
        url: format!("http://127.0.0.1:{}", port),
        key,
        prompt: Default::default(),
        grammar: grammar(list, false),
        grammar_again: grammar(list, true),
    };
    loop {
        if let Ok(Some(status)) = server.try_wait() {
            return Err(format!("llama-server stopped: {}", status));
        }
        if brain.client.get(format!("{}/health", brain.url)).timeout(Duration::from_secs(2)).send().is_ok_and(|r| r.status().is_success()) {
            break;
        }
        if started.elapsed() > FIRST_READING {
            let _ = server.kill();
            return Err("llama-server does not answer".into());
        }
        std::thread::sleep(Duration::from_millis(300));
    }

    let made = brain.prepare(list).and_then(|_| brain.read_beginning()).and_then(|_| brain.ask(&question("привет", None), FIRST_READING));
    if let Err(e) = made {
        let _ = server.kill();
        return Err(e);
    }
    info!("Understanding by meaning is ready in {} s", started.elapsed().as_secs());
    let _ = BRAIN.set(brain);

    let status = server.wait().map_err(|e| e.to_string())?;
    Err(format!("llama-server stopped: {}", status))
}

fn spawn(model: &Path, port: u16, key: &str) -> Result<Child, String> {
    let program = APP_DIR.join(SERVER);
    // the slow cores and the second threads only get in the way
    let threads = std::thread::available_parallelism().map_or(4, |n| (n.get() / 2).clamp(2, 8));
    // reading the phrase gains from more of them
    let reading = std::thread::available_parallelism().map_or(4, |n| (n.get() / 2).clamp(2, 16));
    let mut command: Command = commands::console(&program.to_string_lossy());
    command.arg("-m").arg(model)
        .args(["--host", "127.0.0.1", "--port", &port.to_string(), "-c", CONTEXT, "-np", "1", "--jinja"])
        // no copies of old talks in memory: there is one talk, and its beginning never changes
        .args(["-cram", "0", "-ub", "256"])
        // the video card is left to games and renders
        .args(["--device", "none", "-ngl", "0", "-t", &threads.to_string(), "-tb", &reading.to_string()])
        // it works for a second at a time, and a render must not turn this second into three
        .args(["--prio", "2"])
        .env("LLAMA_API_KEY", key)
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let child = command.spawn().map_err(|e| format!("{}: {}", program.display(), e))?;
    end_together(&child);
    Ok(child)
}

// however this process ends, Windows closes the server too
#[cfg(windows)]
fn end_together(child: &Child) {
    use std::os::windows::io::AsRawHandle;
    use winapi::um::{jobapi2::{AssignProcessToJobObject, CreateJobObjectW, SetInformationJobObject},
                     winnt::{JobObjectExtendedLimitInformation, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE}};
    unsafe {
        // the handle is never closed: Windows does it when the process ends
        let job = CreateJobObjectW(std::ptr::null_mut(), std::ptr::null());
        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let size = std::mem::size_of_val(&limits) as u32;
        let ok = SetInformationJobObject(job, JobObjectExtendedLimitInformation, &mut limits as *mut _ as *mut _, size) != 0
            && AssignProcessToJobObject(job, child.as_raw_handle() as *mut _) != 0;
        if !ok {
            warn!("llama-server may outlive the assistant");
        }
    }
}

#[cfg(not(windows))]
fn end_together(_: &Child) {}

fn offered(list: &[JCommandsList]) -> impl Iterator<Item = &JCommand> {
    // a description is a warning: the command needs something that may be missing
    list.iter().flat_map(|pack| &pack.commands)
        .filter(|cmd| !NOT_OFFERED.contains(&cmd.id.as_str()) && cmd.description.is_empty() && !cmd.get_phrases("ru").is_empty())
}

fn describe(cmd: &JCommand) -> String {
    let phrases = cmd.get_phrases("ru").iter().take(3).cloned().collect::<Vec<_>>().join("; ");
    match cmd.means.get("ru") {
        Some(means) => format!("{}: {} ({})", cmd.id, phrases, means),
        None => format!("{}: {}", cmd.id, phrases),
    }
}

fn grammar(list: &[JCommandsList], again: bool) -> String {
    let ids = |with_value: bool| offered(list).filter(|cmd| cmd.needs_words() == with_value)
        .map(|cmd| format!("\"{}\"", cmd.id)).collect::<Vec<_>>().join(" | ");
    let again = if again { format!(" | \"{}\"", AGAIN) } else { String::new() };
    format!("root ::= id | slot \" \" text\nid ::= {} | \"{}\"{}\nslot ::= {}\ntext ::= [^\\n]{{1,80}}", ids(false), NONE, again, ids(true))
}

impl Brain {
    fn post(&self, path: &str, body: &Value, patience: Duration) -> Result<Value, String> {
        self.client.post(format!("{}{}", self.url, path)).bearer_auth(&self.key).timeout(patience).json(body).send()
            .and_then(|r| r.error_for_status()).and_then(|r| r.json()).map_err(|e| e.to_string())
    }

    fn prepare(&mut self, list: &[JCommandsList]) -> Result<(), String> {
        const HERE: &str = "@@PHRASE@@";
        let system = format!("{}\n{}", instructions().trim_end(), offered(list).map(describe).collect::<Vec<_>>().join("\n"));
        let answer = self.post("/apply-template", &json!({
            "messages": [{ "role": "system", "content": system }, { "role": "user", "content": HERE }],
            "chat_template_kwargs": { "enable_thinking": false },
        }), Duration::from_secs(20))?;
        let (before, after) = answer["prompt"].as_str().and_then(|p| p.split_once(HERE)).ok_or("no prompt")?;
        self.prompt = (before.to_string(), after.to_string());
        Ok(())
    }

    // A hybrid model cannot go back to the middle of what it has read, only to a point it has stopped at.
    // So it stops once at the end of the constant part, otherwise every phrase costs several seconds
    fn read_beginning(&self) -> Result<(), String> {
        self.post("/completion", &json!({ "prompt": self.prompt.0, "n_predict": 0, "cache_prompt": true }), FIRST_READING).map(|_| ())
    }

    fn ask(&self, text: &str, patience: Duration) -> Result<Guess, String> {
        self.ask_with(text, &self.grammar, patience)
    }

    fn ask_with(&self, text: &str, grammar: &str, patience: Duration) -> Result<Guess, String> {
        let answer = self.post("/completion", &json!({
            "prompt": format!("{}{}{}", self.prompt.0, text, self.prompt.1),
            "n_predict": 60, "temperature": 0, "grammar": grammar, "n_probs": 1, "cache_prompt": true,
        }), patience)?;
        parse(&answer).ok_or_else(|| "strange answer".into())
    }
}

fn parse(answer: &Value) -> Option<Guess> {
    let content = answer["content"].as_str()?.trim();
    let (id, value) = content.split_once(' ').unwrap_or((content, ""));
    // how sure it is of the command itself, the value after it does not count
    let (mut length, mut sure) = (0, 0.0);
    for token in answer["completion_probabilities"].as_array()? {
        if length >= id.len() {
            break;
        }
        length += token["token"].as_str()?.len();
        sure += token["logprob"].as_f64()?.min(0.0);
    }
    Some(Guess { id: id.to_string(), value: value.trim().to_string(), sure: sure.exp() })
}

fn guess(text: &str, list: &[JCommandsList]) -> Option<Guess> {
    let brain = BRAIN.get()?;
    let context = context::describe(list);
    let question = question(text, context.as_deref());
    let mut last = LAST.lock();
    if let Some((_, known, _)) = last.as_ref().filter(|(asked, known, when)| *asked == question && (known.is_some() || when.elapsed() < FAILED_FOR)) {
        return known.clone();
    }
    let start = Instant::now();
    let grammar = if context.is_some() { &brain.grammar_again } else { &brain.grammar };
    let found = brain.ask_with(&question, grammar, PATIENCE).map_err(|e| warn!("Meaning of '{}': {}", text, e)).ok();
    if let Some(g) = &found {
        info!("Meaning: '{}' -> {} {} ({:.2}, {} ms)", text, g.id, g.value, g.sure, start.elapsed().as_millis());
    }
    *last = Some((question, found.clone(), Instant::now()));
    found
}

// Which of the open programs is he asked to close? It can answer only with a number from the list
pub fn choose_open(text: &str, programs: &[String]) -> Option<usize> {
    const SURE: f64 = 0.85;
    let brain = BRAIN.get().filter(|_| !programs.is_empty())?;
    // the beginning stays the same, so the long list of commands is not read again
    let list = programs.iter().enumerate().map(|(i, name)| format!("{}. {}", i + 1, name)).collect::<Vec<_>>().join("\n");
    let question = format!("{}\n\nСейчас команду не выбирай. Открыты программы:\n{}\n\nКакую из этих программ хозяин просит закрыть? \
        Он может назвать её по-русски, сокращённо или описать. Ответь её номером. Если он говорит о том, чего в этом списке нет, ответь none.", text, list);
    let numbers = (1..=programs.len()).map(|n| format!("\"{}\"", n)).collect::<Vec<_>>().join(" | ");
    let start = Instant::now();
    let guess = brain.ask_with(&question, &format!("root ::= {} | \"{}\"", numbers, NONE), PATIENCE)
        .map_err(|e| warn!("Which program is '{}': {}", text, e)).ok()?;
    info!("Which program: '{}' -> {} ({:.2}, {} ms)", text, guess.id, guess.sure, start.elapsed().as_millis());
    guess.id.parse::<usize>().ok().filter(|n| guess.sure >= SURE && (1..=programs.len()).contains(n)).map(|n| n - 1)
}

// `addressed`: said to him for sure. Without the name it may be any talk in the room
pub fn find<'a>(text: &str, addressed: bool, list: &'a [JCommandsList]) -> Option<Found<'a>> {
    let guess = guess(text, list)?;
    if guess.id == NONE {
        return None;
    }
    if guess.id == AGAIN {
        return context::last_again(addressed, list).filter(|_| guess.sure >= SURE_AGAIN)
            .map(|found| Found { how: "meaning+context", sure: guess.sure, ..found });
    }
    let (path, cmd) = commands::get_command_by_id(list, &guess.id)?;
    // a wrong answer in a talk does no harm, but he does not join a talk uninvited
    // one without sounds is a question to the main program: the weather, a check of the computer
    let wanted = if cmd.cmd_type == "voice" && !cmd.get_sounds("ru").is_empty() { if addressed { 0.2 } else { return None } } else { enough(text, addressed).max(least(&cmd.id)) };
    if guess.sure < wanted {
        info!("Not sure enough: {} ({:.2} of {:.2})", cmd.id, guess.sure, wanted);
        return None;
    }
    if cmd.exact {
        info!("{} is run only by its own phrase", cmd.id);
        return None;
    }
    if cmd.id == "search_google" && !is_question(text) {
        return None;
    }
    let slots = if crate::app::is_task(&cmd.id) {
        // not a retelling: the task goes on as it was said
        matcher::Slots::from([("text".to_string(), SlotValue::Text(text.to_string()))])
    } else {
        matcher::slots_from(&guess.value, cmd)?
    };
    Some(Found { path, cmd, slots, how: "meaning", sure: guess.sure })
}

const SURE_AGAIN: f64 = 0.8;

// what cannot be undone by the next phrase is not guessed
fn least(id: &str) -> f64 {
    const LOSES: &[&str] = &["trash_empty", "edit_cut", "key_delete", "key_press", "explorer_restart", "key_backspace", "key_enter", "vpn_disconnect"];
    if id.ends_with("_close") || id == "close_by_name" || LOSES.contains(&id) { 0.8 } else if crate::app::is_task(id) { 0.7 } else { 0.0 }
}

fn enough(text: &str, addressed: bool) -> f64 {
    match text.split_whitespace().count() {
        // a long story is hardly a command, and one word is a part of any talk
        13.. => 0.95,
        1 => 0.9,
        _ if addressed => 0.4,
        _ => 0.9,
    }
}

// any words can be looked up, so for a search it must be clear that he was asked to
fn is_question(text: &str) -> bool {
    const ASKED: &[&str] = &["найди", "найти", "поищи", "ищи", "узна", "посмотр", "глянь", "гугл", "загугл", "погугл", "пробей",
        "расскаж", "подскаж", "скажи", "интернет", "инет", "сколько", "почему", "зачем", "купи", "курс"];
    const FIRST: &[&str] = &["кто", "что", "где", "когда", "как", "какой", "какая", "какое", "какие", "чей", "куда", "откуда"];
    let words: Vec<&str> = text.split_whitespace().collect();
    words.iter().any(|w| ASKED.iter().any(|a| w.starts_with(a))) || words.iter().take(2).any(|w| FIRST.contains(w))
}

// "найди {text}" takes everything: "найди видосик с котами" is not for Google
pub fn better_search<'a>(text: &str, list: &'a [JCommandsList]) -> Option<Found<'a>> {
    const NAMED: &[&str] = &["гугл", "интернет", "инет"];
    if text.split_whitespace().any(|w| NAMED.iter().any(|n| w.contains(n))) || guess(text, list)?.sure < 0.9 {
        return None;
    }
    find(text, true, list).filter(|found| found.cmd.id != "search_google" && (found.cmd.id.starts_with("search_") || found.cmd.id.ends_with("_open")))
}

// "jarvis-app --ask file": which command would be found for every line. Nothing is executed
pub fn ask_file(file: &str) -> Result<(), String> {
    i18n::init("ru");
    let list: &'static [JCommandsList] = Vec::leak(commands::parse_commands()?);
    let text = std::fs::read_to_string(file).map_err(|e| e.to_string())?;
    start(list);
    let started = Instant::now();
    while !ready() {
        if started.elapsed() > FIRST_READING {
            return Err("JARVIS_BRAIN is not set or does not start".into());
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    println!("Ready in {} s", started.elapsed().as_secs());
    let rt = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
    for line in text.trim_start_matches('\u{feff}').lines().map(str::trim).filter(|l| !l.is_empty()) {
        // "закрой ведьмака | Blender; The Witcher 3": which of these programs
        if let Some((said, open)) = line.split_once(" | ") {
            let open: Vec<String> = open.split("; ").map(str::to_string).collect();
            let by_words = names::closing(said).map(|c| names::choose(&c.name, &open.iter().map(|n| vec![n.clone()]).collect::<Vec<_>>())).unwrap_or_default();
            let how = if by_words.is_empty() { "meaning" } else { "words" };
            let chosen = by_words.first().copied().or_else(|| choose_open(said, &open));
            println!("{}\t{}\t{}", said, chosen.map_or("-", |i| &open[i]), how);
            continue;
        }
        // "volume_down > давай туда же": what the phrase means after this command
        let line = match line.split_once(" > ") {
            Some((done, said)) => {
                if let Some((_, cmd)) = commands::get_command_by_id(list, done) {
                    context::remember(cmd, &matcher::Slots::new());
                }
                said.to_lowercase()
            }
            None => {
                context::forget();
                line.to_lowercase()
            }
        };
        let start = Instant::now();
        let by_words = crate::app::find_command(&line, None, list, rt.handle()).map(|f| f.cmd.id.clone());
        let found = crate::app::understand(&line, None, true, list, rt.handle());
        let how = if by_words.is_some() && by_words == found.as_ref().map(|f| f.cmd.id.clone()) { "words" } else { "meaning" };
        println!("{}\t{}\t{}\t{:?}\t{} ms", line, found.as_ref().map_or("-", |f| &f.cmd.id), how,
            found.as_ref().map(|f| &f.slots).filter(|s| !s.is_empty()), start.elapsed().as_millis());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answer_of_the_model() {
        let g = parse(&json!({ "content": "search_maps жабка", "completion_probabilities": [
            { "token": "search", "logprob": 0.0 }, { "token": "_maps", "logprob": -0.1 }, { "token": " жаб", "logprob": -5.0 }, { "token": "ка", "logprob": 0.0 }]})).unwrap();
        assert_eq!((g.id.as_str(), g.value.as_str()), ("search_maps", "жабка"));
        assert!((g.sure - 0.905).abs() < 0.01);
    }

    #[test]
    fn context_stays_out_of_the_instructions() {
        assert_eq!(question("тише", None), "Фраза: тише");
        assert_eq!(question("ещё", Some("volume_down")), "Недавно выполнено: volume_down\nФраза: ещё");
        assert!(BUILT_IN.trim_end().ends_with("Команды:"));
        assert!(BUILT_IN.contains(AGAIN) && BUILT_IN.contains(NONE));
    }

    #[test]
    fn closing_is_not_guessed() {
        assert!(least("tab_close") > enough("убери это отсюда", true));
        assert_eq!(least("volume_down"), 0.0);
    }

    #[test]
    fn a_late_answer_is_dropped() {
        // a server that takes the question and never answers
        let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let brain = Brain {
            client: reqwest::blocking::Client::builder().no_proxy().build().unwrap(),
            url: format!("http://{}", silent.local_addr().unwrap()),
            key: String::new(), prompt: Default::default(), grammar: String::new(), grammar_again: String::new(),
        };
        let start = Instant::now();
        assert!(brain.ask("открой браузер", PATIENCE).is_err());
        assert!(start.elapsed() >= Duration::from_millis(1900) && start.elapsed() < Duration::from_millis(2600), "{:?}", start.elapsed());

        // and one that is not there at all
        drop(silent);
        assert!(brain.ask("открой браузер", PATIENCE).is_err());
    }

    #[test]
    fn a_search_has_to_be_asked_for() {
        for text in ["сколько стоит биткоин", "в интернете год выпуска apple watch", "почему небо голубое", "а кто такой тесла", "узнай курс доллара"] {
            assert!(is_question(text), "{}", text);
        }
        for text in ["вода", "квартира роботов", "они поженились в июне", "у него машина сломалась", "привези хлеба"] {
            assert!(!is_question(text), "{}", text);
        }
    }

    #[test]
    fn talk_needs_more_certainty() {
        assert!(enough("открой искусственный интеллект", true) < enough("открой искусственный интеллект", false));
        assert!(enough("вода", true) > 0.8);
    }
}
