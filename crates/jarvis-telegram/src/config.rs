// telegram.json and telegram_status.json in the app config folder.
// The GUI and the assistant are separate processes: the GUI writes the settings,
// the assistant picks them up on the fly and reports its state back.

use std::fs;
use std::path::{Path, PathBuf};

use parking_lot::Mutex;
use rand::Rng;
use serde::{Deserialize, Serialize};

const CONFIG_FILE: &str = "telegram.json";
const STATUS_FILE: &str = "telegram_status.json";

// no Debug: the token must not get into logs
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    // off by default: Telegram gives updates to one program only,
    // so two bots with the same token break each other
    pub enabled: bool,
    pub bot_token: String,
    pub owner_id: i64, // 0 - not linked yet
    pub pairing_code: String,
    // the panel is reachable from the internet, so it is off until asked for
    pub panel_enabled: bool,
    // own permanent https address instead of the tunnel, needs a fixed port
    pub panel_url: String,
    pub panel_port: u16, // 0 - any free one
    pub show_hidden: bool,
    pub downloads_dir: String,
    pub shortcuts_dir: String,
}

impl Config {
    // where files from the phone are saved
    pub fn downloads(&self) -> PathBuf {
        let chosen = PathBuf::from(&self.downloads_dir);
        if chosen.is_dir() {
            return chosen;
        }
        dirs::download_dir().or_else(dirs::home_dir).unwrap_or_else(std::env::temp_dir).join("Jarvis")
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    #[default]
    Off,
    Connecting,
    Online,
    // another program uses the same token
    Conflict,
    InvalidToken,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Status {
    pub state: State,
    pub username: String,
    pub panel: PanelState,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PanelState {
    #[default]
    Off,
    Starting,
    Online,
    // there is no cloudflared.exe
    NoCloudflared,
    // Cloudflare asks to wait before a new address
    RateLimited,
}

#[derive(Clone)]
pub struct Store {
    dir: PathBuf,
}

impl Store {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn load(&self) -> Config {
        read_json(&self.dir.join(CONFIG_FILE)).unwrap_or_default()
    }

    // read-modify-write, so that the GUI and the assistant keep each other's fields
    pub fn update(&self, change: impl FnOnce(&mut Config)) -> Result<Config, String> {
        let mut config = self.load();
        change(&mut config);

        if config.owner_id == 0 && config.pairing_code.is_empty() {
            config.pairing_code = new_pairing_code();
        }

        write_json(&self.dir.join(CONFIG_FILE), &config)?;
        Ok(config)
    }

    // a new token is a new bot, but the owner stays the same person
    pub fn set_token(&self, token: &str) -> Result<Config, String> {
        let token = token.trim();
        if !looks_like_token(token) {
            return Err("This does not look like a bot token".into());
        }
        self.update(|c| c.bot_token = token.to_string())
    }

    pub fn unlink(&self) -> Result<Config, String> {
        self.update(|c| {
            c.owner_id = 0;
            c.pairing_code.clear();
        })
    }

    // takes the token, the owner and the folders from config.json of the Python bot.
    // the file is only read; the new bot stays off until it is enabled
    pub fn import(&self, old_config: &Path) -> Result<Config, String> {
        #[derive(Deserialize)]
        struct Old {
            #[serde(default)]
            bot_token: String,
            #[serde(default)]
            owner_id: i64,
            #[serde(default)]
            miniapp_url: String,
            #[serde(default)]
            miniapp_port: u16,
            #[serde(default)]
            show_hidden: bool,
            #[serde(default)]
            downloads_folder: String,
            #[serde(default)]
            shortcuts_folder: String,
        }

        let old: Old = read_json(old_config).ok_or("Could not read config.json of the old bot")?;
        let token = old.bot_token.trim().to_string();
        if !looks_like_token(&token) {
            return Err("There is no bot token in this file".into());
        }

        self.update(|c| {
            c.bot_token = token;
            // Telegram opens only https pages
            c.panel_url = if old.miniapp_url.starts_with("https://") { old.miniapp_url } else { String::new() };
            c.panel_port = old.miniapp_port;
            c.show_hidden = old.show_hidden;
            c.downloads_dir = old.downloads_folder;
            c.shortcuts_dir = old.shortcuts_folder;
            if old.owner_id > 0 {
                c.owner_id = old.owner_id;
                c.pairing_code.clear();
            }
        })
    }

    pub fn status(&self) -> Status {
        read_json(&self.dir.join(STATUS_FILE)).unwrap_or_default()
    }

    pub fn set_status(&self, state: State, username: &str) {
        self.change_status(|status| {
            status.state = state;
            status.username = username.to_string();
        });
    }

    pub fn set_panel(&self, state: PanelState) {
        self.change_status(|status| status.panel = state);
    }

    fn change_status(&self, change: impl FnOnce(&mut Status)) {
        // the bot and the panel report at the same time
        static LOCK: Mutex<()> = Mutex::new(());
        let _lock = LOCK.lock();

        let old = self.status();
        let mut status = old.clone();
        change(&mut status);
        if status == old {
            return;
        }
        info!("Telegram: {:?}, panel: {:?}", status.state, status.panel);
        if let Err(e) = write_json(&self.dir.join(STATUS_FILE), &status) {
            warn!("Telegram: {}", e);
        }
    }
}

pub fn new_pairing_code() -> String {
    rand::thread_rng().gen_range(100_000..1_000_000).to_string()
}

// 123456789:AAE...  Also keeps anything strange out of the request URL
fn looks_like_token(token: &str) -> bool {
    let Some((id, secret)) = token.split_once(':') else { return false };

    !id.is_empty()
        && id.chars().all(|c| c.is_ascii_digit())
        && secret.len() >= 30
        && secret.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

// through a temporary file: the other process never sees a half-written one
fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));

    fs::write(&tmp, text)
        .and_then(|_| fs::rename(&tmp, path))
        .map_err(|e| format!("Could not save {}: {}", path.display(), e))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOKEN: &str = "123456:abcdefghijklmnopqrstuvwxyz_ABCDEF-12";

    #[test]
    fn imports_old_bot_but_stays_off() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("config.json");
        let text = format!(r#"{{"language":"ru","bot_token":"{}","owner_id":42,"openai_key":"x","miniapp_enabled":true,"miniapp_url":"http://x","show_hidden":true}}"#, TOKEN);
        fs::write(&old, &text).unwrap();

        let store = Store::new(dir.path());
        store.import(&old).unwrap();

        let config = store.load();
        assert_eq!((config.owner_id, config.bot_token.as_str()), (42, TOKEN));
        assert!(config.show_hidden && !config.panel_enabled && config.panel_url.is_empty());
        assert!(!config.enabled && config.pairing_code.is_empty());
        assert_eq!(fs::read_to_string(&old).unwrap(), text);
    }

    #[test]
    fn bad_token_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path());

        assert!(store.set_token("hello").is_err());
        assert!(store.set_token("1:../../x?abcdefghijklmnopqrstuvwxyz").is_err());
        assert_eq!(store.set_token(&format!(" {} ", TOKEN)).unwrap().pairing_code.len(), 6);
    }

    #[test]
    fn unlink_gives_a_new_code() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path());
        store.update(|c| c.owner_id = 5).unwrap();

        let config = store.unlink().unwrap();
        assert_eq!((config.owner_id, config.pairing_code.len()), (0, 6));
    }
}
