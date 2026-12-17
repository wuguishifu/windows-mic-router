//! Finding apps by name, and recognizing them after an update moves them.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use windows::core::Result;

use crate::mic_history::{MicApp, recent_mic_users};
use crate::process::process_path;
use crate::sessions::sessions;

/// The processes of one exe that have used audio. Never empty.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunningApp {
    pub exe: PathBuf,
    pub process_ids: Vec<u32>,
}

/// Every app with an audio session, whether or not it's playing anything.
pub fn running_apps() -> Result<Vec<RunningApp>> {
    let mut apps: Vec<RunningApp> = Vec::new();
    for session in sessions()? {
        // Processes can exit partway through, or belong to another user.
        let Ok(exe) = process_path(session.process_id) else {
            continue;
        };
        match apps.iter_mut().find(|app| app.exe == exe) {
            Some(app) if app.process_ids.contains(&session.process_id) => {}
            Some(app) => app.process_ids.push(session.process_id),
            None => apps.push(RunningApp {
                exe,
                process_ids: vec![session.process_id],
            }),
        }
    }
    Ok(apps)
}

/// Finds the exe that `app` means: a path, or the name of an app that's using audio or has used
/// the microphone.
pub fn find_exe(app: &str) -> Result<Option<PathBuf>> {
    let path = Path::new(app);
    if path.is_absolute() {
        return Ok(path.is_file().then(|| path.to_owned()));
    }
    let running = running_apps()?.into_iter().map(|app| app.exe);
    let recent = recent_mic_users()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|mic_use| match mic_use.app {
            MicApp::Desktop(exe) if exe.is_file() => Some(exe),
            _ => None,
        });
    Ok(running.chain(recent).find(|exe| is_called(exe, app)))
}

/// Whether `name` is the exe's path, or its file name with or without `.exe`.
pub fn is_called(exe: &Path, name: &str) -> bool {
    [Some(exe.as_os_str()), exe.file_name(), exe.file_stem()]
        .into_iter()
        .flatten()
        .any(|part| part.to_string_lossy().eq_ignore_ascii_case(name))
}

/// Whether two paths are the same app, allowing for updates that install each version in its own
/// folder, as with `Discord\app-1.0.9273\Discord.exe`.
pub fn is_same_app(a: &Path, b: &Path) -> bool {
    let (a, b): (Vec<_>, Vec<_>) = (a.iter().collect(), b.iter().collect());
    if a.len() != b.len() || a.is_empty() {
        return false;
    }
    let file_name = a.len() - 1;
    let mut moved = false;
    for (index, (a, b)) in a.iter().zip(&b).enumerate() {
        if a.eq_ignore_ascii_case(b) {
            continue;
        }
        if moved || index == file_name || !has_version(a) || !has_version(b) {
            return false;
        }
        moved = true;
    }
    true
}

/// Whether a folder's name has a version such as `1.0` in it.
fn has_version(folder: &OsStr) -> bool {
    let name = folder.to_string_lossy();
    name.as_bytes()
        .windows(3)
        .any(|w| w[0].is_ascii_digit() && w[1] == b'.' && w[2].is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_apps_by_name_or_path() {
        let exe = Path::new(r"C:\Games\Maine-Win64-Shipping.exe");
        for name in [
            "maine-win64-shipping",
            "Maine-Win64-Shipping.EXE",
            r"c:\games\maine-win64-shipping.exe",
        ] {
            assert!(is_called(exe, name), "{name}");
        }
        for name in ["Maine", "", r"D:\Games\Maine-Win64-Shipping.exe"] {
            assert!(!is_called(exe, name), "{name}");
        }
    }

    #[test]
    fn recognizes_updated_apps() {
        let same = |a: &str, b: &str| is_same_app(Path::new(a), Path::new(b));
        assert!(same(r"C:\Games\game.exe", r"c:\games\GAME.exe"));
        assert!(same(
            r"C:\Discord\app-1.0.9273\Discord.exe",
            r"C:\Discord\phoenix-2.0.101652\Discord.exe"
        ));
        // Different apps
        assert!(!same(r"C:\Games\One\game.exe", r"C:\Games\Two\game.exe"));
        assert!(!same(r"C:\app-1.0\a.exe", r"C:\app-1.0\b.exe"));
        assert!(!same(r"C:\app-1.0\game.exe", r"C:\app-1.0\bin\game.exe"));
        assert!(!same(
            r"C:\app-1.0\tool-1.0\a.exe",
            r"C:\app-2.0\tool-2.0\a.exe"
        ));
    }
}
