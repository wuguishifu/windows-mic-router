use std::sync::OnceLock;

use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoIncrementMTAUsage};
use windows::core::Result;

/// Makes COM usable from every thread of the process, whether or not the thread set it up itself.
pub(crate) fn init() -> Result<()> {
    static INIT: OnceLock<Result<()>> = OnceLock::new();
    INIT.get_or_init(|| {
        // SAFETY: no arguments to get wrong. The usage is never released, so COM stays up.
        unsafe { CoIncrementMTAUsage() }.map(|_| ())
    })
    .clone()
}

pub(crate) fn device_enumerator() -> Result<IMMDeviceEnumerator> {
    init()?;
    // SAFETY: COM is initialized above.
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}
