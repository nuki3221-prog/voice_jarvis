// Everything the page can ask for: POST /api/<name>

use std::io::{self, Cursor};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use image::codecs::jpeg::JpegEncoder;
use image::RgbImage;
use serde_json::{json, Value};

use super::server::Panel;
use crate::config::Config;
use crate::pc::{apps, files, search, system, win};
use crate::{escape, group_title, listed_commands, Host, CMD_SLEEP};

const MAX_ITEMS: usize = 3000;

// (id, english, russian)
const KEYS: &[(&str, &str, &str)] = &[
    ("alt_tab", "Alt+Tab", "Alt+Tab"),
    ("win_d", "Show desktop", "Свернуть всё"),
    ("enter", "Enter", "Enter"),
    ("esc", "Esc", "Esc"),
    ("space", "Space", "Пробел"),
    ("backspace", "⌫ Backspace", "⌫ Backspace"),
    ("copy", "Ctrl+C", "Ctrl+C"),
    ("paste", "Ctrl+V", "Ctrl+V"),
    ("undo", "Ctrl+Z", "Ctrl+Z"),
    ("select_all", "Ctrl+A", "Ctrl+A"),
    ("close_tab", "Ctrl+W", "Ctrl+W"),
    ("new_tab", "Ctrl+T", "Ctrl+T"),
    ("alt_f4", "Alt+F4", "Alt+F4"),
    ("lang", "🌐 Layout", "🌐 Раскладка"),
    ("win", "⊞ Win", "⊞ Win"),
    ("taskmgr", "Task Mgr", "Диспетчер"),
    ("up", "↑", "↑"),
    ("down", "↓", "↓"),
    ("left", "←", "←"),
    ("right", "→", "→"),
    ("f5", "F5", "F5"),
    ("f11", "F11", "F11"),
    ("play", "⏯", "⏯"),
    ("next", "⏭", "⏭"),
    ("prev", "⏮", "⏮"),
];
const CMD_LAYOUT: &str = "keyboard_layout_switch";

#[derive(Debug)]
pub enum Failure {
    Io(io::Error),
    // the same in both languages
    Text(String),
    Say(&'static str, &'static str),
}

impl Failure {
    pub fn text(&self, russian: bool) -> String {
        let (en, ru) = match self {
            Failure::Say(en, ru) => (*en, *ru),
            Failure::Text(text) => return text.clone(),
            Failure::Io(e) => match e.kind() {
                io::ErrorKind::PermissionDenied => ("Access denied.", "Нет доступа."),
                io::ErrorKind::NotFound => (
                    "Not found: it may have been moved or deleted.",
                    "Не найдено — возможно, перемещено или удалено.",
                ),
                _ => return e.to_string(),
            },
        };
        if russian { ru } else { en }.to_string()
    }
}

impl From<io::Error> for Failure {
    fn from(e: io::Error) -> Self {
        Failure::Io(e)
    }
}

impl From<String> for Failure {
    fn from(e: String) -> Self {
        Failure::Text(e)
    }
}

type Answer = Result<Value, Failure>;

pub struct Args(pub Value);

impl Args {
    fn str(&self, name: &str) -> String {
        self.0[name].as_str().unwrap_or("").to_string()
    }

    fn path(&self) -> PathBuf {
        files::normalize(&self.str("path"))
    }

    fn number(&self, name: &str) -> f64 {
        self.0[name].as_f64().unwrap_or(0.0)
    }

    pub fn flag(&self, name: &str) -> bool {
        self.0[name].as_bool().unwrap_or(false)
    }

    // -1 means all monitors
    pub fn monitor(&self) -> Option<usize> {
        self.0["monitor"].as_u64().map(|n| n as usize)
    }
}

// work with the disk and Windows must not stop the bot
async fn blocking<T, E>(f: impl FnOnce() -> Result<T, E> + Send + 'static) -> Result<T, Failure>
where
    T: Send + 'static,
    E: Into<Failure> + Send + 'static,
{
    match tokio::task::spawn_blocking(f).await {
        Ok(result) => result.map_err(Into::into),
        Err(e) => Err(Failure::Text(format!("Internal error: {}", e))),
    }
}

async fn done(f: impl FnOnce() -> Result<(), String> + Send + 'static) -> Answer {
    blocking(f).await.map(|_| json!(true))
}

async fn value(f: impl FnOnce() -> Value + Send + 'static) -> Answer {
    blocking(move || Ok::<_, Failure>(f())).await
}

// None - there is no such method
pub async fn call(panel: &Panel, config: Config, method: &str, args: Args, russian: bool) -> Option<Answer> {
    let host = panel.host.clone();

    Some(match method {
        "dash" => {
            let bot = panel.store.status().username;
            value(move || {
                let mut dash = system::dash(russian);
                dash["version"] = json!(env!("CARGO_PKG_VERSION"));
                dash["lang"] = json!(if host.is_russian() { "ru" } else { "en" });
                dash["bot"] = json!(bot);
                dash["show_hidden"] = json!(config.show_hidden);
                dash
            }).await
        }
        "settings.set" => {
            let show = args.flag("show_hidden");
            panel.store.update(|c| c.show_hidden = show)
                .map(|c| json!({"show_hidden": c.show_hidden}))
                .map_err(Failure::Text)
        }
        "url.open" => open_url(args.str("url")).await,
        "film" => Ok(film(&args.str("query"), russian)),

        // files
        "fs.home" => value(move || json!({
            "drives": system::drives(russian),
            "places": files::quick_places(russian).into_iter()
                .map(|(title, path)| json!({"title": title, "path": path.display().to_string()}))
                .collect::<Vec<_>>(),
            "downloads": config.downloads().display().to_string(),
        })).await,
        "fs.list" => blocking(move || list_folder(&args.path(), config.show_hidden, russian)).await,
        "fs.info" => blocking(move || file_info(&args.path(), russian)).await,
        "fs.send" => send_file(panel, args.path()).await,
        "fs.zip" => send_zip(panel, args.path()).await,
        "fs.open" => blocking(move || {
            let path = args.path();
            path.metadata()?;
            win::open(&path.to_string_lossy()).map_err(Failure::Text)
        }).await.map(|_| json!(true)),
        "fs.reveal" => blocking(move || {
            let path = args.path();
            path.metadata()?;
            win::reveal(&path).map_err(Failure::Text)
        }).await.map(|_| json!(true)),
        "fs.trash" => trash(args.path()).await,

        // search
        "search.start" => search_start(panel, args).await,
        "search.poll" => search_poll(panel, args.str("id")).await,
        "search.stop" => {
            if let Some((_, job)) = panel.search.lock().as_ref().filter(|(id, _)| *id == args.str("id")) {
                job.cancel();
            }
            Ok(json!(true))
        }

        // screen, mouse, keyboard
        "screen.monitors" => value(|| win::monitors().iter().map(|m| json!({
            "left": m.left, "top": m.top, "width": m.width, "height": m.height, "primary": m.primary,
        })).collect()).await,
        "screen.tap" => done(move || {
            win::mouse_to(args.number("x"), args.number("y"), args.monitor())?;
            win::mouse_click(args.str("button") == "right", args.flag("double"))
        }).await,
        "screen.send" => send_screenshot(panel, russian).await,
        "mouse.move" => done(move || {
            win::mouse_move(args.number("dx").round() as i32, args.number("dy").round() as i32)
        }).await,
        "mouse.click" => done(move || win::mouse_click(args.str("button") == "right", args.flag("double"))).await,
        // the page sends 2 for every step of the finger, a step of the wheel is 120
        "mouse.scroll" => done(move || win::mouse_scroll(args.number("amount") as i32 * 60)).await,
        "mouse.center" => done(win::mouse_center).await,
        "keys.list" => Ok(KEYS.iter()
            .map(|(id, en, ru)| json!({"id": id, "label": if russian { ru } else { en }}))
            .collect()),
        "keys.press" => done(move || match args.str("id").as_str() {
            "lang" => host.run(CMD_LAYOUT, None),
            id => win::press(id),
        }).await,
        "keys.type" => done(move || {
            win::type_text(&args.str("text"))?;
            if args.flag("enter") { win::press("enter") } else { Ok(()) }
        }).await,

        // sound and power
        "sound.get" => sound(|| Ok(())).await,
        "sound.set" => sound(move || win::set_volume(args.number("volume").clamp(0.0, 100.0) as u32)).await,
        "sound.mute" => sound(win::toggle_mute).await,
        "power" => power(host, args.str("action")).await,

        // clipboard
        "clip.get" => blocking(win::clipboard).await.map(|text| json!({"text": text})),
        "clip.set" => done(move || win::set_clipboard(&args.str("text"))).await,
        "clip.send" => send_clipboard(panel).await,

        // processes and programs
        "procs.list" => value(move || system::process_list(russian)).await,
        "procs.info" => blocking(move || {
            system::process_info(&args.str("name"), russian)
                .ok_or(Failure::Say("The process has already ended.", "Процесс уже завершён."))
        }).await,
        "procs.kill" => value(move || {
            let name = args.str("name");
            let (ended, failed) = system::kill(&name);
            info!("Panel: ended {}: {} ok, {} failed", name, ended, failed);
            json!({"ok": ended, "fail": failed})
        }).await,
        "apps.list" => value(move || {
            apps::list(&config.shortcuts_dir, &args.str("query")).into_iter()
                .map(|a| json!({"name": a.name, "path": a.path.display().to_string(), "pinned": a.pinned}))
                .collect()
        }).await,
        "apps.launch" => done(move || win::open(&args.str("path"))).await,

        // the same commands as by voice
        "cmds.list" => value(move || command_groups(host.as_ref(), russian)).await,
        "cmds.run" => {
            let id = args.str("path");
            info!("Panel: command {}", id);
            done(move || {
                // sleep and shutdown have their own section with a confirmation
                if !listed_commands(host.as_ref()).iter().any(|c| c.id == id) {
                    return Err(format!("Command not found: {}", id));
                }
                host.run(&id, None)
            }).await
        }

        _ => return None,
    })
}

// ### FILES

fn time(at: Option<SystemTime>, russian: bool) -> String {
    let format = if russian { "%d.%m.%Y %H:%M" } else { "%Y-%m-%d %H:%M" };
    at.map(|t| chrono::DateTime::<chrono::Local>::from(t).format(format).to_string()).unwrap_or_default()
}

fn list_folder(path: &Path, show_hidden: bool, russian: bool) -> Answer {
    let entries = files::list_dir(path, show_hidden)?;
    let items: Vec<Value> = entries.iter().take(MAX_ITEMS).map(|e| json!({
        "name": e.name,
        "path": e.path.display().to_string(),
        "dir": e.is_dir,
        "size": e.size,
        "hsize": if e.is_dir { String::new() } else { system::size(e.size, russian) },
        "mtime": time(e.modified, russian),
        "icon": files::icon(&e.name, e.is_dir),
    })).collect();

    Ok(json!({
        "path": path.display().to_string(),
        "parent": path.parent().map(|p| p.display().to_string()),
        "name": files::name_of(path),
        "total": entries.len(),
        "items": items,
    }))
}

fn file_info(path: &Path, russian: bool) -> Answer {
    let meta = path.metadata()?;
    let (name, is_dir) = (files::name_of(path), meta.is_dir());
    Ok(json!({
        "path": path.display().to_string(),
        "name": name,
        "dir": is_dir,
        "size": meta.len(),
        "hsize": if is_dir { String::new() } else { system::size(meta.len(), russian) },
        "mtime": time(meta.modified().ok(), russian),
        "icon": files::icon(&name, is_dir),
        "big": !is_dir && meta.len() > files::TELEGRAM_LIMIT,
        "parent": search::parent(path),
    }))
}

async fn trash(path: PathBuf) -> Answer {
    // a drive has no parent
    if path.parent().is_none() {
        return Err(Failure::Say("A drive cannot be deleted.", "Диск удалить нельзя."));
    }
    blocking(move || {
        path.symlink_metadata()?;
        // the library sets up the thread in its own way, so it gets a separate one
        let result = std::thread::spawn(move || files::trash(&path)).join();
        result.unwrap_or_else(|_| Err("Could not delete".into())).map_err(Failure::Text)
    }).await?;
    info!("Panel: moved to the recycle bin");
    Ok(json!(true))
}

async fn send(panel: &Panel, data: Vec<u8>, name: &str, caption: &str) -> Answer {
    let owner = panel.store.load().owner_id;
    match panel.api.send_document(owner, data, name, caption).await {
        Ok(()) => Ok(json!(true)),
        Err(e) => Err(Failure::Text(format!("Telegram: {}", e))),
    }
}

fn path_caption(icon: &str, path: &Path) -> String {
    let path: String = path.display().to_string().chars().take(900).collect();
    format!("{} <code>{}</code>", icon, escape(&path))
}

async fn send_file(panel: &Panel, path: PathBuf) -> Answer {
    let file = path.clone();
    let data = blocking(move || {
        let meta = file.metadata()?;
        if meta.len() > files::TELEGRAM_LIMIT {
            return Err(Failure::Say(
                "The file is over 50 MB: Telegram will not take it. Try “Send ZIP”.",
                "Файл больше 50 МБ — Telegram его не примет. Попробуйте «Отправить ZIP».",
            ));
        }
        Ok(std::fs::read(&file)?)
    }).await?;
    send(panel, data, &files::name_of(&path), &path_caption("📄", &path)).await
}

async fn send_zip(panel: &Panel, path: PathBuf) -> Answer {
    let source = path.clone();
    let data = blocking(move || {
        source.metadata()?;
        files::zip(&source, files::TELEGRAM_LIMIT)?.ok_or(Failure::Say(
            "Even zipped it is over 50 MB, so Telegram will not take it.",
            "Даже в архиве больше 50 МБ — Telegram не пропустит.",
        ))
    }).await?;
    // the name of a drive is "C:\"
    let name = files::safe_name(&files::name_of(&path).replace(['\\', '/'], ""));
    send(panel, data, &format!("{}.zip", name), &path_caption("📦", &path)).await
}

// ### SEARCH

async fn search_start(panel: &Panel, args: Args) -> Answer {
    let query = args.str("query");
    if query.trim().is_empty() {
        return Err(Failure::Say("Type what to look for.", "Введите, что искать."));
    }
    let scope = args.str("scope");
    let roots = blocking(move || Ok::<_, Failure>(if scope.is_empty() {
        // personal files are what people look for
        dirs::home_dir().into_iter().chain(system::drive_roots()).collect()
    } else {
        vec![files::normalize(&scope)]
    })).await?;

    let id = format!("{:x}", rand::random::<u64>());
    let job = search::start(&query, roots);
    if let Some((_, old)) = panel.search.lock().replace((id.clone(), job)) {
        old.cancel();
    }
    Ok(json!({ "id": id }))
}

async fn search_poll(panel: &Panel, id: String) -> Answer {
    let job = panel.search.lock().as_ref().filter(|(i, _)| *i == id).map(|(_, job)| job.clone());
    let Some(job) = job else {
        return Err(Failure::Say("This search is over. Start a new one.", "Этот поиск завершён. Начните новый."));
    };
    value(move || {
        // before the results: whatever is found later goes to the next answer
        let done = job.done.load(Relaxed);
        let results = job.results.lock().clone();
        json!({
            "done": done,
            "scanned": job.scanned.load(Relaxed),
            "limit": search::LIMIT,
            "items": results.iter().map(|path| {
                let (name, is_dir) = (files::name_of(path), path.is_dir());
                json!({
                    "name": name, "path": path.display().to_string(), "dir": is_dir,
                    "parent": search::parent(path), "icon": files::icon(&name, is_dir),
                })
            }).collect::<Vec<_>>(),
        })
    }).await
}

// ### SCREEN

fn shrink(image: RgbImage, max_side: u32) -> RgbImage {
    let side = image.width().max(image.height());
    if side <= max_side {
        return image;
    }
    let scale = |size: u32| ((size as u64 * max_side as u64 / side as u64) as u32).max(1);
    image::imageops::thumbnail(&image, scale(image.width()), scale(image.height()))
}

pub async fn screen_jpeg(monitor: Option<usize>, full: bool) -> Result<Vec<u8>, Failure> {
    blocking(move || {
        let (max_side, quality) = if full { (3840, 85) } else { (1920, 72) };
        let image = shrink(win::screenshot(monitor)?, max_side);
        let mut jpeg = Vec::new();
        JpegEncoder::new_with_quality(&mut jpeg, quality).encode_image(&image).map_err(|e| e.to_string())?;
        Ok::<_, String>(jpeg)
    }).await
}

async fn send_screenshot(panel: &Panel, russian: bool) -> Answer {
    let png = blocking(|| {
        let mut png = Cursor::new(Vec::new());
        win::screenshot(None)?.write_to(&mut png, image::ImageFormat::Png).map_err(|e| e.to_string())?;
        Ok::<_, String>(png.into_inner())
    }).await?;
    send(panel, png, "screenshot.png", if russian { "🖥 Снимок экрана" } else { "🖥 Screenshot" }).await
}

// ### THE REST

async fn sound(change: impl FnOnce() -> Result<(), String> + Send + 'static) -> Answer {
    blocking(move || {
        change()?;
        win::volume()
    }).await.map(|(volume, muted)| json!({"volume": volume, "muted": muted}))
}

async fn power(host: Arc<dyn Host>, action: String) -> Answer {
    info!("Panel: power: {}", action);
    // the answer must reach the phone before the PC goes offline
    let later = |f: Box<dyn FnOnce() -> Result<(), String> + Send>| {
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(1500)).await;
            if let Err(e) = done(f).await {
                error!("Panel: power: {}", e.text(false));
            }
        });
        Ok(json!(true))
    };

    match action.as_str() {
        "lock" => done(win::lock).await,
        "monitor" => done(win::monitor_off).await,
        "t15" | "t30" | "t60" | "t120" => {
            let minutes: u32 = action[1..].parse().unwrap_or(60);
            done(move || host.shutdown(minutes * 60)).await
        }
        "cancel" => value(move || json!(host.cancel_shutdown())).await,
        "sleep" => later(Box::new(move || host.run(CMD_SLEEP, None))),
        "restart" => later(Box::new(move || host.restart())),
        "shutdown" => later(Box::new(move || host.shutdown(0))),
        _ => Err(Failure::Text("Unknown action".into())),
    }
}

async fn send_clipboard(panel: &Panel) -> Answer {
    let text = blocking(win::clipboard).await?;
    if text.is_empty() {
        return Err(Failure::Say("No text on the clipboard.", "В буфере нет текста."));
    }
    send(panel, text.into_bytes(), "clipboard.txt", "").await
}

async fn open_url(url: String) -> Answer {
    let url = url.trim().to_string();
    let lower = url.to_lowercase();
    let url = if lower.starts_with("http://") || lower.starts_with("https://") { url } else { format!("https://{}", url) };
    done(move || win::open(&url)).await
}

fn film(query: &str, russian: bool) -> Value {
    let encode = |text: &str| form_urlencoded::byte_serialize(text.as_bytes()).collect::<String>();
    let q = query.trim();
    let (site, url, trailer) = if russian {
        ("Кинопоиск", "https://www.kinopoisk.ru/index.php?kp_query=", "трейлер")
    } else {
        ("IMDb", "https://www.imdb.com/find/?q=", "trailer")
    };
    json!({
        "site": site,
        "url": format!("{}{}", url, encode(q)),
        "trailer": format!("https://www.youtube.com/results?search_query={}", encode(&format!("{} {}", q, trailer))),
    })
}

fn command_groups(host: &dyn Host, russian: bool) -> Value {
    let mut groups: Vec<(String, Vec<Value>)> = Vec::new();
    for command in listed_commands(host) {
        let item = json!({"label": command.title, "path": command.id});
        match groups.iter_mut().find(|(group, _)| *group == command.group) {
            Some((_, items)) => items.push(item),
            None => groups.push((command.group, vec![item])),
        }
    }
    groups.sort_by(|a, b| a.0.cmp(&b.0));
    json!({"groups": groups.iter()
        .map(|(group, items)| json!({"name": group_title(group, russian), "items": items}))
        .collect::<Vec<_>>()})
}
