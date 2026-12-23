use std::mem::size_of;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::time::Duration;

use image::{Rgb, RgbImage};
use serde_json::{json, Value};
use windows::core::{BOOL, HSTRING, PCWSTR};
use windows::Win32::Foundation::{FILETIME, HANDLE, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Media::Audio::{eConsole, eRender, Endpoints::IAudioEndpointVolume, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_APARTMENTTHREADED};
use windows::Win32::System::JobObjects::*;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::Shutdown::LockWorkStation;
use windows::Win32::System::Threading::GetSystemTimes;
use windows::Win32::UI::HiDpi::{SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::*;

use super::{Drive, Monitor};

type Result<T> = std::result::Result<T, String>;

fn text(e: windows::core::Error) -> String {
    e.message()
}

// sysinfo reads performance counters, which are slow and broken on some computers
pub fn cpu_usage() -> f64 {
    // (idle, all) for all cores together, kernel time includes idle time
    let times = || {
        let (mut idle, mut kernel, mut user) = Default::default();
        unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.ok()?;
        let ticks = |t: FILETIME| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
        Some((ticks(idle), ticks(kernel) + ticks(user)))
    };
    let usage = || {
        let before = times()?;
        std::thread::sleep(Duration::from_millis(400));
        let after = times()?;
        let (idle, all) = (after.0.checked_sub(before.0)?, after.1.checked_sub(before.1)?);
        (all > 0).then(|| (100.0 * (1.0 - idle as f64 / all as f64)).clamp(0.0, 100.0))
    };
    usage().unwrap_or(0.0)
}

// disks and flash drives. Network ones are skipped: they can hang for a minute when offline
pub fn drives() -> Vec<Drive> {
    const REMOVABLE: u32 = 2;
    const FIXED: u32 = 3;

    let letters = unsafe { GetLogicalDrives() };
    (0..26u8).filter(|i| letters & (1 << i) != 0).filter_map(|i| {
        let root = format!("{}:\\", (b'A' + i) as char);
        let path = HSTRING::from(&root);
        if ![REMOVABLE, FIXED].contains(&unsafe { GetDriveTypeW(&path) }) {
            return None;
        }

        // fails for an empty card reader
        let (mut free, mut total) = (0, 0);
        unsafe { GetDiskFreeSpaceExW(&path, Some(&mut free), Some(&mut total), None) }.ok()?;

        let mut label = [0; 261];
        let _ = unsafe { GetVolumeInformationW(&path, Some(&mut label), None, None, None, None) };
        let length = label.iter().position(|c| *c == 0).unwrap_or(0);
        Some(Drive { root: root.into(), label: String::from_utf16_lossy(&label[..length]), total, free })
    }).collect()
}

pub fn battery() -> Option<Value> {
    const NO_BATTERY: u8 = 128;
    const UNKNOWN: u8 = 255;

    let mut status = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut status) }.ok()?;
    if status.BatteryFlag == UNKNOWN || status.BatteryFlag & NO_BATTERY != 0 || status.BatteryLifePercent > 100 {
        return None;
    }
    Some(json!({"percent": status.BatteryLifePercent, "plugged": status.ACLineStatus == 1}))
}

// a file, a folder, a shortcut or a link, like a double click
pub fn open(what: &str) -> Result<()> {
    let folder = Path::new(what).parent().filter(|p| p.is_dir()).map(HSTRING::from).unwrap_or_default();
    let result = unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        ShellExecuteW(None, None, &HSTRING::from(what), None, &folder, SW_SHOWNORMAL)
    };
    // that is how ShellExecute reports success
    if result.0 as usize > 32 {
        Ok(())
    } else {
        Err(text(windows::core::Error::from_win32()))
    }
}

pub fn reveal(path: &Path) -> Result<()> {
    if path.is_dir() {
        return open(&path.to_string_lossy());
    }
    // explorer has its own rules for quotes
    std::process::Command::new("explorer.exe")
        .raw_arg(format!("/select,\"{}\"", path.display()))
        .spawn().map(|_| ()).map_err(|e| e.to_string())
}

// ### SCREEN

// without this Windows gives scaled coordinates and a blurry part of the screen
fn physical_pixels() {
    unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

unsafe extern "system" fn add_monitor(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
    let list = unsafe { &mut *(list.0 as *mut Vec<Monitor>) };
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    if unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
        let r = info.rcMonitor;
        list.push(Monitor {
            left: r.left,
            top: r.top,
            width: r.right - r.left,
            height: r.bottom - r.top,
            primary: info.dwFlags & MONITORINFOF_PRIMARY != 0,
        });
    }
    true.into()
}

// the primary one first, then from left to right
pub fn monitors() -> Vec<Monitor> {
    physical_pixels();
    let mut list: Vec<Monitor> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(add_monitor), LPARAM(&mut list as *mut _ as isize));
    }
    list.sort_by_key(|m| (!m.primary, m.left, m.top));
    list
}

// one monitor or all of them together
fn area(monitor: Option<usize>) -> Monitor {
    physical_pixels();
    if let Some(m) = monitor.and_then(|i| monitors().into_iter().nth(i)) {
        return m;
    }
    unsafe {
        Monitor {
            left: GetSystemMetrics(SM_XVIRTUALSCREEN),
            top: GetSystemMetrics(SM_YVIRTUALSCREEN),
            width: GetSystemMetrics(SM_CXVIRTUALSCREEN),
            height: GetSystemMetrics(SM_CYVIRTUALSCREEN),
            primary: false,
        }
    }
}

pub fn screenshot(monitor: Option<usize>) -> Result<RgbImage> {
    let area = area(monitor);
    let (width, height) = (area.width, area.height);
    if width <= 0 || height <= 0 {
        return Err("No screen".into());
    }

    let mut pixels = vec![0u8; width as usize * height as usize * 4];
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height, // from top to bottom
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };

    let copied = unsafe {
        let screen = GetDC(None);
        let memory = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, width, height);
        let old = SelectObject(memory, bitmap.into());

        let copied = BitBlt(memory, 0, 0, width, height, Some(screen), area.left, area.top, SRCCOPY | CAPTUREBLT);

        SelectObject(memory, old);
        let lines = GetDIBits(memory, bitmap, 0, height as u32, Some(pixels.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(memory);
        ReleaseDC(None, screen);
        copied.map(|_| lines)
    };
    // the lock screen and the admin prompt can not be captured
    if copied.map_err(text)? == 0 {
        return Err("Could not read the screen".into());
    }

    let mut image = RgbImage::from_fn(width as u32, height as u32, |x, y| {
        let i = (y as usize * width as usize + x as usize) * 4;
        Rgb([pixels[i + 2], pixels[i + 1], pixels[i]])
    });

    let mut cursor = POINT::default();
    if unsafe { GetCursorPos(&mut cursor) }.is_ok() {
        draw_cursor(&mut image, cursor.x - area.left, cursor.y - area.top);
    }
    Ok(image)
}

// a sight around the cursor: the cursor itself is not in the picture
fn draw_cursor(image: &mut RgbImage, x: i32, y: i32) {
    for dy in -22i32..=22 {
        for dx in -22i32..=22 {
            let distance = ((dx * dx + dy * dy) as f32).sqrt();
            let ring = (11.0..=14.5).contains(&distance);
            let cross = dx == 0 || dy == 0;
            let (px, py) = (x + dx, y + dy);
            if (ring || cross) && px >= 0 && py >= 0 && px < image.width() as i32 && py < image.height() as i32 {
                image.put_pixel(px as u32, py as u32, Rgb([0, 229, 255]));
            }
        }
    }
}

// ### MOUSE

fn set_cursor(x: i32, y: i32) -> Result<()> {
    unsafe { SetCursorPos(x, y) }.map_err(text)
}

// x and y are parts of the screenshot, from 0 to 1
pub fn mouse_to(x: f64, y: f64, monitor: Option<usize>) -> Result<()> {
    let area = area(monitor);
    let at = |part: f64, size: i32| (part.clamp(0.0, 1.0) * (size - 1) as f64).round() as i32;
    set_cursor(area.left + at(x, area.width), area.top + at(y, area.height))
}

pub fn mouse_move(dx: i32, dy: i32) -> Result<()> {
    physical_pixels();
    let mut at = POINT::default();
    unsafe { GetCursorPos(&mut at) }.map_err(text)?;
    set_cursor(at.x.saturating_add(dx), at.y.saturating_add(dy))
}

pub fn mouse_center() -> Result<()> {
    mouse_to(0.5, 0.5, Some(0))
}

fn mouse_input(flags: MOUSE_EVENT_FLAGS, data: i32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 { mi: MOUSEINPUT { dwFlags: flags, mouseData: data as u32, ..Default::default() } },
    }
}

pub fn mouse_click(right: bool, double: bool) -> Result<()> {
    let (down, up) = if right {
        (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP)
    } else {
        (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP)
    };
    let click = [mouse_input(down, 0), mouse_input(up, 0)];
    send(&click)?;
    if double {
        std::thread::sleep(Duration::from_millis(50));
        send(&click)?;
    }
    Ok(())
}

// 120 is one step of the wheel
pub fn mouse_scroll(amount: i32) -> Result<()> {
    send(&[mouse_input(MOUSEEVENTF_WHEEL, amount)])
}

// ### KEYBOARD

fn send(input: &[INPUT]) -> Result<()> {
    let sent = unsafe { SendInput(input, size_of::<INPUT>() as i32) };
    if sent as usize == input.len() {
        Ok(())
    } else {
        // windows of programs started as administrator do not accept input from ordinary ones
        Err("Windows did not accept the input".into())
    }
}

fn key_input(key: VIRTUAL_KEY, unicode: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: key, wScan: unicode, dwFlags: flags, ..Default::default() } },
    }
}

fn combination(keys: &[VIRTUAL_KEY]) -> Result<()> {
    let extended = |key: VIRTUAL_KEY| {
        let extended = [
            VK_UP, VK_DOWN, VK_LEFT, VK_RIGHT, VK_LWIN,
            VK_MEDIA_PLAY_PAUSE, VK_MEDIA_NEXT_TRACK, VK_MEDIA_PREV_TRACK,
        ];
        if extended.contains(&key) { KEYEVENTF_EXTENDEDKEY } else { KEYBD_EVENT_FLAGS(0) }
    };
    let down = keys.iter().map(|k| key_input(*k, 0, extended(*k)));
    let up = keys.iter().rev().map(|k| key_input(*k, 0, extended(*k) | KEYEVENTF_KEYUP));
    send(&down.chain(up).collect::<Vec<_>>())
}

pub fn press(id: &str) -> Result<()> {
    combination(match id {
        "alt_tab" => &[VK_MENU, VK_TAB],
        "win_d" => &[VK_LWIN, VK_D],
        "enter" => &[VK_RETURN],
        "esc" => &[VK_ESCAPE],
        "space" => &[VK_SPACE],
        "backspace" => &[VK_BACK],
        "copy" => &[VK_CONTROL, VK_C],
        "paste" => &[VK_CONTROL, VK_V],
        "undo" => &[VK_CONTROL, VK_Z],
        "select_all" => &[VK_CONTROL, VK_A],
        "close_tab" => &[VK_CONTROL, VK_W],
        "new_tab" => &[VK_CONTROL, VK_T],
        "alt_f4" => &[VK_MENU, VK_F4],
        "win" => &[VK_LWIN],
        "taskmgr" => &[VK_CONTROL, VK_SHIFT, VK_ESCAPE],
        "up" => &[VK_UP],
        "down" => &[VK_DOWN],
        "left" => &[VK_LEFT],
        "right" => &[VK_RIGHT],
        "f5" => &[VK_F5],
        "f11" => &[VK_F11],
        "play" => &[VK_MEDIA_PLAY_PAUSE],
        "next" => &[VK_MEDIA_NEXT_TRACK],
        "prev" => &[VK_MEDIA_PREV_TRACK],
        _ => return Err("Unknown key".into()),
    })
}

// any language, whatever the keyboard layout is
pub fn type_text(text: &str) -> Result<()> {
    for c in text.chars().filter(|c| *c != '\r') {
        if c == '\n' {
            combination(&[VK_RETURN])?;
        } else {
            for unit in c.encode_utf16(&mut [0; 2]) {
                send(&[
                    key_input(VIRTUAL_KEY(0), *unit, KEYEVENTF_UNICODE),
                    key_input(VIRTUAL_KEY(0), *unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP),
                ])?;
            }
        }
        // slow programs lose letters without a pause
        std::thread::sleep(Duration::from_millis(3));
    }
    Ok(())
}

// ### SOUND

fn speakers() -> Result<IAudioEndpointVolume> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(text)?;
        let device = devices.GetDefaultAudioEndpoint(eRender, eConsole).map_err(text)?;
        device.Activate(CLSCTX_ALL, None).map_err(text)
    }
}

pub fn volume() -> Result<(u32, bool)> {
    let speakers = speakers()?;
    let level = unsafe { speakers.GetMasterVolumeLevelScalar() }.map_err(text)?;
    let muted = unsafe { speakers.GetMute() }.map_err(text)?.as_bool();
    Ok(((level * 100.0).round() as u32, muted))
}

pub fn set_volume(percent: u32) -> Result<()> {
    let speakers = speakers()?;
    let percent = percent.min(100);
    unsafe {
        speakers.SetMasterVolumeLevelScalar(percent as f32 / 100.0, std::ptr::null()).map_err(text)?;
        if percent > 0 {
            speakers.SetMute(false, std::ptr::null()).map_err(text)?;
        }
    }
    Ok(())
}

pub fn toggle_mute() -> Result<()> {
    let speakers = speakers()?;
    unsafe {
        let muted = speakers.GetMute().map_err(text)?.as_bool();
        speakers.SetMute(!muted, std::ptr::null()).map_err(text)
    }
}

// ### POWER

pub fn lock() -> Result<()> {
    unsafe { LockWorkStation() }.map_err(text)
}

pub fn monitor_off() -> Result<()> {
    const OFF: LPARAM = LPARAM(2);
    unsafe { PostMessageW(Some(HWND_BROADCAST), WM_SYSCOMMAND, WPARAM(SC_MONITORPOWER as usize), OFF) }.map_err(text)
}

// ### CLIPBOARD

pub fn clipboard() -> Result<String> {
    match arboard::Clipboard::new().and_then(|mut c| c.get_text()) {
        // empty or a picture
        Err(arboard::Error::ContentNotAvailable) => Ok(String::new()),
        other => other.map_err(|e| e.to_string()),
    }
}

pub fn set_clipboard(text: &str) -> Result<()> {
    arboard::Clipboard::new().and_then(|mut c| c.set_text(text)).map_err(|e| e.to_string())
}

// ### PROCESSES

// Windows ends the child even if the assistant is killed
pub struct KillOnExit(HANDLE);

unsafe impl Send for KillOnExit {}

impl KillOnExit {
    pub fn new(child: &tokio::process::Child) -> Option<Self> {
        let limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION {
            BasicLimitInformation: JOBOBJECT_BASIC_LIMIT_INFORMATION {
                LimitFlags: JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            let job = Self(CreateJobObjectW(None, PCWSTR::null()).ok()?);
            SetInformationJobObject(
                job.0,
                JobObjectExtendedLimitInformation,
                (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            ).ok()?;
            AssignProcessToJobObject(job.0, HANDLE(child.raw_handle()?)).ok()?;
            Some(job)
        }
    }
}

impl Drop for KillOnExit {
    fn drop(&mut self) {
        let _ = unsafe { windows::Win32::Foundation::CloseHandle(self.0) };
    }
}

// they touch the real screen, mouse and clipboard, so they run only when asked:
// cargo test -p jarvis-telegram -- --ignored --test-threads=1
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore]
    fn screenshot_has_the_size_of_the_monitor() {
        let main = &monitors()[0];
        assert!(main.primary);
        let image = screenshot(Some(0)).unwrap();
        assert_eq!((image.width() as i32, image.height() as i32), (main.width, main.height));
    }

    #[test]
    #[ignore]
    fn cursor_goes_where_it_is_told() {
        let position = || {
            let mut at = POINT::default();
            unsafe { GetCursorPos(&mut at) }.unwrap();
            (at.x, at.y)
        };
        let main = &monitors()[0];
        mouse_to(0.0, 0.0, Some(0)).unwrap();
        assert_eq!(position(), (main.left, main.top));
        mouse_move(30, 40).unwrap();
        assert_eq!(position(), (main.left + 30, main.top + 40));
    }

    #[test]
    #[ignore]
    fn clipboard_keeps_the_text() {
        set_clipboard("Привет 👋").unwrap();
        assert_eq!(clipboard().unwrap(), "Привет 👋");
    }

    #[test]
    #[ignore]
    fn volume_is_set() {
        let (before, muted) = volume().unwrap();
        set_volume(30).unwrap();
        assert_eq!(volume().unwrap(), (30, false));
        toggle_mute().unwrap();
        assert!(volume().unwrap().1);
        set_volume(before.max(1)).unwrap();
        if muted {
            toggle_mute().unwrap();
        }
    }
}
