// Telegram remote control. Works only for the linked owner, in a private chat.
// The bot does not know how commands are executed, the assistant gives it a Host.

#[macro_use]
extern crate log;

mod api;
mod bot;
mod config;
#[cfg(test)]
mod tests;

use std::sync::Arc;
use std::time::Duration;

pub use config::{Config, State, Status, Store};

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
    // false - there was nothing to cancel
    fn cancel_shutdown(&self) -> bool;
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

            tokio::select! {
                _ = bot::serve(url, &config.bot_token, &store, host.clone()) => {
                    // the token is wrong: wait until it is replaced
                    while !needs_restart(&config, &store.load()) {
                        tokio::time::sleep(CONFIG_CHECK).await;
                    }
                }
                _ = changed => info!("Telegram: settings changed"),
            }
        } else {
            store.set_status(State::Off, "");
            tokio::time::sleep(CONFIG_CHECK).await;
        }
    }
}

fn needs_restart(old: &Config, new: &Config) -> bool {
    old.enabled != new.enabled || old.bot_token != new.bot_token
}
