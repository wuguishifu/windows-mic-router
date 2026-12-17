use std::error::Error;
use std::path::{Path, PathBuf};
use std::sync::mpsc;

use mic_router_audio::{AppStatus, BlockState, Blocks, Rule, Watcher, find_exe, is_called};

pub fn block(app: &str, mic: bool) -> Result<(), Box<dyn Error>> {
    let mut blocks = Blocks::open(&folder()?)?;
    let exe = match ruled_exe(&blocks, app) {
        Some(exe) => exe,
        None => find_exe(app)?.ok_or_else(|| {
            format!("can't find {app}: start it, or use the full path of its exe")
        })?,
    };
    blocks.add_rule(Rule {
        exe: exe.clone(),
        mic,
    })?;
    let statuses = blocks.apply()?;
    statuses.iter().filter(|s| s.exe == exe).for_each(print);
    Ok(())
}

pub fn unblock(app: &str) -> Result<(), Box<dyn Error>> {
    let mut blocks = Blocks::open(&folder()?)?;
    let exe = ruled_exe(&blocks, app).ok_or_else(|| format!("{app} isn't blocked"))?;
    blocks.remove_rule(&exe)?;
    let statuses = blocks.apply()?;
    match statuses.iter().find(|status| status.exe == exe) {
        Some(status) => print(status),
        None => println!("{}\n  unblocked", exe.display()),
    }
    Ok(())
}

pub fn status() -> Result<(), Box<dyn Error>> {
    print_all(&Blocks::open(&folder()?)?.apply()?);
    Ok(())
}

/// Keeps blocks in place until the process is stopped.
pub fn watch() -> Result<(), Box<dyn Error>> {
    let folder = folder()?;
    let (changed, changes) = mpsc::channel();
    let _watcher = Watcher::start(move || {
        let _ = changed.send(());
    })?;
    let mut shown = None;
    for () in changes {
        // Reading devices can fail while one's being unplugged. The next change tries again.
        let statuses = match Blocks::open(&folder).and_then(|mut blocks| blocks.apply()) {
            Ok(statuses) => statuses,
            Err(error) => {
                eprintln!("error: {error}");
                continue;
            }
        };
        if shown.as_ref() != Some(&statuses) {
            print_all(&statuses);
            println!();
            shown = Some(statuses);
        }
    }
    Ok(())
}

fn folder() -> Result<PathBuf, Box<dyn Error>> {
    let app_data = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA isn't set")?;
    Ok(Path::new(&app_data).join("Windows Mic Router"))
}

fn ruled_exe(blocks: &Blocks, app: &str) -> Option<PathBuf> {
    let mut exes = blocks.rules().iter().map(|rule| &rule.exe);
    exes.find(|exe| is_called(exe, app)).cloned()
}

fn print_all(statuses: &[AppStatus]) {
    if statuses.is_empty() {
        println!("No apps are blocked");
    }
    statuses.iter().for_each(print);
}

fn print(status: &AppStatus) {
    let what = if status.mic {
        "voice chat playback and mic"
    } else {
        "voice chat playback"
    };
    println!("{}", status.exe.display());
    match &status.state {
        BlockState::Blocked => println!("  {what}: blocked"),
        BlockState::WaitingToBlock => {
            println!("  {what}: will be blocked when the app next uses audio");
        }
        BlockState::WaitingToUnblock => {
            println!("  {what}: will be unblocked when the app next uses audio");
        }
        BlockState::Failed(error) => println!("  {what}: failed: {error}"),
    }
}
