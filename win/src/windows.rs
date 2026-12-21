//! Win32 glue: the low-level keyboard hook and popup placement / activation

use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{SendInput, INPUT, INPUT_MOUSE};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetCursorPos, GetForegroundWindow, GetMessageW, SetForegroundWindow,
    SetWindowsHookExW, HC_ACTION, KBDLLHOOKSTRUCT, LLKHF_INJECTED, MSG, WH_KEYBOARD_LL, WM_KEYDOWN,
    WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

use crate::place::{place, Rect};
use crate::shared::detector::DoubleTapDetector;
use crate::tap::TapFilter;

static DETECTOR: Mutex<Option<(TapFilter, DoubleTapDetector)>> = Mutex::new(None);
static ON_DOUBLE_CTRL: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

/// Installs a low-level keyboard hook on its own thread and calls
/// `on_double_ctrl` (on that thread) for each double Ctrl tap.
pub fn start_hook(on_double_ctrl: impl Fn() + Send + Sync + 'static) {
    if ON_DOUBLE_CTRL.set(Box::new(on_double_ctrl)).is_err() {
        return;
    }
    *DETECTOR.lock().unwrap_or_else(|e| e.into_inner()) =
        Some((TapFilter::default(), DoubleTapDetector::new()));
    std::thread::spawn(|| unsafe {
        // The hook runs on this thread, which therefore needs a message loop.
        let module = GetModuleHandleW(std::ptr::null());
        let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook_proc), module, 0);
        if hook.is_null() {
            return;
        }
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {}
    });
}

unsafe extern "system" fn hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for WH_KEYBOARD_LL with HC_ACTION, lparam points to a KBDLLHOOKSTRUCT.
        let info = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
        let down = match wparam as u32 {
            WM_KEYDOWN | WM_SYSKEYDOWN => Some(true),
            WM_KEYUP | WM_SYSKEYUP => Some(false),
            _ => None,
        };
        if let Some(down) = down.filter(|_| info.flags & LLKHF_INJECTED == 0) {
            feed(info.vkCode, down);
        }
    }
    // Never swallow keys: the hook only observes.
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
}

fn feed(vk: u32, down: bool) {
    let fired = {
        let mut guard = DETECTOR.lock().unwrap_or_else(|e| e.into_inner());
        let Some((filter, detector)) = guard.as_mut() else {
            return;
        };
        filter.classify(vk, down).is_some_and(|e| detector.feed(e, Instant::now()))
    };
    if fired {
        if let Some(f) = ON_DOUBLE_CTRL.get() {
            f();
        }
    }
}

/// Top-left corner (physical pixels) for a popup of `size` opened at the
/// mouse cursor, inside the work area of the monitor under it.
pub fn popup_position(size: (i32, i32)) -> (i32, i32) {
    unsafe {
        let mut cursor = POINT { x: 0, y: 0 };
        GetCursorPos(&mut cursor);
        let monitor = MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST);
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(monitor, &mut info) == 0 {
            return (cursor.x, cursor.y);
        }
        let w = info.rcWork;
        let area = Rect {
            left: w.left,
            top: w.top,
            right: w.right,
            bottom: w.bottom,
        };
        place((cursor.x, cursor.y), size, area)
    }
}

/// Brings the popup to the foreground so it receives keyboard input.
pub fn activate(window: &slint::Window) {
    let slint_handle = window.window_handle();
    let Ok(handle) = slint_handle.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(h) = handle.as_raw() else {
        return;
    };
    let hwnd = h.hwnd.get() as HWND;
    unsafe {
        // Rounded corners for the frameless window (Windows 11; ignored on 10).
        let corner = DWMWCP_ROUND;
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            (&raw const corner).cast(),
            size_of_val(&corner) as u32,
        );
        if SetForegroundWindow(hwnd) != 0 && GetForegroundWindow() == hwnd {
            return;
        }
        // Windows only lets the process that got the last input take the
        // foreground; an empty mouse input makes this process that one.
        let input: INPUT = INPUT {
            r#type: INPUT_MOUSE,
            ..std::mem::zeroed()
        };
        SendInput(1, &input, size_of::<INPUT>() as i32);
        SetForegroundWindow(hwnd);
    }
}
