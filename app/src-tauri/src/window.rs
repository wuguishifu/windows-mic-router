//! The tray icon and the main window. The window only exists while it's open, so the app uses
//! little memory in the tray.

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, WebviewWindowBuilder};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};

/// The window's label in tauri.conf.json.
const MAIN: &str = "main";
const OPEN: &str = "open";
const QUIT: &str = "quit";

pub fn create_tray(app: &AppHandle) -> tauri::Result<()> {
    let name = &app.package_info().name;
    let menu = Menu::with_items(
        app,
        &[
            &MenuItem::with_id(app, OPEN, format!("Open {name}"), true, None::<&str>)?,
            &MenuItem::with_id(app, QUIT, "Quit", true, None::<&str>)?,
        ],
    )?;
    let mut tray = TrayIconBuilder::new()
        .tooltip(name)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            OPEN => show(app),
            QUIT => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

/// Opens the window, or brings it to the front if it's already open.
pub fn show(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(MAIN) {
        let _ = window.unminimize();
        let _ = window.set_focus();
        return;
    }
    let app = app.clone();
    // Creating a window from an event handler deadlocks on Windows, so it's done on another thread.
    std::thread::spawn(move || {
        let windows = &app.config().app.windows;
        let Some(config) = windows.iter().find(|window| window.label == MAIN) else {
            return;
        };
        let window =
            WebviewWindowBuilder::from_config(&app, config).and_then(|builder| builder.build());
        match window {
            // It was opened meanwhile.
            Ok(_) | Err(tauri::Error::WebviewLabelAlreadyExists(_)) => {}
            Err(error) => {
                app.dialog()
                    .message(format!(
                        "The window couldn't open, but apps are still being blocked.\n\n{error}"
                    ))
                    .title(&app.package_info().name)
                    .kind(MessageDialogKind::Error)
                    .blocking_show();
            }
        }
    });
}
