// checks the command packs shipped in resources/commands

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;

use super::{ahk, JCommandsList};

fn load_packs() -> Vec<JCommandsList> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../resources/commands");

    fs::read_dir(root).unwrap().flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| {
            let file = e.path().join("command.toml");
            let content = fs::read_to_string(&file)
                .unwrap_or_else(|err| panic!("{}: {}", file.display(), err));
            let mut pack: JCommandsList = toml::from_str(&content)
                .unwrap_or_else(|err| panic!("{}: {}", file.display(), err));
            pack.path = e.path();
            pack
        })
        .collect()
}

#[test]
fn shipped_commands_are_runnable() {
    let mut ids = HashSet::new();

    for pack in load_packs() {
        for cmd in &pack.commands {
            assert!(ids.insert(cmd.id.clone()), "duplicate id: {}", cmd.id);
            assert!(!cmd.phrases.is_empty(), "{}: no phrases", cmd.id);

            match cmd.cmd_type.as_str() {
                "ahk" => assert!(
                    ahk::resolve_target(&pack.path, &cmd.exe_path).is_some(),
                    "{}: script not found: {}", cmd.id, cmd.exe_path
                ),
                "lua" => {
                    assert!(pack.path.join(&cmd.script).is_file(), "{}: no script", cmd.id);
                    assert!(cmd.timeout > 0, "{}: zero timeout", cmd.id);
                }
                "cli" => assert!(!cmd.cli_cmd.is_empty(), "{}: no cli_cmd", cmd.id),
                "voice" | "terminate" | "stop_chaining" => {}
                other => panic!("{}: unknown type {}", cmd.id, other),
            }
        }
    }
}

// the same phrase in two commands makes the choice between them random
#[test]
fn phrases_are_unique() {
    let mut seen: HashMap<(String, String), String> = HashMap::new();

    for pack in load_packs() {
        for cmd in &pack.commands {
            for (lang, phrases) in cmd.phrases.iter().chain(&cmd.heard) {
                for phrase in phrases {
                    let key = (lang.clone(), phrase.to_lowercase());
                    if let Some(other) = seen.insert(key, cmd.id.clone()) {
                        panic!("'{}' is used by both {} and {}", phrase, other, cmd.id);
                    }
                }
            }
        }
    }
}

#[test]
fn opposite_action_never_matches() {
    let _ = crate::i18n::init("ru");
    let packs = load_packs();
    let matched = |text| super::matcher::find(text, &packs).map(|found| found.cmd.id.clone());

    assert_eq!(matched("выключи компьютер").as_deref(), Some("pc_shutdown"));
    assert_ne!(matched("включи компьютер").as_deref(), Some("pc_shutdown"));
}

#[test]
fn natural_phrases() {
    let _ = crate::i18n::init("ru");
    let packs = load_packs();
    let matched = |text| super::matcher::find(text, &packs)
        .map(|f| (f.cmd.id.clone(), super::fill_args(&f.cmd.exe_args, Some(&f.slots)).unwrap()));
    let id = |text| matched(text).map(|(id, _)| id).unwrap_or_default();
    let args = |text| matched(text).map(|(_, args)| args).unwrap_or_default();

    assert_eq!(id("ну открой пожалуйста браузер"), "browser_open");
    assert_eq!(id("ой забыл открой браузер"), "browser_open");
    // how the small model hears "discord"
    assert_eq!(id("открой дискомфорт"), "discord_open");
    assert_eq!(id("закрой дискомфорт"), "discord_close");

    assert_eq!(args("громкость тридцать пять"), ["35"]);
    assert_eq!(args("открой третью вкладку"), ["^3"]);
    assert_eq!(args("напомни через пять минут выключить чайник"), ["5", "min", "выключить чайник"]);
    assert_eq!(args("выключи компьютер через два часа"), ["shutdown", "2", "3600"]);
    assert_eq!(args("найди в гугле рецепт борща и щей")[1], "рецепт борща и щей");

    // nothing of this is a command
    for text in [
        "открой", "выключи", "выключи чайник", "закрой окно на кухне", "не открывай браузер",
        "перезагрузи роутер", "чего вы пытаетесь добиться сэр", "сегодня хорошая погода и я пойду гулять",
        "громкость много",
    ] {
        assert_eq!(id(text), "", "{}", text);
    }
}

#[test]
fn stops_listening() {
    let _ = crate::i18n::init("ru");
    let packs = load_packs();
    let id = |text| super::matcher::find(text, &packs).map(|f| f.cmd.id.clone()).unwrap_or_default();

    for text in ["не слушай", "слушай", "не слухи", "джарвис не слушай", "не слушай меня пожалуйста", "ну хватит", "тихо", "тихо молчи"] {
        assert_eq!(id(text), "stop_listening", "{}", text);
    }
    for (text, expected) in [
        ("слушай открой браузер", "browser_open"), ("тише", "volume_down"), ("погода", "weather"),
        ("хватит играть", "steam_game_mode_close"), ("отмени действие", "edit_undo"), ("останови музыку", "media_stop"),
        ("на сегодня хватит", "jarvis_terminate"), ("не открывай браузер", ""),
    ] {
        assert_eq!(id(text), expected, "{}", text);
    }
}

#[test]
fn several_commands_in_one_phrase() {
    let _ = crate::i18n::init("ru");
    let packs = load_packs();
    let ids = |text| super::matcher::split(text, &packs).unwrap_or_default().into_iter()
        .map(|(_, f)| f.cmd.id.clone()).collect::<Vec<_>>();

    assert_eq!(ids("сверни все окна и сделай тише"), ["windows_minimize_all", "volume_down"]);
    assert!(ids("сверни все окна и свари кофе").is_empty());
    assert!(ids("открой браузер").is_empty());
}

#[test]
fn hardware_checks() {
    let _ = crate::i18n::init("ru");
    let packs = load_packs();
    let id = |text| super::matcher::find(text, &packs).map(|f| f.cmd.id.clone()).unwrap_or_default();

    for (text, expected) in [
        ("проверь компьютер", "check_computer"), ("дай мне полный отчёт", "check_report"), ("есть ли проблемы", "check_problems"),
        ("проверь память", "check_memory"), ("проверь процессор", "check_cpu"), ("проверь видеокарту", "check_gpu"),
        ("есть ли перегрев", "check_heat"), ("состояние железа", "check_hardware"), ("проверь вентиляторы", "check_fans"),
        ("проверь диски", "check_disks"), ("проверь почту", "mail_open"), ("проверка связи", "jarvis_hello"),
        ("погода", "weather"), ("покажи место на диске", "storage_settings"), ("выключи компьютер", "pc_shutdown"),
    ] {
        assert_eq!(id(text), expected, "{}", text);
    }
}

// prints the command for every line of the file: MATCH_FILE=... cargo test -- --ignored match_file
#[test]
#[ignore]
fn match_file() {
    let _ = crate::i18n::init("ru");
    let packs = load_packs();
    for line in fs::read_to_string(std::env::var("MATCH_FILE").unwrap()).unwrap().lines() {
        let found = super::matcher::split(line, &packs)
            .or_else(|| super::matcher::find(line, &packs).map(|f| vec![(line.to_string(), f)]))
            .unwrap_or_default();
        let ids: Vec<String> = found.iter().map(|(_, f)| format!("{} {:?}", f.cmd.id, f.slots.values().collect::<Vec<_>>())).collect();
        println!("@{}\t{}", line, ids.join(" + "));
    }
}

#[test]
fn latin_names() {
    let _ = crate::i18n::init("ru");
    let packs = load_packs();
    for (text, expected, slot) in [
        ("открой chatgpt", "chatgpt_open", ""), ("закрой chat gpt", "chatgpt_close", ""), ("открой чат gpt", "chatgpt_open", ""),
        ("открой discord", "discord_open", ""), ("открой настройки bluetooth", "bluetooth_settings", ""), ("запусти da vinci", "davinci_open", ""),
        ("найди на youtube обзор photoshop", "search_youtube", "обзор photoshop"),
    ] {
        let found = super::matcher::find_sure(text, &packs).unwrap_or_else(|| panic!("{}", text));
        assert_eq!(found.cmd.id, expected, "{}", text);
        if !slot.is_empty() {
            assert!(format!("{:?}", found.slots).contains(slot), "{:?}", found.slots);
        }
    }
}

// recognizes the wav files (16 kHz, mono) of a folder with the speech model from resources/models:
// WAV_DIR=... cargo test --release -- --ignored --nocapture listen_to_files
#[test]
#[ignore]
fn listen_to_files() {
    use crate::stt::gigaam;
    let _ = crate::i18n::init("ru");
    let packs = load_packs();
    gigaam::load(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..").join(crate::config::SPEECH_MODEL_PATH)).unwrap();
    let sounds = super::by_sound::Sounds::new(&packs);
    let mut files: Vec<_> = fs::read_dir(std::env::var("WAV_DIR").unwrap()).unwrap().flatten()
        .map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "wav")).collect();
    files.sort();
    for file in files {
        let samples: Vec<i16> = hound::WavReader::open(&file).unwrap().into_samples().map(|s| s.unwrap()).collect();
        let start = std::time::Instant::now();
        let sound = gigaam::listen(&samples).unwrap();
        let listened = start.elapsed().as_millis();
        let sure = super::matcher::find_sure(&sound.text, &packs);
        let how = if sure.is_some() { "text" } else { "sound" };
        let found = sure.or_else(|| sounds.find(&sound, true, &packs));
        println!("@{}\t{}\t{}\t{}\t{}+{} ms", file.file_name().unwrap().to_string_lossy(), sound.text,
            found.map(|f| f.cmd.id.clone()).unwrap_or_default(), how, listened, start.elapsed().as_millis() - listened);
    }
}
