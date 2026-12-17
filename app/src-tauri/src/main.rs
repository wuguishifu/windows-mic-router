// No console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod blocking;
mod startup;
mod window;

use tauri::RunEvent;

use blocking::Blocking;

fn main() {
    tauri::Builder::default()
        // First, so a second copy shows this one's window and exits before doing anything else.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            window::show(app);
        }))
        .plugin(startup::plugin())
        .invoke_handler(tauri::generate_handler![
            startup::get_start_with_windows,
            startup::set_start_with_windows,
        ])
        .setup(|app| {
            window::create_tray(app.handle())?;
            Blocking::start(app.handle())?;
            if !startup::launched_at_startup() {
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
