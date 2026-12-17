//! Keeps the app up to date, from the update endpoint that all of wuguishifu's Tauri apps share.
//!
//! It checks soon after launch, every few hours, and when asked. A new version is downloaded
//! straight away, and kept on disk until it's installed: from the window, or at the next launch.
//! Installing ends the app, and the installer starts the new version.
//!
//! Only released builds update themselves. The release workflow adds the plugin's config, with the
//! public key that updates are checked against.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use std::{fs, io};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, State, Url};
use tauri_plugin_updater::{Update, Updater, UpdaterExt};
use tokio::sync::Notify;

use crate::lock;

/// Sent to the window with the new [`UpdateStatus`] whenever it changes.
const UPDATE_CHANGED: &str = "update-changed";

const BASE_URL: &str = "https://apps.wuguishifu.dev";
/// Replaces [`BASE_URL`], for testing.
const BASE_URL_VARIABLE: &str = "MIC_ROUTER_UPDATES_URL";

/// Leaves time for signing in to Windows to settle, and for the network to connect.
const FIRST_CHECK: Duration = Duration::from_secs(10);
/// The app can run in the tray for days.
const CHECK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);
const PROGRESS_EVERY: Duration = Duration::from_millis(250);

/// The endpoint's answer for the downloaded version.
const RELEASE_FILE: &str = "release.json";
const INSTALLER_FILE: &str = "installer.exe";
const SETTINGS_FILE: &str = "settings.json";
/// Exists if the user installed an update from the window, which should then open again.
const REOPEN_FILE: &str = "reopen-window";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    /// Whether to update to every change's release, and not only stable ones.
    prereleases: bool,
}

/// Mirrored by `UpdateStatus` in app/src/commands.ts.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateStatus {
    current_version: String,
    prereleases: bool,
    progress: Progress,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum Progress {
    /// This build doesn't update itself.
    Off,
    NotChecked,
    Checking,
    UpToDate,
    Downloading {
        version: String,
        /// From 0 to 100, if the size is known.
        percent: Option<u64>,
    },
    /// Downloaded, and waiting to be installed.
    Ready {
        version: String,
    },
    Failed {
        error: String,
    },
}

pub struct Updates {
    folder: PathBuf,
    status: Mutex<UpdateStatus>,
    /// Woken to check now.
    wake: Notify,
}

impl Updates {
    fn settings(&self) -> Settings {
        Settings {
            prereleases: lock(&self.status).prereleases,
        }
    }

    fn set_progress(&self, app: &AppHandle, progress: Progress) {
        let status = {
            let mut status = lock(&self.status);
            status.progress = progress;
            status.clone()
        };
        let _ = app.emit(UPDATE_CHANGED, status);
    }
}

/// Adds updating to the app. If an update was downloaded earlier, this installs it and doesn't
/// return. Returns whether the window should open, after an update that was installed from it.
pub fn start(app: &AppHandle) -> Result<bool, Box<dyn std::error::Error>> {
    let folder = app.path().app_local_data_dir()?.join("updates");
    let enabled = app.config().plugins.0.contains_key("updater");
    let settings: Settings = fs::read(folder.join(SETTINGS_FILE))
        .ok()
        .and_then(|json| serde_json::from_slice(&json).ok())
        .unwrap_or_default();
    let reopen = fs::remove_file(folder.join(REOPEN_FILE)).is_ok();
    app.manage(Updates {
        status: Mutex::new(UpdateStatus {
            current_version: app.package_info().version.to_string(),
            prereleases: settings.prereleases,
            progress: if enabled {
                Progress::NotChecked
            } else {
                Progress::Off
            },
        }),
        folder: folder.clone(),
        wake: Notify::new(),
    });
    if !enabled {
        return Ok(reopen);
    }

    app.plugin(tauri_plugin_updater::Builder::new().build())?;
    if Downloaded::read(&folder).is_some() {
        // If it can't be installed, this version keeps running, and downloads it again.
        let _ = install(app, &folder);
    }

    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let updates = app.state::<Updates>();
        let mut wait = FIRST_CHECK;
        loop {
            // Either way, it's time to check.
            let _ = tokio::time::timeout(wait, updates.wake.notified()).await;
            wait = CHECK_EVERY;
            check(&app, &updates).await;
        }
    });
    Ok(reopen)
}

/// Looks for a new version, and downloads it.
async fn check(app: &AppHandle, updates: &Updates) {
    let before = lock(&updates.status).progress.clone();
    let was_ready = matches!(before, Progress::Ready { .. });
    if !was_ready {
        updates.set_progress(app, Progress::Checking);
    }
    let progress = match find_and_download(app, updates).await {
        Ok(Some(version)) => Progress::Ready { version },
        Ok(None) => Progress::UpToDate,
        // What's downloaded can still be installed, such as when offline.
        Err(_) if was_ready && Downloaded::read(&updates.folder).is_some() => before,
        Err(error) => Progress::Failed { error },
    };
    updates.set_progress(app, progress);
}

/// Returns the new version, once it's downloaded.
async fn find_and_download(app: &AppHandle, updates: &Updates) -> Result<Option<String>, String> {
    let update = updater(app, updates.settings())?
        .check()
        .await
        .map_err(|error| format!("Couldn't check for updates: {error}"))?;
    let Some(update) = update else {
        // Also forgets a prerelease, if the user no longer wants those.
        Downloaded::remove(&updates.folder);
        return Ok(None);
    };
    let version = update.version.clone();
    let is_downloaded = Downloaded::read(&updates.folder).is_some_and(|downloaded| {
        downloaded.version() == Some(&version) && update.verify(&downloaded.installer).is_ok()
    });
    if !is_downloaded {
        // Checks the signature too.
        let installer = download(app, updates, &update)
            .await
            .map_err(|error| format!("Couldn't download version {version}: {error}"))?;
        let release = update.raw_json.clone();
        Downloaded { release, installer }
            .write(&updates.folder)
            .map_err(|error| format!("Couldn't save version {version}: {error}"))?;
    }
    Ok(Some(version))
}

async fn download(
    app: &AppHandle,
    updates: &Updates,
    update: &Update,
) -> tauri_plugin_updater::Result<Vec<u8>> {
    let show = |percent| {
        let version = update.version.clone();
        updates.set_progress(app, Progress::Downloading { version, percent });
    };
    show(None);
    let mut downloaded = 0;
    let mut last_shown = Instant::now();
    let on_chunk = |length: usize, total: Option<u64>| {
        downloaded += length as u64;
        if last_shown.elapsed() >= PROGRESS_EVERY {
            last_shown = Instant::now();
            show(total.and_then(|total| (downloaded * 100).checked_div(total)));
        }
    };
    update.download(on_chunk, || {}).await
}

/// Starts the downloaded installer and ends the app, so this only returns if it fails.
fn install(app: &AppHandle, folder: &Path) -> Result<(), String> {
    let downloaded = Downloaded::read(folder).ok_or("The update isn't downloaded")?;
    // Removed first, so an update that can't be installed isn't tried at every launch.
    Downloaded::remove(folder);
    let settings = app.state::<Updates>().settings();
    let update = updater(app, settings)?
        .restore_update(downloaded.release)
        .map_err(|error| error.to_string())?;
    match update {
        // Checks the signature again.
        Some(update) => update
            .install(downloaded.installer)
            .map_err(|error| error.to_string()),
        None => Err("This version is already as new".into()),
    }
}

fn updater(app: &AppHandle, settings: Settings) -> Result<Updater, String> {
    let base = std::env::var(BASE_URL_VARIABLE).unwrap_or_else(|_| BASE_URL.to_owned());
    let url = format!("{base}/api/tauri/{}/update", app.config().identifier);
    let channel = if settings.prereleases {
        "prerelease"
    } else {
        "stable"
    };
    let query = [
        ("target", std::env::consts::OS),
        ("arch", std::env::consts::ARCH),
        ("current_version", &app.package_info().version.to_string()),
        ("channel", channel),
    ];
    let url = Url::parse_with_params(&url, query).map_err(|error| error.to_string())?;
    app.updater_builder()
        .endpoints(vec![url])
        .and_then(|builder| builder.build())
        .map_err(|error| error.to_string())
}

/// An update that's been downloaded, but not installed.
struct Downloaded {
    release: Value,
    installer: Vec<u8>,
}

impl Downloaded {
    fn version(&self) -> Option<&str> {
        self.release.get("version")?.as_str()
    }

    fn read(folder: &Path) -> Option<Self> {
        let release = fs::read(folder.join(RELEASE_FILE)).ok()?;
        Some(Self {
            release: serde_json::from_slice(&release).ok()?,
            installer: fs::read(folder.join(INSTALLER_FILE)).ok()?,
        })
    }

    /// The release goes last, so it's only there when the whole installer is.
    fn write(&self, folder: &Path) -> io::Result<()> {
        Self::remove(folder);
        fs::create_dir_all(folder)?;
        fs::write(folder.join(INSTALLER_FILE), &self.installer)?;
        fs::write(
            folder.join(RELEASE_FILE),
            serde_json::to_vec(&self.release)?,
        )
    }

    fn remove(folder: &Path) {
        // Either can be missing already.
        let _ = fs::remove_file(folder.join(RELEASE_FILE));
        let _ = fs::remove_file(folder.join(INSTALLER_FILE));
    }
}

#[tauri::command]
pub fn get_update_status(updates: State<Updates>) -> UpdateStatus {
    lock(&updates.status).clone()
}

#[tauri::command]
pub fn check_for_updates(updates: State<Updates>) {
    updates.wake.notify_one();
}

/// Chooses whether to update to prereleases, then checks again.
#[tauri::command(async)]
pub fn set_prereleases(
    app: AppHandle,
    updates: State<Updates>,
    prereleases: bool,
) -> Result<(), String> {
    let save = || {
        fs::create_dir_all(&updates.folder)?;
        let json = serde_json::to_vec(&Settings { prereleases })?;
        fs::write(updates.folder.join(SETTINGS_FILE), json)
    };
    save().map_err(|error: io::Error| error.to_string())?;
    let status = {
        let mut status = lock(&updates.status);
        status.prereleases = prereleases;
        status.clone()
    };
    let _ = app.emit(UPDATE_CHANGED, status);
    updates.wake.notify_one();
    Ok(())
}

/// Installs the downloaded update, which ends the app and opens the new version.
#[tauri::command(async)]
pub fn install_update(app: AppHandle, updates: State<Updates>) {
    let reopen = updates.folder.join(REOPEN_FILE);
    // Without it, the new version only starts in the tray if this one did.
    let _ = fs::write(&reopen, "");
    if let Err(error) = install(&app, &updates.folder) {
        let _ = fs::remove_file(&reopen);
        let error = format!("Couldn't install the update: {error}");
        updates.set_progress(&app, Progress::Failed { error });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_a_downloaded_update_until_it_is_removed() {
        let name = format!("mic-router-updates-test-{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        assert!(Downloaded::read(&folder).is_none());

        let downloaded = Downloaded {
            release: serde_json::json!({ "version": "1.2.3" }),
            installer: vec![1, 2, 3],
        };
        downloaded.write(&folder).unwrap();
        let read = Downloaded::read(&folder).unwrap();
        assert_eq!(read.version(), Some("1.2.3"));
        assert_eq!(read.installer, [1, 2, 3]);

        // Half of one, as from a crash while saving, doesn't count.
        fs::remove_file(folder.join(RELEASE_FILE)).unwrap();
        assert!(Downloaded::read(&folder).is_none());

        downloaded.write(&folder).unwrap();
        Downloaded::remove(&folder);
        assert!(Downloaded::read(&folder).is_none());
        fs::remove_dir_all(&folder).unwrap();
    }
}
