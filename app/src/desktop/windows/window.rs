//! The GTK window's HWND: placement, stacking, taskbar and focus
//!
//! GTK 4 has no API to move a toplevel, so these work on the native window
//! GDK created.

use gtk::glib::translate::ToGlibPtr;
use gtk::prelude::*;
use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{SendInput, INPUT, INPUT_MOUSE};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, GetAncestor, GetClassNameW, GetCursorPos, GetForegroundWindow,
    GetWindowLongPtrW, GetWindowThreadProcessId, IsWindow, SetForegroundWindow, SetWindowLongPtrW,
    SetWindowPos, WindowFromPoint, EVENT_SYSTEM_FOREGROUND, GA_ROOT, GWLP_HWNDPARENT, GWL_EXSTYLE,
    HWND_NOTOPMOST, HWND_TOPMOST, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER, WINEVENT_OUTOFCONTEXT, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
};

use super::emit;
use crate::desktop::DesktopEvent;
use crate::state::place::{place, Rect};

extern "C" {
    // gdk/win32/gdkwin32misc.h; exported by the GTK DLL the app links.
    fn gdk_win32_surface_get_handle(surface: *mut gtk::gdk::ffi::GdkSurface) -> HWND;
}

/// The native window of `window` (a window or popover), once realized.
pub fn hwnd(window: &impl IsA<gtk::Native>) -> Option<HWND> {
    let surface = window.as_ref().surface()?;
    if !surface.type_().name().starts_with("GdkWin32") {
        return None;
    }
    // SAFETY: a GdkWin32Surface, kept alive by `surface` during the call.
    let hwnd = unsafe { gdk_win32_surface_get_handle(surface.to_glib_none().0) };
    (!hwnd.is_null()).then_some(hwnd)
}

/// The pointer position in physical pixels.
pub fn pointer() -> Option<POINT> {
    let mut at = POINT { x: 0, y: 0 };
    // SAFETY: writes to `at`.
    (unsafe { GetCursorPos(&mut at) } != 0).then_some(at)
}

/// The window that has the keyboard focus.
pub fn foreground() -> HWND {
    // SAFETY: no arguments.
    unsafe { GetForegroundWindow() }
}

/// Moves `hwnd` so the visible part of `window` (without the shadow GTK
/// draws around it) opens at `pointer`, inside that monitor's work area.
pub fn move_to_pointer(hwnd: HWND, window: &gtk::Window, pointer: POINT) {
    let Some(surface) = window.surface() else {
        return;
    };
    let scale = surface.scale();
    let (shadow_x, shadow_y) = window.surface_transform();
    let (mut width, mut height) = (window.width(), window.height());
    if width <= 0 || height <= 0 {
        (width, height) = window.default_size();
    }
    let physical = |v: f64| (v * scale).round() as i32;
    // SAFETY: plain queries and a move of our own window.
    unsafe {
        let monitor = MonitorFromPoint(pointer, MONITOR_DEFAULTTONEAREST);
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(monitor, &mut info) == 0 {
            return;
        }
        let w = info.rcWork;
        let area = Rect {
            left: w.left,
            top: w.top,
            right: w.right,
            bottom: w.bottom,
        };
        let size = (physical(f64::from(width)), physical(f64::from(height)));
        let (x, y) = place((pointer.x, pointer.y), size, area);
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            x - physical(shadow_x),
            y - physical(shadow_y),
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

/// Keeps the window off the taskbar and Alt+Tab, like the GNOME extension
/// keeps it off the dash.
pub fn hide_from_taskbar(hwnd: HWND) {
    // SAFETY: style changes of our own window.
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let wanted = (style | WS_EX_TOOLWINDOW as isize) & !(WS_EX_APPWINDOW as isize);
        if style != wanted {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, wanted);
            SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                0,
                0,
                0,
                0,
                SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }
}

/// Makes `owner` own popup `popup`: Windows keeps an owned window above its
/// owner, also when the owner is topmost (GDK's popups have no owner, so a
/// topmost main window covered its popovers).
pub fn set_owner(popup: HWND, owner: HWND) {
    // SAFETY: both are this process's windows; GWLP_HWNDPARENT sets the owner.
    unsafe {
        SetWindowLongPtrW(popup, GWLP_HWNDPARENT, owner as isize);
        SetWindowPos(popup, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
}

/// Keeps the window above all others, or stops doing so.
pub fn set_topmost(hwnd: HWND, above: bool) {
    let after = if above { HWND_TOPMOST } else { HWND_NOTOPMOST };
    // SAFETY: z-order change of our own window.
    unsafe { SetWindowPos(hwnd, after, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
}

/// Lets this process take the foreground.
///
/// Windows only allows that to the process that received the last input,
/// and a keyboard hook does not count: an empty mouse event sent by uti does.
pub fn claim_input() {
    let input = INPUT {
        r#type: INPUT_MOUSE,
        // SAFETY: plain integers, for which zero is valid (no movement).
        Anonymous: unsafe { std::mem::zeroed() },
    };
    // SAFETY: one fully initialized INPUT.
    unsafe { SendInput(1, &input, size_of::<INPUT>() as i32) };
}

/// Brings the window to the foreground so it gets keyboard input.
///
/// Attaching to the focused thread's input is the last resort: it can lose
/// the focus again when undone. A window shown without the foreground would
/// never lose it, so a click elsewhere would not hide it.
pub fn activate(hwnd: HWND) {
    // SAFETY: plain Win32 calls; the input attachment is undone right away.
    unsafe {
        if GetForegroundWindow() == hwnd {
            return;
        }
        claim_input();
        SetForegroundWindow(hwnd);
        let focused = GetForegroundWindow();
        if focused == hwnd {
            return;
        }
        let me = GetCurrentThreadId();
        let other = GetWindowThreadProcessId(focused, std::ptr::null_mut());
        let attached = other != 0 && other != me && AttachThreadInput(me, other, 1) != 0;
        BringWindowToTop(hwnd);
        SetForegroundWindow(hwnd);
        if attached {
            AttachThreadInput(me, other, 0);
        }
    }
}

/// Gives the focus back to `previous` after uti hid, unless the user has
/// already moved on to another window.
pub fn restore_focus(previous: HWND) {
    // SAFETY: plain queries; `previous` is checked to still exist.
    unsafe {
        if previous.is_null() || IsWindow(previous) == 0 {
            return;
        }
        let focused = GetForegroundWindow();
        if focused == previous {
            return;
        }
        let mut pid = 0;
        if !focused.is_null() {
            GetWindowThreadProcessId(focused, &mut pid);
        }
        if focused.is_null() || pid == std::process::id() {
            SetForegroundWindow(previous);
        }
    }
}

/// Whether the pointer is over the desktop background (Explorer's
/// `Progman` / `WorkerW` windows).
pub fn pointer_on_desktop() -> bool {
    let Some(at) = pointer() else { return false };
    let mut name = [0u16; 32];
    // SAFETY: `name` is large enough for the given length.
    let len = unsafe {
        let root = GetAncestor(WindowFromPoint(at), GA_ROOT);
        GetClassNameW(root, name.as_mut_ptr(), name.len() as i32)
    };
    let class = String::from_utf16_lossy(&name[..len.max(0) as usize]);
    matches!(class.as_str(), "Progman" | "WorkerW")
}

/// Reports windows of other processes taking the foreground as clicks
/// outside (desktop thread). GTK sees focus loss only if the window had the
/// focus; this also covers a click on the taskbar or the desktop.
pub fn watch_foreground() {
    // SAFETY: an out-of-context hook delivered through this thread's message
    // loop; the callback is a valid `extern "system"` function.
    let hook = unsafe {
        SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            std::ptr::null_mut(),
            Some(foreground_changed),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        )
    };
    if hook.is_null() {
        eprintln!("Foreground watch failed");
    }
}

unsafe extern "system" fn foreground_changed(
    _hook: HWINEVENTHOOK,
    _event: u32,
    hwnd: HWND,
    _object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    let mut pid = 0;
    // SAFETY: writes the owner of `hwnd` to `pid`.
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    if pid != 0 && pid != std::process::id() {
        emit(DesktopEvent::ShellPressed);
    }
}
