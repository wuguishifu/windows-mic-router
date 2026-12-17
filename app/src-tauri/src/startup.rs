//! Starting with Windows, in the tray.

use tauri::AppHandle;
use tauri::plugin::TauriPlugin;
use tauri_plugin_autostart::ManagerExt;

/// Passed when Windows starts the app, which then doesn't open its window.
const STARTUP_ARGUMENT: &str = "--startup";

pub fn plugin() -> TauriPlugin<tauri::Wry> {
    tauri_plugin_autostart::Builder::new()
        .arg(STARTUP_ARGUMENT)
        .build()
}

pub fn launched_at_startup() -> bool {
    std::env::args().any(|argument| argument == STARTUP_ARGUMENT)
}

#[tauri::command]
pub fn get_start_with_windows(app: AppHandle) -> Result<bool, String> {
    app.autolaunch()
        .is_enabled()
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn set_start_with_windows(app: AppHandle, enabled: bool) -> Result<(), String> {
    let startup = app.autolaunch();
    let result = if enabled {
        startup.enable()
    } else {
        startup.disable()
    };
    result.map_err(|error| error.to_string())
}
