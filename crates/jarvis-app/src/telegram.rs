// Connects the Telegram bot to the assistant: the phone runs the same commands as the voice

use std::process::Command;
use std::sync::Arc;

use jarvis_core::{commands::{self, matcher, JCommand, JCommandsList}, i18n, APP_CONFIG_DIR, COMMANDS_LIST};
use jarvis_telegram::{CommandInfo, Host, Store};

pub fn start(rt: &tokio::runtime::Runtime) {
    let store = Store::new(APP_CONFIG_DIR.get().unwrap().clone());
    let host = Arc::new(Assistant { rt: rt.handle().clone() });
    rt.spawn(jarvis_telegram::run(store, host));
}

struct Assistant {
    rt: tokio::runtime::Handle,
}

// voice replies are useless on the phone, and after "terminate" there is no way back
pub fn runs_remotely(cmd: &JCommand) -> bool {
    matches!(cmd.cmd_type.as_str(), "ahk" | "cli" | "lua")
}

// the name of a command for a person
pub fn describe(cmd: &JCommand) -> String {
    let phrases = cmd.get_phrases(&i18n::get_language());
    phrases.first().map(|p| capitalize(p)).unwrap_or_else(|| cmd.id.clone())
}

fn command_info(pack: &JCommandsList, cmd: &JCommand) -> CommandInfo {
    let group = pack.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let group_title = pack.display_title(&i18n::get_language());

    CommandInfo { id: cmd.id.clone(), title: describe(cmd), group, group_title }
}

fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

impl Host for Assistant {
    fn is_russian(&self) -> bool {
        i18n::get_language() != "en"
    }

    // Lua commands answer on the PC screen and some commands need a number or a text,
    // so these have no buttons and run by words only
    fn commands(&self) -> Vec<CommandInfo> {
        COMMANDS_LIST.get().into_iter().flatten()
            .flat_map(|pack| pack.commands.iter().map(move |cmd| (pack, cmd)))
            .filter(|(_, cmd)| runs_remotely(cmd) && cmd.cmd_type != "lua" && !cmd.needs_words())
            .map(|(pack, cmd)| command_info(pack, cmd))
            .collect()
    }

    fn find(&self, text: &str) -> Option<CommandInfo> {
        let list = COMMANDS_LIST.get()?;
        let found = crate::app::find_command(text, None, list, &self.rt)?;
        let pack = list.iter().find(|pack| pack.path == *found.path)?;
        runs_remotely(found.cmd).then(|| command_info(pack, found.cmd))
    }

    fn run(&self, id: &str, text: Option<&str>) -> Result<(), String> {
        let (path, cmd) = COMMANDS_LIST.get()
            .and_then(|list| commands::get_command_by_id(list, id))
            .filter(|(_, cmd)| runs_remotely(cmd))
            .ok_or_else(|| format!("Command not found: {}", id))?;

        let slots = text.map(|text| matcher::slots(text, cmd));

        commands::execute_command(path, cmd, text, slots.as_ref()).map(|_| ())
    }

    fn shutdown(&self, seconds: u32) -> Result<(), String> {
        // Windows refuses a new timer while another one is running
        self.cancel_shutdown();
        // /f: do not wait for programs that ask to save something
        shutdown_exe(&["/s", "/f", "/t", &seconds.to_string()])
    }

    fn restart(&self) -> Result<(), String> {
        self.cancel_shutdown();
        shutdown_exe(&["/r", "/f", "/t", "0"])
    }

    fn cancel_shutdown(&self) -> bool {
        shutdown_exe(&["/a"]).is_ok()
    }
}

fn shutdown_exe(args: &[&str]) -> Result<(), String> {
    if !cfg!(target_os = "windows") {
        return Err("Works only on Windows".into());
    }

    let mut command = Command::new("shutdown.exe");
    command.args(args);

    // no console window
    #[cfg(target_os = "windows")]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);

    let status = command.status().map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("shutdown.exe: {}", status))
    }
}
