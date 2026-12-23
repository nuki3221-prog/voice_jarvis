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
            for (lang, phrases) in &cmd.phrases {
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
    let matched = |text| super::fetch_command(text, &packs).map(|(_, cmd)| cmd.id.clone());

    assert_eq!(matched("выключи компьютер").as_deref(), Some("pc_shutdown"));
    assert_ne!(matched("включи компьютер").as_deref(), Some("pc_shutdown"));
}
