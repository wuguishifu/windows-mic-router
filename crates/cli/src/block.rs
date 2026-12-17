use std::error::Error;
use std::path::PathBuf;

use mic_router_audio::{Blocks, Flow};

pub fn block(app: &str, mic: bool) -> Result<(), Box<dyn Error>> {
    // Playback is what puts Bluetooth headphones in hands-free mode, so it's enough by itself.
    let flows: &[Flow] = if mic { &Flow::ALL } else { &[Flow::Playback] };
    let exe = load()?.block(app, flows)?;
    println!(
        "Blocked voice chat {} for {}",
        describe(flows),
        exe.display()
    );
    Ok(())
}

pub fn unblock(app: &str) -> Result<(), Box<dyn Error>> {
    let exe = load()?.unblock(app)?;
    println!("Unblocked voice chat for {}", exe.display());
    Ok(())
}

pub fn status() -> Result<(), Box<dyn Error>> {
    let blocked = load()?.blocked()?;
    if blocked.is_empty() {
        println!("No apps are blocked");
    }
    for app in blocked {
        let state = match app.in_place {
            Some(true) => "in place",
            Some(false) => "NOT in place: something else changed it",
            None => "app isn't using audio, so can't check",
        };
        println!("{}", app.exe.display());
        println!("  blocked: {} ({state})", describe(&app.flows));
    }
    Ok(())
}

fn load() -> Result<Blocks, Box<dyn Error>> {
    let app_data = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA isn't set")?;
    let file = PathBuf::from(app_data).join(r"Windows Mic Router\blocks.json");
    Ok(Blocks::load(file)?)
}

fn describe(flows: &[Flow]) -> &'static str {
    match flows {
        [Flow::Playback] => "playback",
        [Flow::Recording] => "mic",
        _ => "playback and mic",
    }
}
