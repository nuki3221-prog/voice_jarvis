// the panel over real HTTP, with a server that accepts files like Telegram

use std::fs;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::{DefaultBodyLimit, Multipart, State};
use axum::routing::post;
use axum::{Json, Router};
use parking_lot::Mutex;
use reqwest::multipart::{Form, Part};
use serde_json::{json, Value};

use super::{auth, server};
use crate::api::Api;
use crate::{CommandInfo, Host, Store};

const TOKEN: &str = "123456:abcdefghijklmnopqrstuvwxyz_ABCDEF-12";
const OWNER: i64 = 42;

#[derive(Default)]
struct FakeHost(Mutex<Vec<String>>);

impl FakeHost {
    fn add(&self, text: String) -> Result<(), String> {
        self.0.lock().push(text);
        Ok(())
    }
}

impl Host for FakeHost {
    fn is_russian(&self) -> bool { true }
    fn commands(&self) -> Vec<CommandInfo> {
        [("browser_open", "browser"), ("pc_sleep", "windows"), ("pc_shutdown", "power")].into_iter()
            .map(|(id, group)| CommandInfo { id: id.into(), title: id.into(), group: group.into(), group_title: group.into() })
            .collect()
    }
    fn find(&self, _: &str) -> Option<CommandInfo> { None }
    fn run(&self, id: &str, _: Option<&str>) -> Result<(), String> { self.add(format!("run {}", id)) }
    fn shutdown(&self, seconds: u32) -> Result<(), String> { self.add(format!("shutdown {}", seconds)) }
    fn restart(&self) -> Result<(), String> { self.add("restart".into()) }
    fn cancel_shutdown(&self) -> bool { false }
}

type Sent = Arc<Mutex<Vec<(String, String, Vec<u8>)>>>;

async fn receive_document(State(sent): State<Sent>, mut form: Multipart) -> Json<Value> {
    let (mut chat, mut name, mut data) = Default::default();
    while let Some(field) = form.next_field().await.unwrap() {
        match field.name().unwrap() {
            "chat_id" => chat = field.text().await.unwrap(),
            "document" => {
                name = field.file_name().unwrap().to_string();
                data = field.bytes().await.unwrap().to_vec();
            }
            _ => {}
        }
    }
    sent.lock().push((chat, name, data));
    Json(json!({"ok": true, "result": {}}))
}

async fn listen(app: Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await });
    url
}

struct Stand {
    url: String,
    init: String,
    store: Store,
    host: Arc<FakeHost>,
    sent: Sent,
    dir: tempfile::TempDir,
}

impl Stand {
    async fn start() -> Self {
        let sent = Sent::default();
        let telegram = listen(Router::new()
            .route(&format!("/bot{}/sendDocument", TOKEN), post(receive_document))
            .layer(DefaultBodyLimit::disable())
            .with_state(sent.clone())).await;

        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().join("config"));
        fs::create_dir(dir.path().join("config")).unwrap();
        store.update(|c| {
            c.enabled = true;
            c.panel_enabled = true;
            c.bot_token = TOKEN.into();
            c.owner_id = OWNER;
        }).unwrap();

        let host = Arc::new(FakeHost::default());
        let api = Arc::new(Api::new(&telegram, TOKEN).unwrap());
        let url = listen(server::router(store.clone(), host.clone(), api)).await;
        let init = auth::sign(TOKEN, OWNER, chrono::Utc::now().timestamp());
        Self { url, init, store, host, sent, dir }
    }

    async fn status(&self, method: &str, init: &str) -> u16 {
        reqwest::Client::new().post(format!("{}/api/{}", self.url, method))
            .header("X-Init-Data", init).body("{}")
            .send().await.unwrap().status().as_u16()
    }

    async fn call(&self, method: &str, args: Value) -> Value {
        reqwest::Client::new().post(format!("{}/api/{}", self.url, method))
            .header("X-Init-Data", &self.init).json(&args)
            .send().await.unwrap().json().await.unwrap()
    }

    fn path(&self, name: &str) -> String {
        self.dir.path().join(name).display().to_string()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn only_the_owner_gets_in() {
    let s = Stand::start().await;
    let now = chrono::Utc::now().timestamp();

    for method in ["keys.list", "screen", "no_such_method"] {
        assert_eq!(s.status(method, "").await, 401, "{}", method);
        assert_eq!(s.status(method, &auth::sign("1:x", OWNER, now)).await, 401, "{}", method);
        assert_eq!(s.status(method, &auth::sign(TOKEN, 7, now)).await, 403, "{}", method);
    }
    assert_eq!(s.status("keys.list", &s.init).await, 200);

    let form = Form::new().text("folder", s.path("")).part("file", Part::bytes(vec![1]).file_name("a.txt"));
    let answer = reqwest::Client::new().post(format!("{}/api/upload", s.url))
        .header("X-Init-Data", auth::sign(TOKEN, 7, now)).multipart(form).send().await.unwrap();
    assert_eq!(answer.status().as_u16(), 403);
    assert!(!s.dir.path().join("a.txt").exists());

    // works at once, without a restart
    s.store.update(|c| c.panel_enabled = false).unwrap();
    assert_eq!(s.status("keys.list", &s.init).await, 403);
    s.store.update(|c| c.panel_enabled = true).unwrap();
    s.store.unlink().unwrap();
    assert_eq!(s.status("keys.list", &s.init).await, 403);
}

// on Windows it would really press and mute
#[cfg(not(windows))]
#[tokio::test(flavor = "multi_thread")]
async fn page_calls_only_existing_methods() {
    let s = Stand::start().await;
    let js = reqwest::get(format!("{}/app.js", s.url)).await.unwrap().text().await.unwrap();

    let mut methods: Vec<&str> = js.split("api(\"").skip(1).map(|rest| rest.split('"').next().unwrap()).collect();
    methods.extend(["fs.send", "screen"]);
    assert!(methods.len() > 35, "{}", methods.len());
    for method in methods {
        assert_ne!(s.status(method, &s.init).await, 404, "{}", method);
    }
    assert_eq!(s.status("no_such_method", &s.init).await, 404);
}

#[tokio::test(flavor = "multi_thread")]
async fn files() {
    let s = Stand::start().await;
    fs::create_dir(s.path("папка")).unwrap();
    fs::write(s.path("папка/a.txt"), "hello").unwrap();

    let list = s.call("fs.list", json!({"path": s.path("папка")})).await;
    assert_eq!(list["data"]["items"][0]["name"], "a.txt");
    assert_eq!(list["data"]["items"][0]["hsize"], "5 Б");

    let missing = s.call("fs.list", json!({"path": s.path("nothing")})).await;
    assert_eq!(missing["ok"], false);
    assert!(missing["error"].as_str().unwrap().starts_with("Не найдено"));

    assert_eq!(s.call("fs.send", json!({"path": s.path("папка/a.txt")})).await["ok"], true);
    assert_eq!(s.call("fs.zip", json!({"path": s.path("папка")})).await["ok"], true);
    {
        let sent = s.sent.lock();
        assert_eq!(sent[0], ("42".into(), "a.txt".into(), b"hello".to_vec()));
        assert_eq!(sent[1].1, "папка.zip");
        assert!(sent[1].2.starts_with(b"PK"));
    }

    let form = Form::new().text("folder", s.path("папка"))
        .part("file", Part::bytes(vec![7u8; 5_000_000]).file_name("../a.txt"));
    let answer: Value = reqwest::Client::new().post(format!("{}/api/upload", s.url))
        .header("X-Init-Data", &s.init).multipart(form)
        .send().await.unwrap().json().await.unwrap();
    assert_eq!(answer["data"]["saved"].as_array().unwrap().len(), 1);
    assert_eq!(fs::read(s.path("папка/a (1).txt")).unwrap().len(), 5_000_000);
    assert_eq!(fs::read(s.path("папка/a.txt")).unwrap(), b"hello");
}

#[tokio::test(flavor = "multi_thread")]
async fn too_big_upload_leaves_nothing() {
    let s = Stand::start().await;
    fs::create_dir(s.path("in")).unwrap();
    // without the length in advance, so that the limit is reached in the middle of the file
    let body = concat!("--X\r\ncontent-disposition: form-data; name=\"folder\"\r\n\r\nDIR\r\n",
        "--X\r\ncontent-disposition: form-data; name=\"file\"; filename=\"a.bin\"\r\n\r\n")
        .replace("DIR", &s.path("in"));
    let mut left = 100;
    let chunks = futures_util::stream::iter(std::iter::once(body.into_bytes()).chain(std::iter::from_fn(move || {
        left -= 1;
        (left > 0).then(|| vec![0u8; 1024 * 1024])
    })).map(Ok::<_, std::io::Error>));

    let answer = reqwest::Client::new().post(format!("{}/api/upload", s.url))
        .header("X-Init-Data", &s.init)
        .header("content-type", "multipart/form-data; boundary=X")
        .body(reqwest::Body::wrap_stream(chunks))
        .send().await;
    if let Ok(answer) = answer {
        assert_eq!(answer.status().as_u16(), 413);
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(fs::read_dir(s.path("in")).unwrap().count(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn search_and_commands() {
    let s = Stand::start().await;
    fs::write(s.path("Отчёт 2024.pdf"), "").unwrap();

    let id = s.call("search.start", json!({"query": "отчёт", "scope": s.dir.path()})).await["data"]["id"].clone();
    let found = loop {
        let answer = s.call("search.poll", json!({"id": id})).await["data"].clone();
        if answer["done"] == true {
            break answer;
        }
    };
    assert_eq!(found["items"][0]["name"], "Отчёт 2024.pdf");
    assert_eq!(s.call("search.poll", json!({"id": "other"})).await["ok"], false);

    // power commands are not here: they need a confirmation
    let groups = s.call("cmds.list", json!({})).await["data"]["groups"].clone();
    assert_eq!(groups.as_array().unwrap().len(), 1);
    assert_eq!(s.call("cmds.run", json!({"path": "browser_open"})).await["ok"], true);
    assert_eq!(s.call("cmds.run", json!({"path": "pc_sleep"})).await["ok"], false);

    s.call("power", json!({"action": "t15"})).await;
    s.call("power", json!({"action": "restart"})).await;
    assert_eq!(*s.host.0.lock(), ["run browser_open", "shutdown 900"]);
    // the answer goes first
    tokio::time::sleep(Duration::from_millis(1800)).await;
    assert_eq!(s.host.0.lock().last().unwrap(), "restart");
}
