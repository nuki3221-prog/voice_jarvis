use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::{DefaultBodyLimit, Multipart, Path, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use parking_lot::Mutex;
use serde_json::{json, Value};
use tokio::io::AsyncWriteExt;

use super::auth::{self, Denied};
use super::methods::{self, Args, Failure};
use crate::api::Api;
use crate::config::{Config, Store};
use crate::pc::{files, search};
use crate::Host;

// Cloudflare accepts requests up to 100 MB
const UPLOAD_LIMIT: usize = 95 * 1024 * 1024;

#[derive(Clone)]
pub struct Panel {
    pub store: Store,
    pub host: Arc<dyn Host>,
    pub api: Arc<Api>,
    // the last search: a new one stops it
    pub search: Arc<Mutex<Option<(String, Arc<search::Job>)>>>,
}

pub fn router(store: Store, host: Arc<dyn Host>, api: Arc<Api>) -> Router {
    Router::new()
        .route("/", get(|| page("text/html", include_str!("../../web/index.html"))))
        .route("/app.js", get(|| page("text/javascript", include_str!("../../web/app.js"))))
        .route("/style.css", get(|| page("text/css", include_str!("../../web/style.css"))))
        .route("/api/upload", post(upload).layer(DefaultBodyLimit::max(UPLOAD_LIMIT)))
        .route("/api/screen", post(screen))
        .route("/api/{method}", post(call))
        .with_state(Panel { store, host, api, search: Default::default() })
}

// Telegram caches pages for long, after an update it needs the new ones
async fn page(kind: &'static str, text: &'static str) -> impl IntoResponse {
    ([(header::CONTENT_TYPE, format!("{}; charset=utf-8", kind)), (header::CACHE_CONTROL, "no-cache".into())], text)
}

// the settings are read every time: an unlinked phone loses access at once
fn check(panel: &Panel, headers: &HeaderMap) -> Result<Config, Response> {
    let config = panel.store.load();
    let init_data = headers.get("X-Init-Data").and_then(|v| v.to_str().ok()).unwrap_or("");

    if !config.enabled || !config.panel_enabled {
        return Err(StatusCode::FORBIDDEN.into_response());
    }
    match auth::check(&config.bot_token, config.owner_id, init_data, chrono::Utc::now().timestamp()) {
        Ok(()) => Ok(config),
        Err(Denied::Signature) => Err(StatusCode::UNAUTHORIZED.into_response()),
        Err(Denied::NotOwner) => {
            warn!("Panel: access attempt from a stranger");
            Err(StatusCode::FORBIDDEN.into_response())
        }
    }
}

// the panel has its own language switch
fn is_russian(panel: &Panel, headers: &HeaderMap) -> bool {
    match headers.get("X-Lang").and_then(|v| v.to_str().ok()) {
        Some("ru") => true,
        Some("en") => false,
        _ => panel.host.is_russian(),
    }
}

fn answer(result: Result<Value, Failure>, russian: bool) -> Response {
    match result {
        Ok(data) => Json(json!({"ok": true, "data": data})),
        Err(e) => Json(json!({"ok": false, "error": e.text(russian)})),
    }.into_response()
}

async fn call(State(panel): State<Panel>, Path(method): Path<String>, headers: HeaderMap, body: String) -> Response {
    let config = match check(&panel, &headers) {
        Ok(config) => config,
        Err(response) => return response,
    };
    let russian = is_russian(&panel, &headers);
    let args = Args(serde_json::from_str(&body).unwrap_or_default());

    match methods::call(&panel, config, &method, args, russian).await {
        Some(result) => {
            if let Err(e) = &result {
                warn!("Panel: {}: {}", method, e.text(false));
            }
            answer(result, russian)
        }
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn screen(State(panel): State<Panel>, headers: HeaderMap, body: String) -> Response {
    if let Err(response) = check(&panel, &headers) {
        return response;
    }
    let args = Args(serde_json::from_str(&body).unwrap_or_default());
    match methods::screen_jpeg(args.monitor(), args.flag("full")).await {
        Ok(jpeg) => ([(header::CONTENT_TYPE, "image/jpeg"), (header::CACHE_CONTROL, "no-store")], jpeg).into_response(),
        Err(e) => {
            warn!("Panel: screen: {}", e.text(false));
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

async fn upload(State(panel): State<Panel>, headers: HeaderMap, form: Multipart) -> Response {
    let config = match check(&panel, &headers) {
        Ok(config) => config,
        Err(response) => return response,
    };
    match save_files(config, form).await {
        Ok(data) => answer(Ok(data), true),
        Err(UploadError::Form(e)) => e.into_response(),
        Err(UploadError::Disk(e)) => answer(Err(e.into()), is_russian(&panel, &headers)),
    }
}

enum UploadError {
    Form(axum::extract::multipart::MultipartError),
    Disk(std::io::Error),
}

impl From<axum::extract::multipart::MultipartError> for UploadError {
    fn from(e: axum::extract::multipart::MultipartError) -> Self {
        Self::Form(e)
    }
}

impl From<std::io::Error> for UploadError {
    fn from(e: std::io::Error) -> Self {
        Self::Disk(e)
    }
}

async fn save_files(config: Config, mut form: Multipart) -> Result<Value, UploadError> {
    let mut folder: PathBuf = config.downloads();
    let mut saved = Vec::new();

    while let Some(mut field) = form.next_field().await? {
        if field.name() == Some("folder") {
            let asked = files::normalize(&field.text().await?);
            if asked.is_dir() {
                folder = asked;
            }
            continue;
        }
        let Some(name) = field.file_name().map(files::safe_name) else { continue };

        std::fs::create_dir_all(&folder)?;
        let (file, path) = files::create_unique(&folder, &name)?;
        let mut file = tokio::fs::File::from_std(file);

        let written: Result<(), UploadError> = async {
            while let Some(chunk) = field.chunk().await? {
                file.write_all(&chunk).await?;
            }
            Ok(file.flush().await?)
        }.await;
        drop(file);

        if let Err(e) = written {
            // half of a file is worse than none
            let _ = std::fs::remove_file(&path);
            return Err(e);
        }
        info!("Panel: a file is uploaded");
        saved.push(path.display().to_string());
    }
    Ok(json!({"saved": saved, "folder": folder.display().to_string()}))
}
