// Start with Windows: a value in the "Run" key of the current user.
// The registry is the only place where it is stored, so the switch always shows the truth.

#[cfg(windows)]
mod imp {
    use std::io::{ErrorKind, Result};
    use winreg::enums::{HKEY_CURRENT_USER, KEY_SET_VALUE};
    use winreg::RegKey;

    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    // the switch in the Task Manager: an odd first byte means "disabled"
    const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
    const NAME: &str = "Jarvis";

    fn command() -> Result<String> {
        let exe = std::env::current_exe()?.with_file_name("jarvis-app.exe");
        Ok(format!("\"{}\"", exe.display()))
    }

    pub fn get() -> bool {
        let user = RegKey::predef(HKEY_CURRENT_USER);
        let value = user.open_subkey(RUN).and_then(|key| key.get_value::<String, _>(NAME));
        let disabled = user.open_subkey(APPROVED).and_then(|key| key.get_raw_value(NAME))
            .is_ok_and(|value| value.bytes.first().is_some_and(|byte| byte % 2 == 1));

        // a copy of the program in another folder is not this one
        matches!((value, command()), (Ok(a), Ok(b)) if a.eq_ignore_ascii_case(&b)) && !disabled
    }

    pub fn set(enabled: bool) -> Result<()> {
        let user = RegKey::predef(HKEY_CURRENT_USER);
        let (run, _) = user.create_subkey(RUN)?;
        if enabled {
            run.set_value(NAME, &command()?)?;
        } else {
            ignore_missing(run.delete_value(NAME))?;
        }
        ignore_missing(user.open_subkey_with_flags(APPROVED, KEY_SET_VALUE).and_then(|key| key.delete_value(NAME)))
    }

    fn ignore_missing(result: Result<()>) -> Result<()> {
        match result {
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
            other => other,
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn get() -> bool {
        false
    }

    pub fn set(_enabled: bool) -> std::io::Result<()> {
        Err(std::io::ErrorKind::Unsupported.into())
    }
}

#[tauri::command]
pub fn autostart_get() -> bool {
    imp::get()
}

#[tauri::command]
pub fn autostart_set(enabled: bool) -> Result<(), String> {
    imp::set(enabled).map_err(|e| e.to_string())
}
