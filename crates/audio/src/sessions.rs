use windows::Win32::Media::Audio::{
    AudioSessionStateActive, IAudioSessionControl2, IAudioSessionManager2, IMMDevice,
};
use windows::Win32::System::Com::CLSCTX_ALL;
use windows::core::{Interface, Result};

use crate::com;
use crate::devices::{Flow, active_devices, device_id};

/// An app's use of one audio device. An app can have several, even on the same device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    pub process_id: u32,
    pub device_id: String,
    pub flow: Flow,
    /// Whether it has a stream running, which can still be silent.
    pub active: bool,
}

/// Every app's sessions on connected devices, without Windows' own system sounds.
pub fn sessions() -> Result<Vec<Session>> {
    let enumerator = com::device_enumerator()?;
    let mut sessions = Vec::new();
    for flow in Flow::ALL {
        for device in active_devices(&enumerator, flow)? {
            // A device can disconnect partway through. That shouldn't hide the others' sessions.
            if let Ok(found) = device_sessions(&device, flow) {
                sessions.extend(found);
            }
        }
    }
    Ok(sessions)
}

fn device_sessions(device: &IMMDevice, flow: Flow) -> Result<Vec<Session>> {
    let device_id = device_id(device)?;
    let mut sessions = Vec::new();
    // SAFETY: plain COM calls on live interfaces, with indexes below the enumerator's count.
    unsafe {
        let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
        let enumerator = manager.GetSessionEnumerator()?;
        for index in 0..enumerator.GetCount()? {
            let control: IAudioSessionControl2 = enumerator.GetSession(index)?.cast()?;
            let process_id = control.GetProcessId()?;
            if process_id == 0 {
                continue;
            }
            sessions.push(Session {
                process_id,
                device_id: device_id.clone(),
                flow,
                active: control.GetState()? == AudioSessionStateActive,
            });
        }
    }
    Ok(sessions)
}
