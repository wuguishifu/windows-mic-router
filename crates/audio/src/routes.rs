//! Windows' saved per-app default devices, which Settings' volume mixer also sets.
//!
//! The API is undocumented. This is the interface Windows 11 has, as other volume mixers use it.

use std::ffi::c_void;

use windows::Win32::Foundation::E_INVALIDARG;
use windows::Win32::Media::Audio::{EDataFlow, ERole};
use windows::Win32::System::WinRT::RoGetActivationFactory;
use windows::core::{HRESULT, HSTRING, IUnknown, IUnknown_Vtbl, Result, interface};

use crate::com;
use crate::devices::{Flow, Role};

/// The methods that aren't called are only here to put the others in the right vtable slots.
#[interface("ab3d4648-e242-459f-b02f-541c70306324")]
unsafe trait IAudioPolicyConfigFactory: IUnknown {
    // IInspectable
    fn slot_3(&self) -> HRESULT;
    fn slot_4(&self) -> HRESULT;
    fn slot_5(&self) -> HRESULT;
    // Volume groups, ringer state and chat apps
    fn slot_6(&self) -> HRESULT;
    fn slot_7(&self) -> HRESULT;
    fn slot_8(&self) -> HRESULT;
    fn slot_9(&self) -> HRESULT;
    fn slot_10(&self) -> HRESULT;
    fn slot_11(&self) -> HRESULT;
    fn slot_12(&self) -> HRESULT;
    fn slot_13(&self) -> HRESULT;
    fn slot_14(&self) -> HRESULT;
    fn slot_15(&self) -> HRESULT;
    fn slot_16(&self) -> HRESULT;
    fn slot_17(&self) -> HRESULT;
    fn slot_18(&self) -> HRESULT;
    fn slot_19(&self) -> HRESULT;
    fn slot_20(&self) -> HRESULT;
    fn slot_21(&self) -> HRESULT;
    fn slot_22(&self) -> HRESULT;
    fn slot_23(&self) -> HRESULT;
    fn slot_24(&self) -> HRESULT;
    /// `device` is a borrowed HSTRING. Null clears the route.
    fn set_persisted_default_audio_endpoint(
        &self,
        process_id: u32,
        flow: EDataFlow,
        role: ERole,
        device: *mut c_void,
    ) -> HRESULT;
    fn get_persisted_default_audio_endpoint(
        &self,
        process_id: u32,
        flow: EDataFlow,
        role: ERole,
        device: *mut HSTRING,
    ) -> HRESULT;
    // ClearAllPersistedApplicationDefaultEndpoints is next. Never call it: it also clears the
    // routes the user set for other apps.
}

fn factory() -> Result<IAudioPolicyConfigFactory> {
    com::init()?;
    // SAFETY: WinRT is usable once COM is, and the class implements the interface asked for.
    unsafe { RoGetActivationFactory(&HSTRING::from("Windows.Media.Internal.AudioPolicyConfig")) }
}

/// The device Windows gives an app when it asks for the default for `role`, as an interface path
/// (see [`interface_path`]), or `None` when it gets the system's default.
///
/// Fails with `E_INVALIDARG` if the process hasn't used audio yet: see [`is_not_using_audio`].
pub(crate) fn route(process_id: u32, flow: Flow, role: Role) -> Result<Option<String>> {
    let mut device = HSTRING::new();
    // SAFETY: the signature matches Windows', and `device` outlives the call.
    unsafe {
        factory()?
            .get_persisted_default_audio_endpoint(process_id, flow.raw(), role.raw(), &mut device)
            .ok()?;
    }
    Ok((!device.is_empty()).then(|| device.to_string()))
}

/// Windows saves the route for the process's exe, so it also applies to later runs of it.
pub(crate) fn set_route(
    process_id: u32,
    flow: Flow,
    role: Role,
    interface_path: Option<&str>,
) -> Result<()> {
    let device = HSTRING::from(interface_path.unwrap_or_default());
    // SAFETY: an HSTRING is a single pointer, null when empty. The copy is only borrowed by the
    // call, which `device` outlives. The signature matches Windows'.
    unsafe {
        let raw: *mut c_void = std::mem::transmute_copy(&device);
        factory()?
            .set_persisted_default_audio_endpoint(process_id, flow.raw(), role.raw(), raw)
            .ok()
    }
}

pub(crate) fn is_not_using_audio(error: &windows::core::Error) -> bool {
    error.code() == E_INVALIDARG
}

/// The form routes are given in, for a device's endpoint ID.
pub(crate) fn interface_path(flow: Flow, device_id: &str) -> String {
    let interface = match flow {
        Flow::Playback => "{e6327cad-dcec-4949-ae8a-991e976a79d2}",
        Flow::Recording => "{2eef81be-33fa-4800-9670-1cd474972c3f}",
    };
    format!(r"\\?\SWD#MMDEVAPI#{device_id}#{interface}")
}
