//! Keeps apps blocked for as long as the app runs, and lets the window change which are.

use std::path::PathBuf;
use std::sync::Mutex;

use mic_router_audio::{
    AppStatus, BlockError, Blocks, Device, Flow, Rule, SilentDevice, Watcher, default_folder,
    devices, find_silent_device,
};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;

use crate::apps::{self, App, Icons};
use crate::lock;

/// Sent to the window when the apps may have changed.
const APPS_CHANGED: &str = "apps-changed";

pub struct Blocking {
    folder: PathBuf,
    latest: Mutex<Latest>,
    /// Stops when dropped.
    _watcher: Mutex<Option<Watcher>>,
}

/// How things stood after the last time rules were applied.
#[derive(Default)]
struct Latest {
    statuses: Vec<AppStatus>,
    /// Why they couldn't be applied, if they couldn't. The statuses are then from before that.
    error: Option<String>,
}

impl Blocking {
    /// Starts watching, and adds itself to the app's state.
    pub fn start(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
        app.manage(Icons::default());
        app.manage(Self {
            folder: default_folder().ok_or("LOCALAPPDATA isn't set")?,
            latest: Mutex::default(),
            _watcher: Mutex::new(None),
        });
        let handle = app.clone();
        let watcher = Watcher::start(move || {
            // The error is kept for the window to show.
            let _ = handle.state::<Self>().update(|_| Ok(()));
            let _ = handle.emit(APPS_CHANGED, ());
        })?;
        *lock(&app.state::<Self>()._watcher) = Some(watcher);
        Ok(())
    }

    /// Makes a change to the rules, then applies them all.
    fn update(
        &self,
        change: impl FnOnce(&mut Blocks) -> Result<(), BlockError>,
    ) -> Result<(), BlockError> {
        // Held throughout, so an older result can't replace a newer one.
        let mut latest = lock(&self.latest);
        let result = Blocks::open(&self.folder).and_then(|mut blocks| {
            change(&mut blocks)?;
            blocks.apply()
        });
        latest.error = result.as_ref().err().map(BlockError::to_string);
        latest.statuses = result?;
        Ok(())
    }

    /// Why no app can be blocked, if its playback has nowhere to go. Closed apps would otherwise
    /// seem to only be waiting.
    fn silent_playback_error(&self) -> Option<String> {
        let blocks = Blocks::open(&self.folder).ok()?;
        let chosen = blocks.silent_device(Flow::Playback);
        let error = find_silent_device(&devices().ok()?, Flow::Playback, chosen).err()?;
        Some(format!(
            "Apps can't be blocked: {error}. Choose another device in Settings, below."
        ))
    }
}

/// Mirrored by `AppList` in app/src/commands.ts.
#[derive(Serialize)]
pub struct AppList {
    apps: Vec<App>,
    error: Option<String>,
}

#[tauri::command(async)]
pub fn get_apps(blocking: State<Blocking>) -> Result<AppList, String> {
    let (statuses, error) = {
        let latest = lock(&blocking.latest);
        (latest.statuses.clone(), latest.error.clone())
    };
    Ok(AppList {
        apps: apps::list(&statuses)?,
        error: error.or_else(|| blocking.silent_playback_error()),
    })
}

#[tauri::command(async)]
pub fn set_blocked(
    blocking: State<Blocking>,
    exe: PathBuf,
    blocked: bool,
    mic: bool,
) -> Result<(), String> {
    let result = blocking.update(|blocks| {
        if blocked {
            blocks.add_rule(Rule { exe, mic })
        } else {
            blocks.remove_rule(&exe)
        }
    });
    result.map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn unblock_all(blocking: State<Blocking>) -> Result<(), String> {
    blocking
        .update(Blocks::remove_all_rules)
        .map_err(|error| error.to_string())
}

/// Where blocked audio goes. Mirrored by `SilentDevices` in app/src/commands.ts.
#[derive(Serialize)]
pub struct SilentDevices {
    playback: DeviceChoice,
    recording: DeviceChoice,
}

#[derive(Serialize)]
struct DeviceChoice {
    /// `None` for Steam's device.
    chosen: Option<SilentDevice>,
    /// Why audio can't be sent there, if it can't.
    error: Option<String>,
    options: Vec<SilentDevice>,
}

#[tauri::command(async)]
pub fn get_silent_devices(blocking: State<Blocking>) -> Result<SilentDevices, String> {
    let blocks = Blocks::open(&blocking.folder).map_err(|error| error.to_string())?;
    let devices = devices().map_err(|error| error.to_string())?;
    let choice = |flow| {
        let chosen = blocks.silent_device(flow).cloned();
        DeviceChoice {
            error: find_silent_device(&devices, flow, chosen.as_ref())
                .err()
                .map(|error| error.to_string()),
            options: devices
                .iter()
                .filter(|device| device.flow == flow)
                .map(|Device { id, name, .. }| SilentDevice {
                    id: id.clone(),
                    name: name.clone(),
                })
                .collect(),
            chosen,
        }
    };
    Ok(SilentDevices {
        playback: choice(Flow::Playback),
        recording: choice(Flow::Recording),
    })
}

#[tauri::command(async)]
pub fn set_silent_device(
    blocking: State<Blocking>,
    flow: Flow,
    device: Option<SilentDevice>,
) -> Result<(), String> {
    blocking
        .update(|blocks| blocks.set_silent_device(flow, device))
        .map_err(|error| error.to_string())
}

/// Asks for an exe, and returns `None` if the user cancels.
#[tauri::command(async)]
pub fn choose_app(app: AppHandle, window: tauri::WebviewWindow) -> Option<PathBuf> {
    app.dialog()
        .file()
        .set_parent(&window)
        .set_title("Choose an app to block")
        .add_filter("Apps", &["exe"])
        .blocking_pick_file()
        .and_then(|file| file.into_path().ok())
}

/// The exe's icon, as a data URL.
#[tauri::command(async)]
pub fn get_icon(icons: State<Icons>, exe: PathBuf) -> Option<String> {
    icons.get(exe)
}
