// The few Bot API methods we need

use std::time::Duration;

use serde::{de::DeserializeOwned, Deserialize};
use reqwest::multipart::{Form, Part};
use serde_json::{json, Value};

pub const TELEGRAM_URL: &str = "https://api.telegram.org";
pub const POLL_SECONDS: u64 = 25;
// 50 MB over a slow connection
const UPLOAD_TIMEOUT: Duration = Duration::from_secs(600);

#[derive(Debug)]
pub enum Error {
    // no connection, timeout, unreadable answer
    Network(String),
    // Telegram refused the request
    Api { code: i64, description: String },
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Network(e) => write!(f, "network: {}", e),
            Error::Api { code, description } => write!(f, "{}: {}", code, description),
        }
    }
}

#[derive(Deserialize)]
struct Answer<T> {
    ok: bool,
    result: Option<T>,
    #[serde(default)]
    error_code: i64,
    #[serde(default)]
    description: String,
}

#[derive(Debug, Deserialize)]
pub struct User {
    pub id: i64,
    #[serde(default)]
    pub username: String,
}

#[derive(Debug, Deserialize)]
pub struct Chat {
    pub id: i64,
    #[serde(rename = "type")]
    pub kind: String,
}

#[derive(Debug, Deserialize)]
pub struct Message {
    pub message_id: i64,
    #[serde(default)]
    pub date: i64,
    pub chat: Chat,
    pub from: Option<User>,
    pub text: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CallbackQuery {
    pub id: String,
    pub from: User,
    pub message: Option<Message>,
    #[serde(default)]
    pub data: String,
}

#[derive(Debug, Deserialize)]
pub struct Update {
    pub message: Option<Message>,
    pub callback_query: Option<CallbackQuery>,
}

pub struct Api {
    client: reqwest::Client,
    base: String,
}

impl Api {
    pub fn new(url: &str, token: &str) -> Result<Self, Error> {
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(POLL_SECONDS + 15))
            .build()
            .map_err(network)?;

        Ok(Self { client, base: format!("{}/bot{}", url, token) })
    }

    async fn call<T: DeserializeOwned>(&self, method: &str, params: Value) -> Result<T, Error> {
        let response = self.client
            .post(format!("{}/{}", self.base, method))
            .json(&params)
            .send().await.map_err(network)?;
        read(response).await
    }

    pub async fn send_document(&self, chat: i64, data: Vec<u8>, name: &str, caption: &str) -> Result<(), Error> {
        let form = Form::new()
            .text("chat_id", chat.to_string())
            .text("caption", caption.to_string())
            .text("parse_mode", "HTML")
            .part("document", Part::bytes(data).file_name(name.to_string()));
        let response = self.client
            .post(format!("{}/sendDocument", self.base))
            .multipart(form)
            .timeout(UPLOAD_TIMEOUT)
            .send().await.map_err(network)?;
        read::<Value>(response).await.map(|_| ())
    }

    // the button next to the message field: opens the page, or the list of commands without it
    pub async fn set_menu_button(&self, chat: i64, text: &str, page: Option<&str>) -> Result<(), Error> {
        let button = match page {
            Some(url) => json!({"type": "web_app", "text": text, "web_app": {"url": url}}),
            None => json!({"type": "commands"}),
        };
        self.call::<Value>("setChatMenuButton", json!({"chat_id": chat, "menu_button": button})).await.map(|_| ())
    }

    pub async fn get_me(&self) -> Result<User, Error> {
        self.call("getMe", json!({})).await
    }

    // one unknown update must not block the rest, so they are parsed one by one
    pub async fn get_updates(&self, offset: i64, wait: u64) -> Result<Vec<Value>, Error> {
        self.call("getUpdates", json!({
            "offset": offset,
            "timeout": wait,
            "allowed_updates": ["message", "callback_query"],
        })).await
    }

    pub async fn set_commands(&self, commands: &[(&str, &str)]) -> Result<(), Error> {
        let list: Vec<Value> = commands.iter()
            .map(|(command, description)| json!({"command": command, "description": description}))
            .collect();
        self.call::<Value>("setMyCommands", json!({"commands": list})).await.map(|_| ())
    }

    pub async fn send(&self, chat: i64, text: &str, keyboard: Value) -> Result<(), Error> {
        self.call::<Value>("sendMessage", json!({
            "chat_id": chat, "text": text, "parse_mode": "HTML", "reply_markup": keyboard,
        })).await.map(|_| ())
    }

    pub async fn edit(&self, chat: i64, message: i64, text: &str, keyboard: Value) -> Result<(), Error> {
        self.call::<Value>("editMessageText", json!({
            "chat_id": chat, "message_id": message, "text": text,
            "parse_mode": "HTML", "reply_markup": keyboard,
        })).await.map(|_| ())
    }

    pub async fn answer(&self, callback: &str, text: &str) -> Result<(), Error> {
        self.call::<Value>("answerCallbackQuery", json!({
            "callback_query_id": callback, "text": text,
        })).await.map(|_| ())
    }
}

async fn read<T: DeserializeOwned>(response: reqwest::Response) -> Result<T, Error> {
    let answer: Answer<T> = response.json().await.map_err(network)?;
    match answer.result {
        Some(result) if answer.ok => Ok(result),
        _ => Err(Error::Api { code: answer.error_code, description: answer.description }),
    }
}

// the URL contains the token, so it is removed from the error
fn network(e: reqwest::Error) -> Error {
    Error::Network(e.without_url().to_string())
}
