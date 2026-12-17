use windows::Win32::Foundation::S_OK;
use windows::Win32::Media::Audio::{
    AudioSessionStateActive, IAudioSessionControl2, IAudioSessionEnumerator, IAudioSessionManager2,
    IMMDevice,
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
    // SAFETY: plain COM calls on live interfaces, with indexes below the enumerator's count.
    unsafe {
        let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
        let enumerator = manager.GetSessionEnumerator()?;
        Ok((0..enumerator.GetCount()?)
            // An app can close partway through. That shouldn't hide the others' sessions.
            .filter_map(|index| read_session(&enumerator, index, &device_id, flow).ok()?)
            .collect())
    }
}

/// `None` for Windows' system sounds.
///
/// # Safety
/// `index` must be below the enumerator's count.
unsafe fn read_session(
    enumerator: &IAudioSessionEnumerator,
    index: i32,
    device_id: &str,
    flow: Flow,
) -> Result<Option<Session>> {
    // SAFETY: plain COM calls on live interfaces, with an index the caller vouches for.
    unsafe {
        let control: IAudioSessionControl2 = enumerator.GetSession(index)?.cast()?;
        if control.IsSystemSoundsSession() == S_OK {
            return Ok(None);
        }
        Ok(Some(Session {
            process_id: control.GetProcessId()?,
            device_id: device_id.to_owned(),
            flow,
            active: control.GetState()? == AudioSessionStateActive,
        }))
    }
}
