//! Reads clipboard text after `WM_CLIPBOARDUPDATE`
//!
//! Content that password managers and similar apps mark as private (the
//! formats Windows' own clipboard history honors) is skipped. While the
//! writer still holds the clipboard, the read is retried from a timer.
//!
//! This runs on a thread of its own: Windows has the writer deliver its data
//! only when it is read, and one that is busy would hold the input hooks of
//! the desktop thread, and with them every key and click of the user.

use windows_sys::Win32::Foundation::{HGLOBAL, HWND};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    RegisterClipboardFormatW,
};
use windows_sys::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows_sys::Win32::System::Ole::CF_UNICODETEXT;

use crate::clipboard::MAX_BYTES;
use crate::sys::wide;

/// Formats whose presence means "do not record this".
const PRIVATE_FORMATS: [&str; 2] =
    ["ExcludeClipboardContentFromMonitorProcessing", "Clipboard Viewer Ignore"];

/// Holds a DWORD; 0 means "keep out of clipboard history".
const HISTORY_FORMAT: &str = "CanIncludeInClipboardHistory";

/// Another process holds the clipboard open.
pub struct Busy;

/// The clipboard's text, unless there is none or it is marked private.
pub fn read_text(hwnd: HWND) -> Result<Option<String>, Busy> {
    // SAFETY: format queries need no open clipboard.
    if unsafe { IsClipboardFormatAvailable(CF_UNICODETEXT as u32) } == 0 {
        return Ok(None);
    }
    let _open = Open::new(hwnd).ok_or(Busy)?;
    // Only now can nobody replace the content that is looked at.
    // SAFETY: as above.
    if PRIVATE_FORMATS
        .iter()
        .any(|f| unsafe { IsClipboardFormatAvailable(format(f)) } != 0)
    {
        return Ok(None);
    }
    Ok(read_open())
}

/// Reads the open clipboard.
fn read_open() -> Option<String> {
    // SAFETY: the clipboard is open for this thread until `_open` drops; the
    // handles stay valid until then and are only read.
    unsafe {
        let history = format(HISTORY_FORMAT);
        if IsClipboardFormatAvailable(history) != 0 {
            let flag = locked(GetClipboardData(history)).filter(|flag| flag.bytes() >= 4)?;
            if flag.ptr.cast::<u32>().read_unaligned() == 0 {
                return None;
            }
        }
        let text = locked(GetClipboardData(CF_UNICODETEXT as u32))?;
        if text.bytes() / 2 > MAX_BYTES {
            return None;
        }
        let units = std::slice::from_raw_parts(text.ptr.cast::<u16>(), text.bytes() / 2);
        let end = units.iter().position(|&u| u == 0).unwrap_or(units.len());
        Some(String::from_utf16_lossy(&units[..end]))
    }
}

/// Id of registered clipboard format `name`.
unsafe fn format(name: &str) -> u32 {
    let name = wide(name);
    // SAFETY: NUL-terminated string.
    unsafe { RegisterClipboardFormatW(name.as_ptr()) }
}

/// The clipboard, open until dropped.
struct Open;

impl Open {
    fn new(hwnd: HWND) -> Option<Self> {
        // SAFETY: `hwnd` is a window of this thread.
        (unsafe { OpenClipboard(hwnd) } != 0).then_some(Self)
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: opened in `new`.
        unsafe { CloseClipboard() };
    }
}

/// A locked global memory handle, unlocked on drop.
struct Locked {
    handle: HGLOBAL,
    ptr: *const u8,
}

impl Locked {
    fn bytes(&self) -> usize {
        // SAFETY: a valid global handle.
        unsafe { GlobalSize(self.handle) }
    }
}

impl Drop for Locked {
    fn drop(&mut self) {
        // SAFETY: locked in `locked`.
        unsafe { GlobalUnlock(self.handle) };
    }
}

/// Locks clipboard data `handle`; `None` if absent.
unsafe fn locked(handle: windows_sys::Win32::Foundation::HANDLE) -> Option<Locked> {
    if handle.is_null() {
        return None;
    }
    // SAFETY: clipboard data handles are global memory handles.
    let ptr = unsafe { GlobalLock(handle) }.cast::<u8>().cast_const();
    (!ptr.is_null()).then_some(Locked { handle, ptr })
}
