use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use windows::core::Result;
use windows_registry::{CURRENT_USER, Key};

/// Where Windows keeps what Settings shows as recent microphone activity.
const MIC_HISTORY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone";
/// Desktop apps are under this key of it, and Store apps directly under it.
const DESKTOP_APPS: &str = "NonPackaged";

/// Seconds between FILETIME's epoch, 1601, and Unix's, 1970.
const FILETIME_TO_UNIX_SECONDS: u64 = 11_644_473_600;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum MicApp {
    /// A desktop app, by its exe, which may have been moved or deleted since.
    Desktop(PathBuf),
    /// A Store app, by its package family name.
    Packaged(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MicUse {
    pub app: MicApp,
    pub last_started: SystemTime,
    pub in_use: bool,
}

/// Every app Windows remembers using the microphone, most recent first.
pub fn recent_mic_users() -> Result<Vec<MicUse>> {
    let store = CURRENT_USER.open(MIC_HISTORY)?;
    let mut uses = Vec::new();
    for name in store.keys()? {
        if name != DESKTOP_APPS {
            uses.extend(read_use(&store, &name, MicApp::Packaged(name.clone())));
        }
    }
    if let Ok(desktop) = store.open(DESKTOP_APPS) {
        for name in desktop.keys()? {
            uses.extend(read_use(&desktop, &name, MicApp::Desktop(exe_path(&name))));
        }
    }
    uses.sort_by_key(|mic_use| std::cmp::Reverse(mic_use.last_started));
    Ok(uses)
}

/// `None` for an app that has a permission saved but has never used the microphone.
fn read_use(parent: &Key, name: &str, app: MicApp) -> Option<MicUse> {
    let key = parent.open(name).ok()?;
    let started = key.get_u64("LastUsedTimeStart").ok().filter(|&t| t != 0)?;
    Some(MicUse {
        app,
        last_started: from_filetime(started),
        in_use: key.get_u64("LastUsedTimeStop").is_ok_and(|t| t == 0),
    })
}

/// Key names can't contain backslashes, so Windows stores paths with # in their place.
fn exe_path(key_name: &str) -> PathBuf {
    key_name.replace('#', r"\").into()
}

/// FILETIME counts 100 ns ticks.
fn from_filetime(ticks: u64) -> SystemTime {
    let since_1601 =
        Duration::from_nanos(ticks % 10_000_000 * 100) + Duration::from_secs(ticks / 10_000_000);
    SystemTime::UNIX_EPOCH
        + since_1601.saturating_sub(Duration::from_secs(FILETIME_TO_UNIX_SECONDS))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_exe_paths() {
        assert_eq!(
            exe_path("C:#Program Files (x86)#Steam#steam.exe"),
            PathBuf::from(r"C:\Program Files (x86)\Steam\steam.exe")
        );
    }

    #[test]
    fn reads_filetimes() {
        // 2000-01-01T00:00:00.5Z
        assert_eq!(
            from_filetime(125_911_584_005_000_000),
            SystemTime::UNIX_EPOCH + Duration::from_millis(946_684_800_500)
        );
        assert_eq!(from_filetime(1), SystemTime::UNIX_EPOCH);
    }
}
