// The assistant controls only Windows. This keeps the rest working on other systems

use std::path::Path;

use serde_json::Value;

use super::{Drive, Monitor};

type Result<T> = std::result::Result<T, String>;

fn no<T>() -> Result<T> {
    Err("Works only on Windows".into())
}

pub fn cpu_usage() -> f64 {
    let mut system = sysinfo::System::new();
    system.refresh_cpu_usage();
    std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
    system.refresh_cpu_usage();
    system.global_cpu_usage() as f64
}

pub fn drives() -> Vec<Drive> {
    sysinfo::Disks::new_with_refreshed_list().iter().map(|d| Drive {
        root: d.mount_point().to_path_buf(),
        label: d.name().to_string_lossy().to_string(),
        total: d.total_space(),
        free: d.available_space(),
    }).collect()
}

pub fn battery() -> Option<Value> { None }
pub fn open(_: &str) -> Result<()> { no() }
pub fn reveal(_: &Path) -> Result<()> { no() }
pub fn monitors() -> Vec<Monitor> { Vec::new() }
pub fn screenshot(_: Option<usize>) -> Result<image::RgbImage> { no() }
pub fn mouse_to(_: f64, _: f64, _: Option<usize>) -> Result<()> { no() }
pub fn mouse_move(_: i32, _: i32) -> Result<()> { no() }
pub fn mouse_center() -> Result<()> { no() }
pub fn mouse_click(_: bool, _: bool) -> Result<()> { no() }
pub fn mouse_scroll(_: i32) -> Result<()> { no() }
pub fn press(_: &str) -> Result<()> { no() }
pub fn type_text(_: &str) -> Result<()> { no() }
pub fn volume() -> Result<(u32, bool)> { no() }
pub fn set_volume(_: u32) -> Result<()> { no() }
pub fn toggle_mute() -> Result<()> { no() }
pub fn lock() -> Result<()> { no() }
pub fn monitor_off() -> Result<()> { no() }
pub fn clipboard() -> Result<String> { no() }
pub fn set_clipboard(_: &str) -> Result<()> { no() }

pub struct KillOnExit;

impl KillOnExit {
    pub fn new(_: &tokio::process::Child) -> Option<Self> { None }
}
