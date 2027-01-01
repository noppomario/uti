//! The GTK window's HWND: placement, stacking, taskbar and focus
//!
//! GTK 4 has no API to move a toplevel, so these work on the native window
//! GDK created.

use std::cell::RefCell;
use std::sync::atomic::{AtomicIsize, AtomicPtr, Ordering};

use gtk::glib::translate::ToGlibPtr;
use gtk::prelude::*;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{SendInput, INPUT, INPUT_MOUSE};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, CallWindowProcW, GetAncestor, GetClassNameW, GetCursorPos,
    GetForegroundWindow, GetWindow, GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId,
    IsWindow, IsWindowVisible, SendMessageTimeoutW, SendMessageW, SetForegroundWindow,
    SetWindowLongPtrW, SetWindowPos, WindowFromPoint, EVENT_SYSTEM_FOREGROUND, GA_ROOT,
    GWLP_HWNDPARENT, GWLP_WNDPROC, GWL_EXSTYLE, GW_ENABLEDPOPUP, GW_OWNER, HWND_NOTOPMOST,
    HWND_TOPMOST, MA_NOACTIVATE, MINMAXINFO, SMTO_ABORTIFHUNG, SWP_FRAMECHANGED, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, WINEVENT_OUTOFCONTEXT, WM_GETMINMAXINFO,
    WM_IME_COMPOSITION, WM_IME_ENDCOMPOSITION, WM_IME_NOTIFY, WM_IME_STARTCOMPOSITION,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_RBUTTONDOWN, WM_RBUTTONUP,
    WNDPROC, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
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

/// The last window of another app that had the focus.
static LAST_APP: AtomicPtr<std::ffi::c_void> = AtomicPtr::new(std::ptr::null_mut());

/// The window that has the keyboard focus, or had it before the user went to
/// the taskbar to click uti's icon.
pub fn focused_app() -> HWND {
    // SAFETY: no arguments.
    let focused = unsafe { GetForegroundWindow() };
    if focused.is_null() || is_taskbar(focused) || is_helper(focused) {
        LAST_APP.load(Ordering::Acquire)
    } else {
        focused
    }
}

/// Whether `hwnd` is a window of uti that nobody goes back to: the popup, or
/// the hidden window that the menu of the tray icon gives the focus.
fn is_helper(hwnd: HWND) -> bool {
    // SAFETY: plain queries.
    unsafe {
        is_own(hwnd)
            && (IsWindowVisible(hwnd) == 0
                || GetWindowLongPtrW(hwnd, GWL_EXSTYLE) & WS_EX_TOOLWINDOW as isize != 0)
    }
}

/// Whether `hwnd` is a window of this process.
fn is_own(hwnd: HWND) -> bool {
    let mut pid = 0;
    // SAFETY: writes the owner of `hwnd` to `pid`.
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    pid == std::process::id()
}

/// Class name of `hwnd`.
fn class_name(hwnd: HWND) -> String {
    let mut name = [0u16; 64];
    // SAFETY: `name` is large enough for the given length.
    let len = unsafe { GetClassNameW(hwnd, name.as_mut_ptr(), name.len() as i32) };
    String::from_utf16_lossy(&name[..len.max(0) as usize])
}

/// Whether `hwnd` is the taskbar or the panel of its hidden icons.
fn is_taskbar(hwnd: HWND) -> bool {
    matches!(
        class_name(hwnd).as_str(),
        "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "NotifyIconOverflowWindow"
            | "TopLevelWindowForOverflowXamlIsland"
    )
}

/// Whether a window of uti other than `popup` and its popovers has the focus.
pub fn is_other_own_window_focused(popup: HWND) -> bool {
    // SAFETY: plain queries.
    unsafe {
        let focused = GetForegroundWindow();
        let mut pid = 0;
        if !focused.is_null() {
            GetWindowThreadProcessId(focused, &mut pid);
        }
        pid == std::process::id()
            && focused != popup
            && GetWindow(focused, GW_OWNER) != popup
            && IsWindowVisible(focused) != 0
    }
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

/// GDK's window procedure, the same for every window it creates.
static GDK_PROC: AtomicIsize = AtomicIsize::new(0);

thread_local! {
    /// The window whose input method messages go to its popovers.
    static IME_WINDOW: RefCell<Option<gtk::glib::WeakRef<gtk::Window>>> = const { RefCell::new(None) };
}

/// Buttons held during a mouse message, in its `wparam`.
const MK_LBUTTON: WPARAM = 0x1;
const MK_RBUTTON: WPARAM = 0x2;

type Proc = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;

/// Puts `proc` before GDK's window procedure of `hwnd` (once).
fn subclass(hwnd: HWND, proc: Proc) {
    // SAFETY: a window of this thread; `proc` hands on to GDK's procedure.
    unsafe {
        let current = GetWindowLongPtrW(hwnd, GWLP_WNDPROC);
        if current != proc as *const () as isize {
            GDK_PROC.store(current, Ordering::Release);
            SetWindowLongPtrW(hwnd, GWLP_WNDPROC, proc as *const () as isize);
        }
    }
}

/// GDK's own handling of a message.
unsafe fn gdk_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: stored by `subclass` before any window uses our procedures.
    unsafe {
        let proc: WNDPROC = std::mem::transmute(GDK_PROC.load(Ordering::Acquire));
        CallWindowProcW(proc, hwnd, msg, wparam, lparam)
    }
}

/// Tells GDK where the pointer is before a button message of `hwnd`: GTK
/// gives a click to the widget it last saw the pointer on, which can be
/// another one.
///
/// - Windows makes up `WM_MOUSEMOVE` once nothing else is waiting, so a
///   button can come before the move. A menu that opened under the pointer
///   while the right button was down then took its first click for one
///   outside of it.
/// - After a new layout, GTK repeats the last move for the window the pointer
///   was in, even if it is in a popover by now, or the other way round.
unsafe fn point_before_button(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) {
    // The state from before the button, as for any motion.
    let (held, press) = match msg {
        WM_LBUTTONDOWN => (wparam & !MK_LBUTTON, true),
        WM_RBUTTONDOWN => (wparam & !MK_RBUTTON, true),
        WM_LBUTTONUP => (wparam | MK_LBUTTON, false),
        WM_RBUTTONUP => (wparam | MK_RBUTTON, false),
        _ => return,
    };
    // SAFETY: messages for our own windows.
    unsafe {
        gdk_proc(hwnd, WM_MOUSEMOVE, held, lparam);
        if !press {
            return;
        }
        // GDK ignores a move to the same place, but not to another window.
        if let Some(other) = other_window(hwnd) {
            gdk_proc(other, WM_MOUSEMOVE, held, lparam);
            gdk_proc(hwnd, WM_MOUSEMOVE, held, lparam);
        }
    }
}

/// The main window of a popover, or the popover shown over the main window.
fn other_window(hwnd: HWND) -> Option<HWND> {
    // SAFETY: plain queries.
    unsafe {
        let owner = GetWindow(hwnd, GW_OWNER);
        if !owner.is_null() {
            return Some(owner);
        }
        let popup = GetWindow(hwnd, GW_ENABLEDPOPUP);
        let ours = !popup.is_null()
            && popup != hwnd
            && GetWindowLongPtrW(popup, GWLP_WNDPROC) == popup_proc as *const () as isize;
        ours.then_some(popup)
    }
}

/// Clicks in `popup` leave the focus with its owner. Otherwise the first
/// click activated the popup's window: the owner lost the focus, which hid
/// it or closed its levels, and the click was lost.
pub fn keep_focus_on_click(popup: HWND) {
    subclass(popup, popup_proc);
}

unsafe extern "system" fn popup_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: a message for our own window.
    unsafe {
        if msg == WM_MOUSEACTIVATE {
            // Another app had the focus: this click takes it, for the owner.
            let owner = GetWindow(hwnd, GW_OWNER);
            if !owner.is_null() && GetForegroundWindow() != owner {
                SetForegroundWindow(owner);
            }
            return MA_NOACTIVATE as LRESULT;
        }
        point_before_button(hwnd, msg, wparam, lparam);
        gdk_proc(hwnd, msg, wparam, lparam)
    }
}

/// Hands the input method's messages for `window` to the popover with the
/// focused text field: Windows sends them to the active window, while GTK
/// expects them at the field's own.
pub fn forward_ime(hwnd: HWND, window: &gtk::Window) {
    IME_WINDOW.with_borrow_mut(|w| *w = Some(window.downgrade()));
    subclass(hwnd, window_proc);
}

/// The popover window of the focused field, if it is not in `hwnd` itself.
fn focused_popup(hwnd: HWND) -> Option<HWND> {
    let window = IME_WINDOW.with_borrow(|w| w.as_ref().and_then(gtk::glib::WeakRef::upgrade))?;
    let native = GtkWindowExt::focus(&window)?.native()?;
    self::hwnd(&native).filter(|&popup| popup != hwnd)
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: a message for our own window, sent on to another of ours.
    unsafe {
        if matches!(
            msg,
            WM_IME_STARTCOMPOSITION | WM_IME_COMPOSITION | WM_IME_ENDCOMPOSITION | WM_IME_NOTIFY
        ) {
            if let Some(popup) = focused_popup(hwnd) {
                return SendMessageW(popup, msg, wparam, lparam);
            }
        }
        point_before_button(hwnd, msg, wparam, lparam);
        let result = gdk_proc(hwnd, msg, wparam, lparam);
        // For a window that is not resizable, GDK allows only the size it has,
        // so that Windows refused the new one that GDK itself asks for.
        if msg == WM_GETMINMAXINFO {
            let info = &mut *(lparam as *mut MINMAXINFO);
            let (min, max) = (&mut info.ptMinTrackSize, &mut info.ptMaxTrackSize);
            if (min.x, min.y) == (max.x, max.y) {
                (*min, *max) = (POINT { x: 1, y: 1 }, POINT { x: 32767, y: 32767 });
            }
        }
        result
    }
}

/// Resizes the shown `window` to `width` x `height`: GDK keeps the native
/// size over a new default size.
pub fn resize(hwnd: HWND, window: &gtk::Window, width: i32, height: i32) {
    let Some(surface) = window.surface() else {
        return;
    };
    let physical = |v: i32| (f64::from(v) * surface.scale()).round() as i32;
    let mut now = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: a query and a size change of our own window.
    unsafe {
        if GetWindowRect(hwnd, &mut now) == 0 {
            return;
        }
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            0,
            0,
            now.right - now.left + physical(width - window.width()),
            now.bottom - now.top + physical(height - window.height()),
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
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

/// Gives the focus back after uti hid, unless the user has already moved on to
/// another window: to `previous`, or to the app used last if the popup was
/// pinned meanwhile.
pub fn restore_focus(previous: HWND) {
    let last = LAST_APP.load(Ordering::Acquire);
    // SAFETY: plain queries.
    let use_last = unsafe {
        !previous.is_null()
            && !is_own(previous)
            && !last.is_null()
            && IsWindow(last) != 0
            && IsWindowVisible(last) != 0
    };
    let previous = if use_last { last } else { previous };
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

/// How many items of a list view are selected (`commctrl.h`).
const LVM_GETSELECTEDCOUNT: u32 = 0x1032;

/// How long Explorer may take to answer, in milliseconds.
const EXPLORER_TIMEOUT: u32 = 200;

/// Whether the pointer is over the desktop background (Explorer's
/// `Progman` / `WorkerW` windows) and the click there was on no icon: one on an
/// icon selects it, one next to them clears the selection.
pub fn pointer_on_desktop() -> bool {
    let Some(at) = pointer() else { return false };
    // SAFETY: queries; the message has no pointers and a time limit.
    unsafe {
        let under = WindowFromPoint(at);
        if !matches!(class_name(GetAncestor(under, GA_ROOT)).as_str(), "Progman" | "WorkerW") {
            return false;
        }
        let mut selected = 0;
        if class_name(under) == "SysListView32" {
            let (flags, limit) = (SMTO_ABORTIFHUNG, EXPLORER_TIMEOUT);
            let answered =
                SendMessageTimeoutW(under, LVM_GETSELECTEDCOUNT, 0, 0, flags, limit, &mut selected);
            // Maybe on an icon, which then opens.
            if answered == 0 {
                return false;
            }
        }
        selected == 0
    }
}

/// Reports windows of other processes taking the foreground as clicks
/// outside (desktop thread). GTK sees focus loss only if the window had the
/// focus; this also covers a click on the taskbar or the desktop.
pub fn watch_foreground() {
    // SAFETY: no arguments.
    let focused = unsafe { GetForegroundWindow() };
    if !focused.is_null() && !is_own(focused) && !is_taskbar(focused) {
        LAST_APP.store(focused, Ordering::Release);
    }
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
        if !is_taskbar(hwnd) {
            LAST_APP.store(hwnd, Ordering::Release);
        }
        emit(DesktopEvent::ShellPressed);
    }
}
