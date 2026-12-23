// the bot against a local server that answers like Telegram

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use crate::{run_at, CommandInfo, Host, State, Store};

const TOKEN: &str = "123456:abcdefghijklmnopqrstuvwxyz_ABCDEF-12";
const OWNER: i64 = 42;

#[derive(Default)]
struct FakeTelegram {
    updates: VecDeque<Value>,
    calls: Vec<(String, Value)>,
    delivered: i64,
    confirmed: i64,
    // error for a method: (code, description)
    fail: Option<(&'static str, i64)>,
}

#[derive(Default)]
struct FakeHost {
    log: Mutex<Vec<String>>,
    telegram: Mutex<Option<Arc<Mutex<FakeTelegram>>>>,
}

impl FakeHost {
    fn log(&self) -> Vec<String> {
        self.log.lock().unwrap().clone()
    }
}

fn info(id: &str, title: &str, group: &str) -> CommandInfo {
    CommandInfo { id: id.into(), title: title.into(), group: group.into(), group_title: group.into() }
}

impl Host for FakeHost {
    fn is_russian(&self) -> bool { true }
    fn commands(&self) -> Vec<CommandInfo> {
        vec![
            info("browser_open", "Открой браузер", "browser"),
            info("window_next", "Следующее окно", "windows"),
            info("pc_sleep", "Спящий режим", "windows"),
            info("pc_shutdown", "Выключи компьютер", "power"),
        ]
    }
    fn find(&self, text: &str) -> Option<CommandInfo> {
        self.commands().into_iter().find(|c| c.title.to_lowercase() == text)
    }
    fn run(&self, id: &str, _: Option<&str>) -> Result<(), String> {
        // the command must be confirmed by now: the program may be closed at any moment
        let telegram = self.telegram.lock().unwrap().clone().unwrap();
        let telegram = telegram.lock().unwrap();
        let note = if telegram.confirmed >= telegram.delivered { "" } else { " (not confirmed)" };
        self.log.lock().unwrap().push(format!("run {}{}", id, note));
        Ok(())
    }
    fn shutdown(&self, seconds: u32) -> Result<(), String> {
        self.log.lock().unwrap().push(format!("shutdown {}", seconds));
        Ok(())
    }
    fn restart(&self) -> Result<(), String> {
        self.log.lock().unwrap().push("restart".into());
        Ok(())
    }
    fn cancel_shutdown(&self) -> bool {
        self.log.lock().unwrap().push("cancel".into());
        true
    }
}

struct Stand {
    telegram: Arc<Mutex<FakeTelegram>>,
    host: Arc<FakeHost>,
    store: Store,
    next_id: i64,
    _dir: tempfile::TempDir,
}

impl Stand {
    async fn start(owner: i64, fail: Option<(&'static str, i64)>) -> Self {
        let telegram = Arc::new(Mutex::new(FakeTelegram { fail, ..Default::default() }));
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let shared = telegram.clone();
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                tokio::spawn(answer(stream, shared.clone()));
            }
        });

        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path());
        store.update(|c| {
            c.enabled = true;
            c.bot_token = TOKEN.into();
            c.owner_id = owner;
        }).unwrap();

        let host = Arc::new(FakeHost::default());
        *host.telegram.lock().unwrap() = Some(telegram.clone());
        let (bot_store, bot_host) = (store.clone(), host.clone());
        tokio::spawn(async move { run_at(&url, bot_store, bot_host).await });

        Self { telegram, host, store, next_id: 1, _dir: dir }
    }

    fn push(&mut self, mut update: Value) {
        update["update_id"] = json!(self.next_id);
        self.next_id += 1;
        self.telegram.lock().unwrap().updates.push_back(update);
    }

    fn text(&mut self, from: i64, age: i64, text: &str) {
        self.text_in("private", from, age, text);
    }

    fn text_in(&mut self, kind: &str, from: i64, age: i64, text: &str) {
        self.push(json!({"message": {
            "message_id": 7, "date": chrono::Utc::now().timestamp() - age,
            "chat": {"id": from, "type": kind}, "from": {"id": from}, "text": text,
        }}));
    }

    fn press(&mut self, from: i64, data: &str) {
        self.push(json!({"callback_query": {
            "id": "1", "from": {"id": from}, "data": data,
            "message": {"message_id": 7, "date": 0, "chat": {"id": from, "type": "private"}},
        }}));
    }

    // waits until all updates are taken and handled
    async fn settle(&self) {
        for _ in 0..100 {
            tokio::time::sleep(Duration::from_millis(20)).await;
            if self.telegram.lock().unwrap().updates.is_empty() {
                break;
            }
        }
        tokio::time::sleep(Duration::from_millis(150)).await;
    }

    fn sent(&self) -> String {
        self.telegram.lock().unwrap().calls.iter()
            .filter(|(m, _)| m == "sendMessage" || m == "editMessageText")
            .map(|(_, p)| p.to_string()).collect::<Vec<_>>().join("\n")
    }
}

async fn answer(mut stream: TcpStream, telegram: Arc<Mutex<FakeTelegram>>) {
    let mut data = Vec::new();
    loop {
        // one request
        let (method, params) = loop {
            if let Some(end) = data.windows(4).position(|w| w == b"\r\n\r\n") {
                let head = String::from_utf8_lossy(&data[..end]).to_string();
                let length: usize = head.lines()
                    .find_map(|l| l.to_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse().unwrap()))
                    .unwrap_or(0);
                if data.len() >= end + 4 + length {
                    let path = head.split_whitespace().nth(1).unwrap().to_string();
                    assert!(path.starts_with(&format!("/bot{}/", TOKEN)));
                    let params: Value = serde_json::from_slice(&data[end + 4..end + 4 + length]).unwrap();
                    data.drain(..end + 4 + length);
                    break (path.rsplit('/').next().unwrap().to_string(), params);
                }
            }
            let mut chunk = [0; 4096];
            match stream.read(&mut chunk).await {
                Ok(n) if n > 0 => data.extend_from_slice(&chunk[..n]),
                _ => return,
            }
        };

        let body = {
            let mut t = telegram.lock().unwrap();
            if method == "getUpdates" {
                t.confirmed = params["offset"].as_i64().unwrap() - 1;
            }
            t.calls.push((method.clone(), params));
            match t.fail {
                Some((m, code)) if m == method => json!({"ok": false, "error_code": code, "description": "no"}),
                _ if method == "getMe" => json!({"ok": true, "result": {"id": 1, "username": "test_bot"}}),
                _ if method == "getUpdates" => {
                    let updates: Vec<Value> = t.updates.drain(..).collect();
                    if let Some(last) = updates.last() {
                        t.delivered = last["update_id"].as_i64().unwrap();
                    }
                    json!({"ok": true, "result": updates})
                }
                _ => json!({"ok": true, "result": true}),
            }
        }.to_string();
        if method == "getUpdates" {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let head = format!("HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n", body.len());
        if stream.write_all((head + &body).as_bytes()).await.is_err() {
            return;
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn only_the_code_links_the_owner() {
    let mut s = Stand::start(0, None).await;
    let code = s.store.load().pairing_code;

    s.text(7, 0, "открой браузер");
    s.press(7, "run:browser_open");
    s.settle().await;
    assert_eq!(s.store.load().owner_id, 0);
    assert!(s.host.log().is_empty());

    s.text(OWNER, 0, &format!("/start {}", code));
    s.settle().await;
    let config = s.store.load();
    assert_eq!((config.owner_id, config.pairing_code.as_str()), (OWNER, ""));

    // the used code gives nothing to the next person
    s.text(7, 0, &code);
    s.settle().await;
    assert_eq!(s.store.load().owner_id, OWNER);
}

#[tokio::test(flavor = "multi_thread")]
async fn guessing_the_code_replaces_it() {
    let mut s = Stand::start(0, None).await;
    let code = s.store.load().pairing_code;
    for _ in 0..5 {
        s.text(7, 0, "000000");
    }
    s.settle().await;
    assert_ne!(s.store.load().pairing_code, code);
}

#[tokio::test(flavor = "multi_thread")]
async fn strangers_and_groups_are_ignored() {
    let mut s = Stand::start(OWNER, None).await;
    s.settle().await;
    let before = s.sent();

    s.text(7, 0, "открой браузер");
    s.press(7, "run:browser_open");
    s.press(7, "abort");
    s.text_in("group", OWNER, 0, "открой браузер");
    s.settle().await;

    assert!(s.host.log().is_empty());
    assert_eq!(s.sent(), before);
}

#[tokio::test(flavor = "multi_thread")]
async fn runs_commands_by_button_and_by_words() {
    let mut s = Stand::start(OWNER, None).await;
    s.press(OWNER, "run:browser_open");
    s.press(OWNER, "run:no_such_command");
    s.text(OWNER, 0, "Открой браузер");
    s.text(OWNER, 0, "свари кофе");
    s.text(OWNER, 0, "/alttab@test_bot");
    s.press(OWNER, "group:browser");
    s.settle().await;

    assert_eq!(s.host.log(), ["run browser_open", "run browser_open", "run window_next"]);
    assert!(s.sent().contains("Такой команды я не знаю"));
    assert!(s.sent().contains("run:browser_open"));
    assert_eq!(s.store.status().state, State::Online);
    assert_eq!(s.store.status().username, "test_bot");
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_old_is_executed() {
    // Telegram refuses to confirm presses that waited too long
    let mut s = Stand::start(OWNER, Some(("answerCallbackQuery", 400))).await;
    let now = chrono::Utc::now().timestamp();
    s.press(OWNER, "run:browser_open");
    s.press(OWNER, &format!("sleep:{}", now));
    s.press(OWNER, "abort");
    s.text(OWNER, 3600, "открой браузер");
    s.text(OWNER, 3600, "/alttab");
    s.text(OWNER, 0, "/shutdown");
    s.text(OWNER, 3600, "0");
    s.settle().await;
    assert!(s.host.log().is_empty(), "{:?}", s.host.log());
}

#[tokio::test(flavor = "multi_thread")]
async fn sleep_and_shutdown_ask_first() {
    let mut s = Stand::start(OWNER, None).await;
    let now = chrono::Utc::now().timestamp();

    s.text(OWNER, 0, "спящий режим");
    s.text(OWNER, 0, "выключи компьютер");
    s.settle().await;
    assert!(s.host.log().is_empty());

    s.text(OWNER, 0, "много");
    s.text(OWNER, 0, "99999");
    s.text(OWNER, 0, "+5");
    s.text(OWNER, 0, "15");
    s.settle().await;
    assert_eq!(s.host.log(), ["shutdown 900"]);

    s.press(OWNER, "abort");
    s.press(OWNER, &format!("sleep:{}", now - 3600));
    s.press(OWNER, &format!("sleep:{}", now));
    s.settle().await;
    assert_eq!(s.host.log(), ["shutdown 900", "cancel", "run pc_sleep"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn reports_conflict_and_bad_token() {
    let s = Stand::start(OWNER, Some(("getUpdates", 409))).await;
    s.settle().await;
    assert_eq!(s.store.status().state, State::Conflict);

    let s = Stand::start(OWNER, Some(("getMe", 401))).await;
    s.settle().await;
    assert_eq!(s.store.status().state, State::InvalidToken);
}

#[tokio::test]
async fn errors_do_not_contain_the_token() {
    let api = crate::api::Api::new("http://127.0.0.1:1", TOKEN).unwrap();
    let error = api.get_me().await.unwrap_err();
    assert!(!format!("{} {:?}", error, error).contains(TOKEN));
}

#[tokio::test(flavor = "multi_thread")]
async fn panel_button_appears_and_goes_away() {
    let mut s = Stand::start(OWNER, None).await;
    let button = |s: &Stand| s.telegram.lock().unwrap().calls.iter().rev()
        .find(|(m, _)| m == "setChatMenuButton").map(|(_, p)| p["menu_button"].clone()).unwrap();
    s.settle().await;
    assert_eq!(button(&s)["type"], "commands");

    // own address, so that the test does not go to Cloudflare
    s.store.update(|c| {
        c.panel_enabled = true;
        c.panel_url = "https://pc.example.com/".into();
    }).unwrap();
    tokio::time::sleep(Duration::from_millis(6500)).await;
    let url = button(&s)["web_app"]["url"].as_str().unwrap().to_string();
    assert!(url.starts_with("https://pc.example.com/?v="));
    assert_eq!(s.store.status().panel, crate::PanelState::Online);

    s.text(OWNER, 0, "/menu");
    s.settle().await;
    assert!(s.sent().lines().last().unwrap().contains(&url));

    s.store.update(|c| c.panel_enabled = false).unwrap();
    tokio::time::sleep(Duration::from_millis(3500)).await;
    assert_eq!(button(&s)["type"], "commands");
    assert_eq!(s.store.status().panel, crate::PanelState::Off);
}
