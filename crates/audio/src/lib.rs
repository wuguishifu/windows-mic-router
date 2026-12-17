//! Finds which Windows apps use voice chat audio, and reroutes it per app.

mod blocks;
mod com;
mod devices;
mod mic_history;
mod process;
mod routes;
mod sessions;

pub use blocks::{BlockError, BlockedApp, Blocks};
pub use devices::{Device, Flow, Role, devices};
pub use mic_history::{MicApp, MicUse, recent_mic_users};
pub use process::process_path;
pub use sessions::{Session, sessions};
pub use windows::core::{Error, Result};
