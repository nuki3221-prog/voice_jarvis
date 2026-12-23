// What the panel can do with the computer. Everything here blocks

pub mod apps;
pub mod files;
pub mod search;
pub mod system;

#[cfg(windows)]
#[path = "win.rs"]
pub mod win;
#[cfg(not(windows))]
#[path = "other.rs"]
pub mod win;

pub struct Drive {
    pub root: std::path::PathBuf,
    pub label: String,
    pub total: u64,
    pub free: u64,
}

pub struct Monitor {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
    pub primary: bool,
}
