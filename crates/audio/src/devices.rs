use serde::{Deserialize, Serialize};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Media::Audio::{
    DEVICE_STATE_ACTIVE, EDataFlow, ERole, IMMDevice, IMMDeviceEnumerator, eCapture,
    eCommunications, eConsole, eMultimedia, eRender,
};
use windows::Win32::System::Com::{CoTaskMemFree, STGM_READ};
use windows::core::{PWSTR, Result};

use crate::com;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Flow {
    Playback,
    Recording,
}

impl Flow {
    pub const ALL: [Flow; 2] = [Flow::Playback, Flow::Recording];

    pub(crate) fn raw(self) -> EDataFlow {
        match self {
            Flow::Playback => eRender,
            Flow::Recording => eCapture,
        }
    }
}

/// What an app says it wants a default device for. Windows keeps a default for each.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    Console,
    Multimedia,
    /// Voice chat. Playing to Bluetooth headphones as this puts them in hands-free mode.
    Communications,
}

impl Role {
    pub const ALL: [Role; 3] = [Role::Console, Role::Multimedia, Role::Communications];

    pub(crate) fn raw(self) -> ERole {
        match self {
            Role::Console => eConsole,
            Role::Multimedia => eMultimedia,
            Role::Communications => eCommunications,
        }
    }
}

/// A connected, enabled audio device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    /// Windows' endpoint ID, e.g. `{0.0.1.00000000}.{c438e85c-...}`.
    pub id: String,
    pub name: String,
    pub flow: Flow,
    /// The roles it's the system default for.
    pub default_for: Vec<Role>,
}

/// Every connected, enabled audio device.
pub fn devices() -> Result<Vec<Device>> {
    let enumerator = com::device_enumerator()?;
    let mut devices = Vec::new();
    for flow in Flow::ALL {
        let defaults = Role::ALL.map(|role| (role, default_id(&enumerator, flow, role)));
        for device in active_devices(&enumerator, flow)? {
            let id = device_id(&device)?;
            devices.push(Device {
                name: device_name(&device).unwrap_or_else(|_| id.clone()),
                flow,
                default_for: defaults
                    .iter()
                    .filter(|(_, default)| default.as_ref() == Some(&id))
                    .map(|(role, _)| *role)
                    .collect(),
                id,
            });
        }
    }
    Ok(devices)
}

pub(crate) fn active_devices(
    enumerator: &IMMDeviceEnumerator,
    flow: Flow,
) -> Result<Vec<IMMDevice>> {
    // SAFETY: plain COM calls on live interfaces, with indexes below the collection's count.
    unsafe {
        let collection = enumerator.EnumAudioEndpoints(flow.raw(), DEVICE_STATE_ACTIVE)?;
        (0..collection.GetCount()?)
            .map(|index| collection.Item(index))
            .collect()
    }
}

/// `None` when there's no default, as on a machine with no devices.
fn default_id(enumerator: &IMMDeviceEnumerator, flow: Flow, role: Role) -> Option<String> {
    // SAFETY: a plain COM call on a live interface.
    let device = unsafe { enumerator.GetDefaultAudioEndpoint(flow.raw(), role.raw()) }.ok()?;
    device_id(&device).ok()
}

pub(crate) fn device_id(device: &IMMDevice) -> Result<String> {
    // SAFETY: GetId returns a string that's ours to free.
    unsafe { take_string(device.GetId()?) }
}

fn device_name(device: &IMMDevice) -> Result<String> {
    // SAFETY: plain COM calls on live interfaces.
    let name = unsafe {
        device
            .OpenPropertyStore(STGM_READ)?
            .GetValue(&PKEY_Device_FriendlyName)?
    };
    Ok(name.to_string())
}

/// Copies a string COM allocated, then frees it.
///
/// # Safety
/// `raw` must be null-terminated, allocated with `CoTaskMemAlloc`, and not used again.
unsafe fn take_string(raw: PWSTR) -> Result<String> {
    // SAFETY: as the caller promises.
    unsafe {
        let string = raw.to_string();
        CoTaskMemFree(Some(raw.0 as *const _));
        Ok(string?)
    }
}
