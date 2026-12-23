use std::path::Path;

use jarvis_core::APP_CONFIG_DIR;
use jarvis_telegram::{PanelState, State, Store};
use serde::Serialize;

// the token itself never goes to the window
#[derive(Serialize)]
pub struct TelegramInfo {
    enabled: bool,
    has_token: bool,
    linked: bool,
    pairing_code: String,
    state: State,
    username: String,
    panel_enabled: bool,
    panel: PanelState,
}

fn store() -> Store {
    Store::new(APP_CONFIG_DIR.get().expect("dirs are not initialized").clone())
}

#[tauri::command]
pub fn telegram_info() -> TelegramInfo {
    let config = store().load();
    let status = store().status();

    TelegramInfo {
        enabled: config.enabled,
        has_token: !config.bot_token.is_empty(),
        linked: config.owner_id != 0,
        pairing_code: config.pairing_code,
        state: status.state,
        username: status.username,
        panel_enabled: config.panel_enabled,
        panel: status.panel,
    }
}

#[tauri::command]
pub fn telegram_set_enabled(enabled: bool) -> Result<(), String> {
    store().update(|c| c.enabled = enabled).map(|_| ())
}

#[tauri::command]
pub fn telegram_set_panel(enabled: bool) -> Result<(), String> {
    store().update(|c| c.panel_enabled = enabled).map(|_| ())
}

#[tauri::command]
pub fn telegram_set_token(token: &str) -> Result<(), String> {
    store().set_token(token).map(|_| ())
}

#[tauri::command]
pub fn telegram_import(path: &str) -> Result<(), String> {
    store().import(Path::new(path)).map(|_| ())
}

#[tauri::command]
pub fn telegram_unlink() -> Result<(), String> {
    store().unlink().map(|_| ())
}
