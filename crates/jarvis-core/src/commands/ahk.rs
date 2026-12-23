// AutoHotkey commands: runs a compiled .exe, or an .ahk source through AutoHotkey v1

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Child;

use crate::APP_DIR;

const INTERPRETERS: &[&str] = &["AutoHotkeyU64.exe", "AutoHotkeyU32.exe", "AutoHotkey.exe"];

pub fn execute(cmd_path: &Path, script: &str, args: &[String]) -> Result<Child, String> {
    let target = resolve_target(cmd_path, script)
        .ok_or_else(|| format!("AHK script not found: {}", cmd_path.join(script).display()))?;

    let result = if is_source(&target) {
        let interpreter = find_interpreter(&search_dirs()).ok_or(
            "AutoHotkey v1 not found. Install AutoHotkey 1.1 or put AutoHotkeyU64.exe into resources/ahk",
        )?;

        let mut full_args = vec![target.to_string_lossy().to_string()];
        full_args.extend_from_slice(args);
        super::execute_exe(&interpreter.to_string_lossy(), &full_args)
    } else {
        super::execute_exe(&target.to_string_lossy(), args)
    };

    result.map_err(|e| format!("AHK process spawn error: {}", e))
}

fn is_source(path: &Path) -> bool {
    path.extension().map_or(false, |e| e.eq_ignore_ascii_case("ahk"))
}

// absolute path or path inside the command folder.
// a missing .exe falls back to the .ahk source next to it
pub(super) fn resolve_target(cmd_path: &Path, script: &str) -> Option<PathBuf> {
    if script.is_empty() {
        return None;
    }

    let path = cmd_path.join(script); // join() keeps absolute paths as is
    if path.is_file() {
        return Some(path);
    }

    let source = path.with_extension("ahk");
    source.is_file().then_some(source)
}

// bundled interpreter first, then the installed one.
// scripts use v1 syntax, so v2 must never be picked up
fn search_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![APP_DIR.join("resources").join("ahk")];

    for var in ["ProgramW6432", "ProgramFiles", "ProgramFiles(x86)"] {
        let Ok(program_files) = std::env::var(var) else { continue };
        let root = PathBuf::from(program_files).join("AutoHotkey");

        // when v2 is installed too, v1 lives in "v1.1.x" subfolder
        if let Ok(entries) = fs::read_dir(&root) {
            dirs.extend(
                entries.flatten()
                    .filter(|e| e.file_name().to_string_lossy().starts_with("v1"))
                    .map(|e| e.path()),
            );
        }
        dirs.push(root);
    }

    dirs
}

fn find_interpreter(dirs: &[PathBuf]) -> Option<PathBuf> {
    dirs.iter()
        .flat_map(|dir| INTERPRETERS.iter().map(move |name| dir.join(name)))
        .find(|path| path.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_exe_falls_back_to_source() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("Run it.ahk"), "").unwrap();

        let target = resolve_target(dir.path(), "Run it.exe").unwrap();
        assert!(is_source(&target));

        fs::write(dir.path().join("Run it.exe"), "").unwrap();
        assert!(!is_source(&resolve_target(dir.path(), "Run it.exe").unwrap()));

        assert!(resolve_target(dir.path(), "nope.exe").is_none());
        assert!(resolve_target(dir.path(), "").is_none());
    }

    #[test]
    fn bundled_interpreter_wins() {
        let bundled = tempfile::tempdir().unwrap();
        let installed = tempfile::tempdir().unwrap();
        fs::write(installed.path().join("AutoHotkeyU64.exe"), "").unwrap();
        let dirs = [bundled.path().to_path_buf(), installed.path().to_path_buf()];

        assert!(find_interpreter(&dirs).unwrap().starts_with(installed.path()));
        fs::write(bundled.path().join("AutoHotkey.exe"), "").unwrap();
        assert!(find_interpreter(&dirs).unwrap().starts_with(bundled.path()));
    }
}
