//! Launch at login via the per-user `Run` registry key
//!
//! The value holds the exe's current path, so moving the portable folder
//! needs the setting turned off and on again.

use std::io;

use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows_sys::Win32::System::Registry::{
    RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ,
    RRF_RT_REG_BINARY, RRF_RT_REG_SZ,
};

use crate::sys::wide;

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Where the Settings app and the Task Manager turn an entry of [`RUN_KEY`] off
/// and on: an odd first byte means off.
const APPROVED_KEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const VALUE_NAME: &str = "uti";

/// Whether uti starts at login.
pub fn is_enabled() -> bool {
    let (key, name) = (wide(RUN_KEY), wide(VALUE_NAME));
    // SAFETY: valid NUL-terminated strings; no data is read.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    status == ERROR_SUCCESS && !is_turned_off()
}

/// Whether the user has turned uti off in the Settings app or Task Manager.
fn is_turned_off() -> bool {
    let (key, name) = (wide(APPROVED_KEY), wide(VALUE_NAME));
    let mut data = [0u8; 64];
    let mut size = data.len() as u32;
    // SAFETY: valid NUL-terminated strings; `data` takes at most `size` bytes.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_BINARY,
            std::ptr::null_mut(),
            data.as_mut_ptr().cast(),
            &mut size,
        )
    };
    status == ERROR_SUCCESS && size > 0 && data[0] & 1 == 1
}

/// Makes uti start at login (minimized), or stops it.
///
/// # Errors
///
/// When the exe path is unknown or the registry cannot be written.
pub fn set_enabled(enabled: bool) -> io::Result<()> {
    let (key, name) = (wide(RUN_KEY), wide(VALUE_NAME));
    let status = if enabled {
        let exe = std::env::current_exe()?;
        let approved = wide(APPROVED_KEY);
        // SAFETY: valid NUL-terminated strings. No such value means on.
        unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, approved.as_ptr(), name.as_ptr()) };
        let command = wide(&format!("\"{}\" --minimized", exe.display()));
        // SAFETY: `command` is a NUL-terminated UTF-16 string of the given byte length.
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                REG_SZ,
                command.as_ptr().cast(),
                (command.len() * 2) as u32,
            )
        }
    } else {
        // SAFETY: valid NUL-terminated strings.
        match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) } {
            ERROR_FILE_NOT_FOUND => ERROR_SUCCESS,
            s => s,
        }
    };
    if status == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(status as i32))
    }
}
