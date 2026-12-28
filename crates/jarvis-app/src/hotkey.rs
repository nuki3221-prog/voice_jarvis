// The keys that call him without the name. JARVIS_HOTKEY: "Ctrl+Alt+J", empty or absent: no such keys

use std::sync::atomic::{AtomicBool, Ordering};

static PRESSED: AtomicBool = AtomicBool::new(false);

// true once for every press
pub fn pressed() -> bool {
    PRESSED.swap(false, Ordering::SeqCst)
}

pub fn start() {
    let Some(text) = std::env::var("JARVIS_HOTKEY").ok().filter(|t| !t.trim().is_empty()) else { return };
    match parse(&text) {
        Some(keys) => { std::thread::spawn(move || wait(&text, keys)); }
        None => warn!("Not a hotkey: {}", text),
    }
}

const ALT: u32 = 1;
const CTRL: u32 = 2;
const SHIFT: u32 = 4;
const WIN: u32 = 8;

// (modifiers, key) as Windows wants them. One key alone would be taken away from every program, except F13-F24
fn parse(text: &str) -> Option<(u32, u32)> {
    let mut modifiers = 0;
    let mut key = None;
    for part in text.split('+').map(|p| p.trim().to_uppercase()) {
        match part.as_str() {
            "CTRL" => modifiers |= CTRL,
            "ALT" => modifiers |= ALT,
            "SHIFT" => modifiers |= SHIFT,
            "WIN" => modifiers |= WIN,
            _ if key.is_some() => return None,
            "SPACE" => key = Some(0x20),
            "PAUSE" => key = Some(0x13),
            "INSERT" => key = Some(0x2D),
            one if one.len() == 1 && one.as_bytes()[0].is_ascii_alphanumeric() => key = Some(u32::from(one.as_bytes()[0])),
            f => key = Some(0x6F + f.strip_prefix('F')?.parse::<u32>().ok().filter(|n| (1..=24).contains(n))?),
        }
    }
    let key = key?;
    (modifiers & !SHIFT != 0 || key >= 0x7C).then_some((modifiers, key))
}

#[cfg(windows)]
fn wait(text: &str, (modifiers, key): (u32, u32)) {
    use winapi::um::winuser::{GetMessageW, RegisterHotKey, WM_HOTKEY};
    const NO_REPEAT: u32 = 0x4000;
    unsafe {
        if RegisterHotKey(std::ptr::null_mut(), 1, modifiers | NO_REPEAT, key) == 0 {
            warn!("{} is already used by another program", text);
            return;
        }
        info!("Press {} to call without the name", text);
        let mut message = std::mem::zeroed();
        while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
            if message.message == WM_HOTKEY {
                PRESSED.store(true, Ordering::SeqCst);
            }
        }
    }
}

#[cfg(not(windows))]
fn wait(_: &str, _: (u32, u32)) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys() {
        assert_eq!(parse("Ctrl+Alt+J"), Some((CTRL | ALT, 0x4A)));
        assert_eq!(parse("win + space"), Some((WIN, 0x20)));
        assert_eq!(parse("F13"), Some((0, 0x7C)));
        assert_eq!(parse("Ctrl+F1"), Some((CTRL, 0x70)));
        for bad in ["J", "Shift+J", "F1", "Ctrl", "Ctrl+J+K", "Ctrl+Ы", "Ctrl+F25", "чай"] {
            assert_eq!(parse(bad), None, "{}", bad);
        }
    }
}
