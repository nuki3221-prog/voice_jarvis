use jarvis_core::{commands::{self, JCommandsList}, i18n};
use once_cell::sync::Lazy;
use serde::Serialize;

static COMMANDS: Lazy<Vec<JCommandsList>> = Lazy::new(|| {
    commands::parse_commands().unwrap_or_default()
});

#[tauri::command]
pub fn get_commands_count() -> usize {
    COMMANDS
        .iter()
        .map(|list| list.commands.len())
        .sum()
}

#[derive(Serialize)]
pub struct CommandGroup {
    title: String,
    commands: Vec<CommandItem>,
}

#[derive(Serialize)]
pub struct CommandItem {
    id: String,
    description: String,
    phrases: Vec<String>,
    // false: something has to be said, "громкость тридцать"
    can_run: bool,
    // shutdown and the like: the button asks again
    dangerous: bool,
}

// what the assistant can do, in the current language
#[tauri::command]
pub fn get_command_groups() -> Vec<CommandGroup> {
    let lang = i18n::get_language();

    let mut groups: Vec<CommandGroup> = COMMANDS.iter()
        .map(|pack| CommandGroup {
            title: pack.display_title(&lang),
            commands: pack.commands.iter()
                .map(|cmd| CommandItem {
                    id: cmd.id.clone(),
                    description: cmd.description.clone(),
                    phrases: cmd.get_phrases(&lang).to_vec(),
                    can_run: !cmd.get_phrases(&lang).iter().all(|p| p.contains('{')),
                    dangerous: cmd.exact,
                })
                .collect(),
        })
        .collect();
    // the biggest first, one-command packs at the end
    groups.sort_by_key(|g| std::cmp::Reverse(g.commands.len()));
    groups
}
