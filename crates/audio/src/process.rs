use std::path::PathBuf;

use windows::Win32::Foundation::{CloseHandle, MAX_PATH};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::core::{PWSTR, Result};

/// The full path of a running process's exe.
pub fn process_path(process_id: u32) -> Result<PathBuf> {
    // Long enough for any path, since games can be installed past MAX_PATH.
    let mut buffer = vec![0u16; MAX_PATH as usize * 128];
    let mut length = buffer.len() as u32;
    // SAFETY: the buffer is as long as `length` says, and the handle is closed once.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process_id)?;
        let result = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut length,
        );
        let _ = CloseHandle(process);
        result?;
    }
    Ok(String::from_utf16_lossy(&buffer[..length as usize]).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_this_process() {
        assert_eq!(
            process_path(std::process::id()).unwrap(),
            std::env::current_exe().unwrap()
        );
    }
}
