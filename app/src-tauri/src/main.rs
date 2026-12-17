// No console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod apps;
mod blocking;
mod startup;
mod uninstall;
mod updates;
mod window;

use std::sync::{Mutex, MutexGuard, PoisonError};

use tauri::RunEvent;

use blocking::Blocking;

/// Locks a mutex, even if another thread panicked while it had it.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn main() {
    if uninstall::requested() {
        std::process::exit(uninstall::run());
    }
    tauri::Builder::default()
        // First, so a second copy shows this one's window and exits before doing anything else.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            window::show(app);
        }))
        .plugin(startup::plugin())
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            blocking::choose_app,
            blocking::get_apps,
            blocking::get_icon,
            blocking::get_silent_devices,
            blocking::set_blocked,
            blocking::set_silent_device,
            blocking::unblock_all,
            startup::get_start_with_windows,
            startup::set_start_with_windows,
            updates::check_for_updates,
            updates::get_update_status,
            updates::install_update,
            updates::set_prereleases,
        ])
        .setup(|app| {
            // First, since it can end the app to install an update.
            let reopen = updates::start(app.handle())?;
            window::create_tray(app.handle())?;
            Blocking::start(app.handle())?;
            if reopen || !startup::launched_at_startup() {
                window::show(app.handle());
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("couldn't start the app")
        .run(|_app, event| {
            // Closing the window leaves the app in the tray. Only Quit, which gives a code, ends it.
            if let RunEvent::ExitRequested {
                api, code: None, ..
            } = event
            {
                api.prevent_exit();
            }
        });
}
