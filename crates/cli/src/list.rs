use std::path::Path;
use std::time::{Duration, SystemTime};

use mic_router_audio::{Flow, MicApp, Result, Role};

const MIC_USERS_SHOWN: usize = 15;

pub fn run() -> Result<()> {
    let devices = mic_router_audio::devices()?;
    let sessions = mic_router_audio::sessions()?;

    for flow in Flow::ALL {
        println!(
            "{}",
            match flow {
                Flow::Playback => "Playback devices",
                Flow::Recording => "Recording devices",
            }
        );
        for device in devices.iter().filter(|device| device.flow == flow) {
            println!("  {}{}", device.name, default_label(&device.default_for));
            for session in sessions.iter().filter(|s| s.device_id == device.id) {
                println!(
                    "    {} {} ({})",
                    if session.active { "*" } else { "-" },
                    app_name(session.process_id),
                    session.process_id
                );
            }
        }
        println!();
    }
    println!("* has a stream running, - doesn't\n");

    println!("Recent microphone users");
    let now = SystemTime::now();
    for mic_use in mic_router_audio::recent_mic_users()?
        .iter()
        .take(MIC_USERS_SHOWN)
    {
        let when = if mic_use.in_use {
            "in use".to_owned()
        } else {
            ago(now.duration_since(mic_use.last_started).unwrap_or_default())
        };
        let app = match &mic_use.app {
            MicApp::Desktop(path) => path.display().to_string(),
            MicApp::Packaged(name) => name.clone(),
        };
        println!("  {when:<8} {app}");
    }
    Ok(())
}

fn app_name(process_id: u32) -> String {
    mic_router_audio::process_path(process_id)
        .ok()
        .as_deref()
        .and_then(Path::file_name)
        .map_or_else(
            || "unknown".to_owned(),
            |name| name.to_string_lossy().into_owned(),
        )
}

fn default_label(roles: &[Role]) -> &'static str {
    let voice = roles.contains(&Role::Communications);
    let other = roles.iter().any(|&role| role != Role::Communications);
    match (other, voice) {
        (true, true) => " [default]",
        (true, false) => " [default, except voice chat]",
        (false, true) => " [voice chat default]",
        (false, false) => "",
    }
}

fn ago(elapsed: Duration) -> String {
    let minutes = elapsed.as_secs() / 60;
    match minutes {
        0 => "just now".to_owned(),
        1..60 => format!("{minutes}m ago"),
        60..1440 => format!("{}h ago", minutes / 60),
        _ => format!("{}d ago", minutes / 1440),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_how_long_ago() {
        assert_eq!(ago(Duration::from_secs(59)), "just now");
        assert_eq!(ago(Duration::from_secs(60)), "1m ago");
        assert_eq!(ago(Duration::from_secs(3600)), "1h ago");
        assert_eq!(ago(Duration::from_secs(86400 * 3)), "3d ago");
    }
}
