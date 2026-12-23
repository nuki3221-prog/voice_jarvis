// Programs: Start menu shortcuts and the user's own shortcuts folder

use std::collections::HashMap;
use std::path::{Path, PathBuf};

const SKIP_WORDS: &[&str] = &[
    "uninstall", "удал", "readme", "help", "справк", "license", "лиценз", "documentation", "website",
];

pub struct App {
    pub name: String,
    pub path: PathBuf,
    pub pinned: bool,
}

pub fn list(shortcuts: &str, query: &str) -> Vec<App> {
    let mut found = HashMap::new();
    for var in ["ProgramData", "AppData"] {
        if let Ok(root) = std::env::var(var) {
            scan(&Path::new(&root).join(r"Microsoft\Windows\Start Menu\Programs"), false, 0, &mut found);
        }
    }
    if !shortcuts.is_empty() {
        scan(Path::new(shortcuts), true, 0, &mut found);
    }

    let query = query.trim().to_lowercase();
    let mut apps: Vec<App> = found.into_values().filter(|a| a.name.to_lowercase().contains(&query)).collect();
    apps.sort_by_cached_key(|a| (!a.pinned, a.name.to_lowercase()));
    apps
}

fn scan(folder: &Path, pinned: bool, depth: usize, found: &mut HashMap<String, App>) {
    let Ok(entries) = std::fs::read_dir(folder) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if depth < 5 {
                scan(&path, pinned, depth + 1, found);
            }
            continue;
        }

        let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        if !["lnk", "exe", "url", "bat", "cmd"].contains(&ext.as_str()) {
            continue;
        }
        let stem = path.file_stem().unwrap_or_default().to_string_lossy().to_string();
        let key = stem.to_lowercase();
        if !pinned && (found.contains_key(&key) || SKIP_WORDS.iter().any(|w| key.contains(w))) {
            continue;
        }
        let name = stem.replace(" - Ярлык", "").replace(" - Shortcut", "");
        found.insert(key, App { name, path, pinned });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_shortcuts() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["Игра - Ярлык.lnk", "notes.txt", "Browser.url"] {
            std::fs::write(dir.path().join(name), "").unwrap();
        }
        let apps = list(dir.path().to_str().unwrap(), "");
        let own: Vec<&str> = apps.iter().filter(|a| a.pinned).map(|a| a.name.as_str()).collect();
        assert_eq!(own, ["Browser", "Игра"]);
        assert_eq!(list(dir.path().to_str().unwrap(), "игр").iter().filter(|a| a.pinned).count(), 1);
    }
}
