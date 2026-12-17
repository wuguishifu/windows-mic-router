//! Unblocks every app before the app is uninstalled, since Windows would keep them blocked.

use std::fs;
use std::path::Path;

use mic_router_audio::{AppStatus, BlockError, Blocks, Rule, default_folder};
use windows::Win32::UI::WindowsAndMessaging::{
    IDCANCEL, IDTRYAGAIN, MB_CANCELTRYCONTINUE, MB_ICONWARNING, MB_SETFOREGROUND,
    MESSAGEBOX_RESULT, MessageBoxW,
};
use windows::core::{HSTRING, w};

use crate::apps::display_name;

/// Passed by installer-hooks.nsh.
const UNINSTALL_ARGUMENT: &str = "--before-uninstall";
/// Also passed if the uninstaller is silent, and so can't ask anything.
const SILENT_ARGUMENT: &str = "--silent";

/// The exit codes that installer-hooks.nsh checks for.
const CONTINUE: i32 = 0;
const CANCEL: i32 = 1;

fn has_argument(wanted: &str) -> bool {
    std::env::args().any(|argument| argument == wanted)
}

pub fn requested() -> bool {
    has_argument(UNINSTALL_ARGUMENT)
}

/// Returns the exit code, which says whether to go on uninstalling.
pub fn run() -> i32 {
    let Some(folder) = default_folder().filter(|folder| folder.exists()) else {
        return CONTINUE;
    };
    let rules = Blocks::open(&folder).map(|blocks| blocks.rules().to_vec());
    loop {
        let problem = match unblock_all(&folder) {
            Ok(still_blocked) if still_blocked.is_empty() => return CONTINUE,
            Ok(still_blocked) => describe(&still_blocked),
            Err(error) => format!("Apps couldn't be unblocked: {error}"),
        };
        if has_argument(SILENT_ARGUMENT) {
            return CONTINUE;
        }
        match ask(&problem) {
            IDTRYAGAIN => {}
            IDCANCEL => {
                if let Ok(rules) = rules {
                    // Nothing's left to ask if this fails, and the app shows what's blocked.
                    let _ = block_again(&folder, rules);
                }
                return CANCEL;
            }
            _ => return CONTINUE,
        }
    }
}

/// Unblocks what it can, and returns the rest. Once there's none, the saved files go too.
fn unblock_all(folder: &Path) -> Result<Vec<AppStatus>, BlockError> {
    let mut blocks = Blocks::open(folder)?;
    blocks.remove_all_rules()?;
    let still_blocked = blocks.apply()?;
    // The files have the only record of what's still blocked, for if it's installed again.
    if still_blocked.is_empty() {
        drop(blocks);
        let _ = fs::remove_dir_all(folder);
    }
    Ok(still_blocked)
}

fn block_again(folder: &Path, rules: Vec<Rule>) -> Result<(), BlockError> {
    let mut blocks = Blocks::open(folder)?;
    for rule in rules {
        blocks.add_rule(rule)?;
    }
    blocks.apply()?;
    Ok(())
}

fn describe(still_blocked: &[AppStatus]) -> String {
    let names: String = still_blocked
        .iter()
        .map(|status| format!("    {}\n", display_name(&status.exe)))
        .collect();
    format!(
        "Voice chat is still blocked in:\n\n{names}\nWindows only lets that change while an app \
         is open and has played a sound. Open them, then choose Try Again.\n\nIf you continue, \
         they'll stay blocked until you install Mic Router again."
    )
}

fn ask(problem: &str) -> MESSAGEBOX_RESULT {
    // SAFETY: both strings are null-terminated and outlive the call.
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(problem),
            w!("Uninstall Mic Router"),
            MB_CANCELTRYCONTINUE | MB_ICONWARNING | MB_SETFOREGROUND,
        )
    }
}
