use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use serde_json::{json, Value};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

// nobody needs to see (and end) these
const SYSTEM: &[&str] = &[
    "system", "system idle process", "registry", "smss.exe", "csrss.exe", "wininit.exe", "services.exe",
    "lsass.exe", "winlogon.exe", "svchost.exe", "fontdrvhost.exe", "dwm.exe", "memory compression",
    "sihost.exe", "ctfmon.exe", "conhost.exe", "runtimebroker.exe", "searchindexer.exe", "spoolsv.exe",
    "taskhostw.exe", "dllhost.exe", "wudfhost.exe", "audiodg.exe", "securityhealthservice.exe",
    "msmpeng.exe", "nissrv.exe", "smartscreen.exe", "startmenuexperiencehost.exe", "shellexperiencehost.exe",
    "textinputhost.exe", "searchhost.exe", "lockapp.exe", "applicationframehost.exe", "systemsettings.exe",
    "useroobebroker.exe", "widgets.exe", "widgetservice.exe", "explorer.exe",
];

pub fn dash(russian: bool) -> Value {
    let mut system = System::new();
    system.refresh_memory();

    let (used, total) = (system.used_memory(), system.total_memory());
    json!({
        "host": System::host_name().unwrap_or_default(),
        "user": std::env::var("USERNAME").or_else(|_| std::env::var("USER")).unwrap_or_default(),
        "os": System::long_os_version().unwrap_or_default(),
        "cpu": super::win::cpu_usage().round(),
        "cores": cores(),
        "ram": percent(used, total),
        "ram_used": size(used, russian),
        "ram_total": size(total, russian),
        "uptime": duration(System::uptime(), russian),
        "battery": super::win::battery(),
        "drives": drives(russian),
    })
}

fn cores() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get())
}

pub fn drives(russian: bool) -> Vec<Value> {
    super::win::drives().iter().map(|d| json!({
        "root": d.root.display().to_string(),
        "label": d.label,
        "percent": percent(d.total.saturating_sub(d.free), d.total),
        "free": size(d.free, russian),
        "total": size(d.total, russian),
    })).collect()
}

pub fn drive_roots() -> Vec<PathBuf> {
    super::win::drives().into_iter().map(|d| d.root).collect()
}

fn percent(part: u64, total: u64) -> f64 {
    if total == 0 { 0.0 } else { (part as f64 / total as f64 * 1000.0).round() / 10.0 }
}

pub fn size(bytes: u64, russian: bool) -> String {
    let units = if russian { ["Б", "КБ", "МБ", "ГБ", "ТБ"] } else { ["B", "KB", "MB", "GB", "TB"] };
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < units.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    let digits = if unit < 2 { 0 } else { 1 };
    format!("{:.*} {}", digits, value, units[unit])
}

fn duration(seconds: u64, russian: bool) -> String {
    let (d, h, m) = (seconds / 86400, seconds / 3600 % 24, seconds / 60 % 60);
    let units = if russian { [" д", " ч", " мин"] } else { ["d", "h", "m"] };

    let mut parts = Vec::new();
    if d > 0 {
        parts.push(format!("{}{}", d, units[0]));
    }
    if h > 0 || d > 0 {
        parts.push(format!("{}{}", h, units[1]));
    }
    parts.push(format!("{}{}", m, units[2]));
    parts.join(" ")
}

// ### PROCESSES

struct Group {
    name: String,
    count: usize,
    memory: u64,
    cpu: f32,
}

fn processes(system: &mut System) {
    let what = ProcessRefreshKind::nothing().with_memory().with_cpu()
        .with_user(UpdateKind::OnlyIfNotSet)
        .without_tasks();
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, what);
}

// programs of the user, processes with the same name together
fn groups(system: &System) -> Vec<Group> {
    let me = sysinfo::get_current_pid().ok();
    let mut groups: HashMap<String, Group> = HashMap::new();

    for (pid, process) in system.processes() {
        let name = process.name().to_string_lossy().to_string();
        let key = name.to_lowercase();
        // without rights the owner of a system process is unknown
        if name.is_empty() || Some(*pid) == me || process.user_id().is_none() || SYSTEM.contains(&key.as_str()) {
            continue;
        }
        let group = groups.entry(key).or_insert(Group { name, count: 0, memory: 0, cpu: 0.0 });
        group.count += 1;
        group.memory += process.memory();
        group.cpu += process.cpu_usage();
    }

    let mut groups: Vec<Group> = groups.into_values().collect();
    groups.sort_by(|a, b| b.memory.cmp(&a.memory));
    groups
}

pub fn process_list(russian: bool) -> Value {
    let mut system = System::new();
    processes(&mut system);
    let groups = groups(&system);
    let total: u64 = groups.iter().map(|g| g.memory).sum();

    json!({
        "total": size(total, russian),
        "items": groups.iter().map(|g| json!({
            "name": g.name, "count": g.count, "mem": size(g.memory, russian), "share": percent(g.memory, total),
        })).collect::<Vec<_>>(),
    })
}

pub fn process_info(name: &str, russian: bool) -> Option<Value> {
    let mut system = System::new();
    processes(&mut system);
    std::thread::sleep(Duration::from_millis(500));
    processes(&mut system);

    let cores = cores() as f32;
    groups(&system).into_iter().find(|g| g.name.eq_ignore_ascii_case(name)).map(|g| json!({
        "name": g.name, "count": g.count, "mem": size(g.memory, russian), "cpu": (g.cpu / cores).round(),
    }))
}

// only what the list shows. Returns (ended, failed)
pub fn kill(name: &str) -> (usize, usize) {
    let mut system = System::new();
    processes(&mut system);
    if !groups(&system).iter().any(|g| g.name.eq_ignore_ascii_case(name)) {
        return (0, 0);
    }

    let me = sysinfo::get_current_pid().ok();
    let (mut ended, mut failed) = (0, 0);
    for (pid, process) in system.processes() {
        if Some(*pid) != me && process.name().to_string_lossy().eq_ignore_ascii_case(name) {
            if process.kill() { ended += 1 } else { failed += 1 }
        }
    }
    (ended, failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn human_values() {
        assert_eq!(size(512, true), "512 Б");
        assert_eq!(size(1536 * 1024 * 1024, false), "1.5 GB");
        assert_eq!(duration(90061, true), "1 д 1 ч 1 мин");
        assert_eq!(duration(59, false), "0m");
    }

    #[test]
    fn jarvis_does_not_end_itself() {
        let exe = std::env::current_exe().unwrap();
        let name = exe.file_name().unwrap().to_string_lossy();
        assert_eq!(kill(&name), (0, 0));
        assert_eq!(kill("no-such-process.exe"), (0, 0));
    }
}
