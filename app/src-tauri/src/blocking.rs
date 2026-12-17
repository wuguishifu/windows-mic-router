//! Keeps apps blocked for as long as the app runs.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use mic_router_audio::{AppStatus, BlockError, Blocks, Watcher, default_folder};
use tauri::{AppHandle, Manager};

pub struct Blocking {
    folder: PathBuf,
    latest: Mutex<Result<Vec<AppStatus>, String>>,
    /// Stops when dropped.
    _watcher: Mutex<Option<Watcher>>,
}

impl Blocking {
    /// Starts watching, and adds itself to the app's state.
    pub fn start(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
        app.manage(Self {
            folder: default_folder().ok_or("LOCALAPPDATA isn't set")?,
            latest: Mutex::new(Ok(Vec::new())),
            _watcher: Mutex::new(None),
        });
        let handle = app.clone();
        let watcher = Watcher::start(move || handle.state::<Self>().apply())?;
        *lock(&app.state::<Self>()._watcher) = Some(watcher);
        Ok(())
    }

    fn apply(&self) {
        let result = apply(&self.folder).map_err(|error| error.to_string());
        *lock(&self.latest) = result;
    }
}

fn apply(folder: &Path) -> Result<Vec<AppStatus>, BlockError> {
    Blocks::open(folder)?.apply()
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
