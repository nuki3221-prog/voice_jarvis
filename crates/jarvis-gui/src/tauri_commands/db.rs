use crate::AppState;
use jarvis_core::i18n;

#[tauri::command]
pub fn db_read(state: tauri::State<'_, AppState>, key: &str) -> String {
    state.settings.read(key).unwrap_or_default()
}

#[tauri::command]
pub fn db_write(state: tauri::State<'_, AppState>, key: &str, val: &str) -> bool {
    match state.settings.write(key, val) {
        Ok(()) => {
            // the speech model brings its language along
            if key == "selected_vosk_model" {
                i18n::set_language(&state.settings.lock().language);
            }
            true
        }
        Err(e) => {
            log::warn!("db_write('{}', '{}'): {}", key, val, e);
            false
        }
    }
}
