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
        ("слушай открой браузер", "browser_open"), ("тише", "volume_down"), ("говори тише", "jarvis_quieter"), ("как успехи", "talk_plan"), ("сколько время", "show_time"),
        ("какой сегодня день недели", "show_date"), ("сколько осталось на таймере", "timer_left"), ("спокойной ночи", "talk_night"), ("погода", "weather"),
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
        ("проверь диски", "check_disks"), ("проверь почту", "mail_open"), ("проверка связи", "talk_here"),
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
        ("найди в ютуб видео со смешными котиками", "search_youtube", "\"видео со смешными котиками"), ("найди в ютубе видео с котиками", "search_youtube", "\"видео с котиками"),
        ("окрой в ютуб видео с котиками", "search_youtube", "\"видео с котиками"), ("в ютубе видео с котиками", "search_youtube", "\"видео с котиками"),
        ("найди видео с котиками на ютубе", "search_youtube", "\"видео с котиками"), ("включи клип на youtube", "search_youtube", "\"клип"),
        ("найди рецепт борща", "search_google", "\"рецепт борща"), ("найди на карте вроцлав", "search_maps", "\"вроцлав"),
        ("найди на карте", "maps_open", ""), ("найди на картах жабку", "search_maps", "\"жабку"), ("найди жабку на картах", "search_maps", "\"жабку"),
        ("найди ближайшую аптеку", "search_maps", "\"аптеку"), ("нажми левой кнопкой мыши", "mouse_click", ""),
        ("напомни через полчаса выключить плиту", "remind_half_hour", "\"выключить плиту"), ("открой ютуб", "youtube_open", ""),
        ("включи микрофон", "mic_on", ""), ("выключи микрофон", "mic_off", ""), ("ч говорю отключи микрофон", "mic_off", ""),
        ("выключи монитор", "monitor_off", ""), ("открой диктофон", "recorder_open", ""),
    ] {
        let found = super::matcher::find_sure(text, &packs).unwrap_or_else(|| panic!("{}", text));
        assert_eq!(found.cmd.id, expected, "{}", text);
        if !slot.is_empty() {
            assert!(format!("{:?}", found.slots).contains(slot), "{:?}", found.slots);
        }
    }
}

#[test]
fn values_from_the_model() {
    let list = load_packs();
    let slots = |id: &str, value: &str| {
        let (_, cmd) = super::get_command_by_id(&list, id).unwrap();
        super::matcher::slots_from(value, cmd).map(|s| format!("{:?} {:?}", s.get("number"), s.get("text")))
    };
    assert_eq!(slots("search_maps", "жабка").unwrap(), "None Some(Text(\"жабка\"))");
    assert_eq!(slots("timer_minutes", "двадцать пять минут").unwrap(), "Some(Number(25.0)) None");
    assert_eq!(slots("remind_minutes", "30 выключить плиту").unwrap(), "Some(Number(30.0)) Some(Text(\"выключить плиту\"))");
    assert_eq!(slots("volume_level", "много"), None);
    assert_eq!(slots("remind_hours", "2 часа"), None);
    assert_eq!(slots("youtube_open", "").unwrap(), "None None");
}

#[test]
fn three_outputs() {
    let _ = crate::i18n::init("ru");
    let packs = load_packs();
    let id = |text| super::matcher::find(text, &packs).map(|f| f.cmd.id.clone()).unwrap_or_default();

    for (text, wanted) in [
        ("переключи на наушники", "sound_headphones"), ("звук в наушники", "sound_headphones"),
        ("переключи на колонки", "sound_speakers"), ("переключи на большие колонки", "sound_speakers"), ("включи большие динамики", "sound_speakers"),
        ("переключи на маленькие колонки", "sound_small"), ("переключи звук на маленькие колонки пожалуйста", "sound_small"), ("включи маленькие динамики", "sound_small"),
    ] {
        assert_eq!(id(text), wanted, "{}", text);
    }
}

#[test]
fn time_in_words() {
    use super::matcher::minutes;
    for (text, plain) in [
        ("поставь таймер на полтора часа", "поставь таймер на 90 минут"),
        ("таймер на час тридцать", "таймер на 90 минут"),
        ("таймер на час и пятнадцать минут", "таймер на 75 минут"),
        ("засеки четверть часа", "засеки 15 минут"),
        ("напомни через два с половиной часа выключить плиту", "напомни через 150 минут выключить плиту"),
        ("напомни через два часа двадцать пять минут позвонить", "напомни через 145 минут позвонить"),
        // nothing to change
        ("таймер на полчаса", "таймер на полчаса"), ("таймер на два часа", "таймер на два часа"), ("полтора часа едем", "полтора часа едем"),
        ("напомни через час пять раз отжаться", "напомни через час пять раз отжаться"),
    ] {
        assert_eq!(minutes(text), plain);
    }

    let _ = crate::i18n::init("ru");
    let packs = load_packs();
    for text in ["напечатай приеду через полтора часа", "найди что делать через полтора часа"] {
        assert_eq!(super::matcher::plain_time(text, &packs), text);
    }
    assert_eq!(super::matcher::plain_time("напомни через полтора часа позвонить", &packs), "напомни через 90 минут позвонить");
}

#[test]
fn old_and_new_commands() {
    let _ = crate::i18n::init("ru");
    let packs = load_packs();
    let id = |text| super::matcher::find(&super::matcher::plain_time(text, &packs), &packs).map(|f| f.cmd.id.clone()).unwrap_or_default();

    for (text, wanted) in [
        ("сделай тише", "volume_down"), ("закрой вкладку", "tab_close"), ("закрой страницу", "tab_close"), ("открой гудини", "houdini_open"), ("открой майю", "maya_open"),
        ("выключи компьютер", "pc_shutdown"), ("поставь таймер на полтора часа", "timer_minutes"), ("нажми энтер", "key_enter"), ("нажми контрол шифт эс", "key_press"), ("нажми на пробел", "key_press"), ("нажми эф пять", "key_press"), ("нажми паузу", ""),
        ("напиши код четыре пять два один", "type_text"),
        ("открой анриал", "unreal_open"), ("клод собери уровень в анриале", "claude_task"), ("поручи клоду починить скрипт", "claude_task"), ("открой клод", "claude_open"),
        ("собери уровень с лесом и рекой", "claude_task"), ("напиши мне программу которая сортирует фотки", "claude_task"), ("напиши привет как дела", "type_text"),
        ("нарисуй кота в космосе", "gemini_task"), ("сгенерируй картинку с замком на горе", "gemini_task"), ("джемини нарисуй дракона", "gemini_task"), ("открой джемини", "gemini_open"), ("открой картинки", "pictures_open"),
        ("напиши сценарий для ролика про робота", "chatgpt_task"), ("чат гпт придумай название", "chatgpt_task"), ("спроси у гпт почему небо синее", "chatgpt_task"), ("открой чат гпт", "chatgpt_open"), ("закрой чат гпт", "chatgpt_close"), ("напиши скрипт для блендера", "claude_task"),
        ("открой свое приложение", "jarvis_window"), ("открой своё приложение", "jarvis_window"), ("покажи свое окно", "jarvis_window"), ("открой свою папку", "jarvis_folder"),
        ("открой настройки", "settings_open"), ("закрой приложение", "window_close"), ("акрой приложение", "window_close"), ("приложение", ""), ("окно", ""), ("вкладку", ""), ("текущее окно", ""),
        ("яркость пятьдесят", "brightness_level"), ("закрой браузер", "browser_close"), ("какая погода", "weather"),
    ] {
        assert_eq!(id(text), wanted, "{}", text);
    }
}

#[test]
fn a_script_tells_how_it_went() {
    let run = |code: &str| super::finished(std::process::Command::new(if cfg!(windows) { "cmd" } else { "sh" })
        .args([if cfg!(windows) { "/C" } else { "-c" }, code]).spawn().unwrap());
    assert!(run("exit 0").is_ok());
    assert!(run("exit 2").is_err());
}

// the same words in two places
#[test]
fn keys_are_the_same_as_in_the_script() {
    let script = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../resources/commands/keyboard/ahk/Press.ahk")).unwrap();
    for map in ["mods := {", "keys := {", "letters := {"] {
        let line = script.lines().find(|l| l.starts_with(map)).unwrap();
        for pair in line[map.len()..].split("\", ").filter_map(|p| p.split("\": \"").next()) {
            let word = pair.trim_matches('"');
            assert!(super::matcher::KEYS.contains(&word), "{}", word);
        }
    }
}
