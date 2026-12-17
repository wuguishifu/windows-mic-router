//! Finds which Windows apps use voice chat audio, and reroutes it per app.

mod apps;
mod blocks;
mod com;
mod devices;
mod mic_history;
mod process;
mod routes;
mod sessions;
mod watcher;

pub use apps::{RunningApp, find_exe, is_called, is_same_app, running_apps};
pub use blocks::{
    AppStatus, BlockError, BlockState, Blocks, Rule, SilentDevice, default_folder,
    find_silent_device,
};
pub use devices::{Device, Flow, Role, devices};
pub use mic_history::{MicApp, MicUse, recent_mic_users};
pub use process::process_path;
pub use sessions::{Session, sessions};
pub use watcher::Watcher;
pub use windows::core::{Error, Result};
