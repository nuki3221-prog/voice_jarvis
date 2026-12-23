// Telegram remote control. Works only for the linked owner, in a private chat.
// The bot does not know how commands are executed, the assistant gives it a Host.

#[macro_use]
extern crate log;

mod api;
mod bot;
mod config;
mod panel;
mod pc;
#[cfg(test)]
mod tests;

use std::sync::Arc;
use std::time::Duration;

use tokio::sync::watch;

pub use config::{Config, PanelState, State, Status, Store};

#[derive(Clone, Debug, PartialEq)]
pub struct CommandInfo {
    pub id: String,
    pub title: String,
    // command pack (folder name)
    pub group: String,
}

// what the bot needs from the assistant. Methods may block
pub trait Host: Send + Sync + 'static {
    fn is_russian(&self) -> bool;
    // commands that make sense from the phone
    fn commands(&self) -> Vec<CommandInfo>;
    // the same search as for a voice command
    fn find(&self, text: &str) -> Option<CommandInfo>;
    fn run(&self, id: &str, text: Option<&str>) -> Result<(), String>;
    fn shutdown(&self, seconds: u32) -> Result<(), String>;
    // at once
    fn restart(&self) -> Result<(), String>;
    // false - there was nothing to cancel
    fn cancel_shutdown(&self) -> bool;
}

// these ask for confirmation first, no matter how they were called
const CMD_SLEEP: &str = "pc_sleep";
const CMD_SHUTDOWN: &str = "pc_shutdown";
const CMD_CANCEL: &str = "pc_shutdown_cancel";

// power has its own buttons with a confirmation
fn listed_commands(host: &dyn Host) -> Vec<CommandInfo> {
    host.commands().into_iter()
        .filter(|c| ![CMD_SLEEP, CMD_SHUTDOWN, CMD_CANCEL].contains(&c.id.as_str()))
        .collect()
}

fn group_title(group: &str, russian: bool) -> String {
    let (en, ru) = match group {
        "browser" => ("🌐 Browser", "🌐 Браузер"),
        "calculator" => ("🧮 Calculator", "🧮 Калькулятор"),
        "jarvis" => ("🤖 Jarvis", "🤖 Джарвис"),
        "media" => ("🎵 Media", "🎵 Музыка"),
        "power" => ("⏻ Power", "⏻ Питание"),
        "steam" => ("🎮 Steam", "🎮 Steam"),
        "volume" => ("🔊 Volume", "🔊 Звук"),
        "windows" => ("🖥 Windows", "🖥 Windows"),
        other => return other.to_string(),
    };
    if russian { ru } else { en }.to_string()
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

// how often the settings are checked for changes made in the GUI
const CONFIG_CHECK: Duration = Duration::from_secs(3);

// runs forever: starts the bot when it is enabled and restarts it when settings change
pub async fn run(store: Store, host: Arc<dyn Host>) {
    run_at(api::TELEGRAM_URL, store, host).await
}

async fn run_at(url: &str, store: Store, host: Arc<dyn Host>) {
    loop {
        let config = store.load();

        if config.enabled && !config.bot_token.is_empty() {
            let changed = async {
                loop {
                    tokio::time::sleep(CONFIG_CHECK).await;
                    if needs_restart(&config, &store.load()) {
                        break;
                    }
                }
            };

            // public address of the panel, empty while there is none
            let (address, _) = watch::channel(String::new());

            tokio::select! {
                _ = panel::serve(url, &config, &store, host.clone(), &address) => {}
                _ = bot::serve(url, &config.bot_token, &store, host.clone(), address.subscribe()) => {
                    store.set_panel(PanelState::Off);
                    // the token is wrong: wait until it is replaced
                    while !needs_restart(&config, &store.load()) {
                        tokio::time::sleep(CONFIG_CHECK).await;
                    }
                }
                _ = changed => info!("Telegram: settings changed"),
            }
        } else {
            store.set_status(State::Off, "");
            store.set_panel(PanelState::Off);
            tokio::time::sleep(CONFIG_CHECK).await;
        }
    }
}

fn needs_restart(old: &Config, new: &Config) -> bool {
    let bot = |c: &Config| (c.enabled, c.bot_token.clone());
    let panel = |c: &Config| (c.panel_enabled, c.panel_url.clone(), c.panel_port);
    bot(old) != bot(new) || panel(old) != panel(new)
}
