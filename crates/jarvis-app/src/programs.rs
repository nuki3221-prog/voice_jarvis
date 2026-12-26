// "закрой киберпанк": finds the program among the open windows and closes it the way
// the cross in the corner does, so it can still offer to save the work

use jarvis_core::commands::names::{self, Closing};

use crate::brain;

#[derive(Debug, Clone)]
pub struct Program {
    // everything it may be called: the file, the description, the title, the folder of the game
    pub names: Vec<String>,
    // for the person
    pub label: String,
    pid: u32,
    windows: Vec<usize>,
    game: bool,
    whole_screen: bool,
}

// sure: the words are enough, no guesses
pub fn by_words(closing: &Closing) -> Vec<Program> {
    let mut open = open();
    let found = if closing.any_game {
        let mut games: Vec<usize> = (0..open.len()).filter(|i| open[*i].game).collect();
        if games.len() > 1 {
            games.retain(|i| open[*i].whole_screen);
        }
        if games.len() == 1 { games } else { Vec::new() }
    } else {
        names::choose(&closing.name, &open.iter().map(|p| p.names.clone()).collect::<Vec<_>>())
    };
    found.into_iter().rev().map(|i| open.remove(i)).collect()
}

pub fn by_meaning(text: &str, closing: &Closing) -> Option<Program> {
    let mut open = open();
    open.retain(|program| program.game || !closing.any_game);
    let chosen = brain::choose_open(text, &open.iter().map(|p| p.label.clone()).collect::<Vec<_>>())?;
    Some(open.remove(chosen))
}

#[cfg(windows)]
pub use win::{close, open};

#[cfg(not(windows))]
pub fn open() -> Vec<Program> { Vec::new() }
#[cfg(not(windows))]
pub fn close(_: &Program) -> Result<(), String> { Err("Windows only".into()) }

// "report.docx - Word" -> "Word". A page or a document is not the name of a program
#[cfg_attr(not(windows), allow(dead_code))]
fn title_name(title: &str) -> &str {
    title.rsplit([" - ", " – ", " — ", " | "].iter().find(|s| title.contains(*s)).copied().unwrap_or("\n")).next().unwrap_or(title).trim()
}

// "D:\SteamLibrary\steamapps\common\Among Us\Among Us.exe" -> "Among Us"
#[cfg_attr(not(windows), allow(dead_code))]
fn game_folder(path: &str) -> Option<&str> {
    let lower = path.to_ascii_lowercase();
    ["\\steamapps\\common\\", "\\epic games\\", "\\gog games\\", "\\xboxgames\\"].iter()
        .find_map(|store| lower.find(store).map(|at| at + store.len()))
        .and_then(|at| path.get(at..))
        .and_then(|rest| rest.split_once('\\'))
        .map(|(folder, _)| folder)
        .filter(|folder| !folder.eq_ignore_ascii_case("launcher"))
}

#[cfg(windows)]
mod win {
    use std::collections::HashMap;
    use std::time::Duration;

    use winapi::shared::{minwindef::{BOOL, DWORD, LPARAM, TRUE}, windef::HWND, winerror::ERROR_ACCESS_DENIED};
    use winapi::um::{dwmapi::{DwmGetWindowAttribute, DWMWA_CLOAKED}, errhandlingapi::GetLastError, handleapi::CloseHandle,
        processthreadsapi::{OpenProcess, TerminateProcess}, synchapi::WaitForSingleObject,
        winbase::QueryFullProcessImageNameW, winnt::{PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE, SYNCHRONIZE},
        winuser::*, winver::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW}};

    use super::{game_folder, title_name, Program};

    // parts of Windows and of Jarvis himself
    const NOT_PROGRAMS: &[&str] = &["explorer", "textinputhost", "searchhost", "startmenuexperiencehost", "shellexperiencehost", "lockapp",
        "nvidia overlay", "jarvis", "jarvis-voice", "jarvissensor", "autohotkeyu64", "llama-server", "msedgewebview2"];
    // the titles there are pages and chats, not the name of the program
    const OTHER_TITLES: &[&str] = &["chrome", "opera", "firefox", "msedge", "browser", "brave", "vivaldi",
        "telegram", "discord", "viber", "whatsapp", "signal", "skype", "slack", "teams"];
    // sold in Steam, but there is work in them that can be lost
    const NOT_GAMES: &[&str] = &["blender", "substance", "painter", "designer", "sampler", "krita", "aseprite", "maker", "wallpaper", "engine", "unity", "godot", "obs", "icons", "tray", "overlay", "dsx", "soundpad", "vr"];
    const STORE_FRAME: &str = "applicationframehost";

    extern "system" fn collect(window: HWND, list: LPARAM) -> BOOL {
        // SAFETY: `list` is the vector given to EnumWindows, which calls this only while it runs
        unsafe { (*(list as *mut Vec<HWND>)).push(window) };
        TRUE
    }

    fn text(buffer: &[u16]) -> String {
        let end = buffer.iter().position(|c| *c == 0).unwrap_or(buffer.len());
        String::from_utf16_lossy(&buffer[..end])
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(Some(0)).collect()
    }

    fn title(window: HWND) -> String {
        let mut buffer = [0u16; 512];
        let length = unsafe { GetWindowTextW(window, buffer.as_mut_ptr(), buffer.len() as i32) };
        text(&buffer[..length.max(0) as usize])
    }

    fn style(window: HWND, index: i32) -> DWORD {
        unsafe { GetWindowLongW(window, index) as DWORD }
    }

    // a window from the taskbar
    fn is_program(window: HWND) -> bool {
        let mut cloaked: DWORD = 0;
        unsafe {
            IsWindowVisible(window) != 0
                && GetWindow(window, GW_OWNER).is_null()
                && style(window, GWL_EXSTYLE) & WS_EX_TOOLWINDOW == 0
                // sleeping Store apps have windows that nobody sees
                && (DwmGetWindowAttribute(window, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut _, 4) != 0 || cloaked == 0)
        }
    }

    // a maximized window leaves the taskbar and has a frame, a game does not
    fn whole_screen(window: HWND) -> bool {
        unsafe {
            if IsIconic(window) != 0 {
                return style(window, GWL_STYLE) & WS_CAPTION != WS_CAPTION;
            }
            let mut place = std::mem::zeroed();
            let mut monitor: MONITORINFO = std::mem::zeroed();
            monitor.cbSize = std::mem::size_of::<MONITORINFO>() as DWORD;
            let screen = &monitor.rcMonitor as *const _;
            let found = GetWindowRect(window, &mut place) != 0
                && GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST), &mut monitor) != 0;
            found && EqualRect(&place, screen) != 0
        }
    }

    fn path(pid: u32) -> Option<String> {
        unsafe {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if process.is_null() {
                return None;
            }
            let mut buffer = [0u16; 1024];
            let mut length = buffer.len() as DWORD;
            let ok = QueryFullProcessImageNameW(process, 0, buffer.as_mut_ptr(), &mut length) != 0;
            CloseHandle(process);
            ok.then(|| text(&buffer[..length as usize]))
        }
    }

    // "Google Chrome" for chrome.exe
    fn description(path: &str) -> Option<String> {
        let file = wide(path);
        unsafe {
            let size = GetFileVersionInfoSizeW(file.as_ptr(), std::ptr::null_mut());
            if size == 0 {
                return None;
            }
            let mut data = vec![0u8; size as usize];
            if GetFileVersionInfoW(file.as_ptr(), 0, size, data.as_mut_ptr() as *mut _) == 0 {
                return None;
            }
            let query = |name: &str| {
                let (mut value, mut length) = (std::ptr::null_mut(), 0u32);
                let found = VerQueryValueW(data.as_ptr() as *const _, wide(name).as_ptr(), &mut value, &mut length) != 0;
                (found && !value.is_null() && length > 0).then_some((value, length))
            };
            let (languages, bytes) = query("\\VarFileInfo\\Translation")?;
            if bytes < 4 {
                return None;
            }
            let language = std::ptr::read_unaligned(languages as *const [u16; 2]);
            let (value, length) = query(&format!("\\StringFileInfo\\{:04x}{:04x}\\FileDescription", language[0], language[1]))?;
            Some(text(std::slice::from_raw_parts(value as *const u16, length as usize)).trim().to_string()).filter(|d| !d.is_empty())
        }
    }

    pub fn open() -> Vec<Program> {
        let mut windows: Vec<HWND> = Vec::new();
        // SAFETY: the callback gets the vector that lives until the end of the call
        unsafe { EnumWindows(Some(collect), &mut windows as *mut _ as LPARAM) };

        let mut found: Vec<Program> = Vec::new();
        let mut known: HashMap<String, usize> = HashMap::new();
        for window in windows.into_iter().filter(|w| is_program(*w)) {
            let title = title(window);
            let mut pid = 0;
            unsafe { GetWindowThreadProcessId(window, &mut pid) };
            if title.is_empty() || pid == std::process::id() {
                continue;
            }
            let path = path(pid).unwrap_or_default();
            let file = path.rsplit('\\').next().unwrap_or_default();
            let file = file.strip_suffix(".exe").or_else(|| file.strip_suffix(".EXE")).unwrap_or(file).to_string();
            let lower = file.to_lowercase();
            if NOT_PROGRAMS.contains(&lower.as_str()) {
                continue;
            }
            // all Store apps are drawn by one process, their windows are different programs
            let store = lower == STORE_FRAME || path.is_empty();
            if let Some(i) = known.get(&path).filter(|_| !store) {
                found[*i].windows.push(window as usize);
                continue;
            }

            let folder = game_folder(&path);
            let short = title_name(&title);
            let mut names = Vec::new();
            if !store {
                names.push(file.clone());
                // a long description is a story about the program
                names.extend(description(&path).filter(|d| d.split_whitespace().count() <= 5));
            }
            if !OTHER_TITLES.iter().any(|b| lower.contains(b)) {
                names.push(short.to_string());
            }
            names.extend(folder.map(str::to_string));

            let label = folder.map(|_| short.to_string()).or_else(|| names.get(1).cloned()).or_else(|| names.first().cloned()).unwrap_or_default();
            let game = folder.is_some()
                && !NOT_GAMES.iter().any(|tool| lower.contains(tool) || folder.is_some_and(|f| f.to_lowercase().contains(tool)));
            if !store {
                known.insert(path.clone(), found.len());
            }
            found.push(Program { names, label, pid, windows: vec![window as usize], game, whole_screen: whole_screen(window) });
        }
        found
    }

    // A game on the whole screen that does not want to leave is stopped. Everything else is only asked:
    // it may have a question about the work that is not saved
    const PATIENCE_MS: DWORD = 5000;

    pub fn close(program: &Program) -> Result<(), String> {
        let hung = program.windows.iter().all(|w| unsafe { IsHungAppWindow(*w as HWND) } != 0);
        let stop = program.game && program.whole_screen;
        if hung && !stop {
            return Err(format!("{} не отвечает", program.label));
        }
        // opened before the request: the number of the process may be given to another one later
        let process = if stop { unsafe { OpenProcess(PROCESS_TERMINATE | SYNCHRONIZE, 0, program.pid) } } else { std::ptr::null_mut() };

        let mut refused = true;
        for window in &program.windows {
            unsafe {
                if PostMessageW(*window as HWND, WM_CLOSE, 0, 0) != 0 || GetLastError() != ERROR_ACCESS_DENIED {
                    refused = false;
                }
            }
        }
        if process.is_null() {
            return if refused { Err(format!("{} запущена от администратора, Windows не даёт её закрыть", program.label)) } else { Ok(()) };
        }
        let (process, label) = (process as usize, program.label.clone());
        std::thread::spawn(move || unsafe {
            if WaitForSingleObject(process as *mut _, PATIENCE_MS) != 0 {
                info!("{} did not close itself", label);
                TerminateProcess(process as *mut _, 0);
                std::thread::sleep(Duration::from_millis(100));
            }
            CloseHandle(process as *mut _);
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{game_folder, title_name};

    #[test]
    fn names_of_programs() {
        assert_eq!(title_name("report.docx - Word"), "Word");
        assert_eq!(title_name("Among Us"), "Among Us");
        assert_eq!(title_name("jarvis – main.rs – RustRover"), "RustRover");
        assert_eq!(game_folder("D:\\SteamLibrary\\steamapps\\common\\Among Us\\Among Us.exe"), Some("Among Us"));
        assert_eq!(game_folder("C:\\Program Files\\Epic Games\\Launcher\\x.exe"), None);
        assert_eq!(game_folder("C:\\Windows\\notepad.exe"), None);
    }
}
