//! Low-level keyboard and mouse hooks: double Ctrl, left double click and
//! left-held + right click
//!
//! Both hooks run on the desktop thread, whose message loop delivers them.
//! They only look at real input (injected events are skipped, except in
//! end-to-end checks, `UTI_DEBUG_KEYS`) and pass every event on, except the right click of a left-held + right click.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::time::Instant;

use uti_core::click::DoubleClickDetector;
use uti_core::detector::{DoubleTapDetector, KeyEvent};
use uti_core::vk::{is_ctrl, TapFilter};
use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_BACK, VK_LBUTTON, VK_MBUTTON, VK_OEM_CLEAR, VK_RBUTTON,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, SetWindowsHookExW, UnhookWindowsHookEx, HC_ACTION, HHOOK, KBDLLHOOKSTRUCT,
    LLKHF_INJECTED, LLMHF_INJECTED, MSLLHOOKSTRUCT, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_KEYDOWN,
    WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SYSKEYDOWN,
    WM_SYSKEYUP,
};

use super::emit;
use crate::desktop::DesktopEvent;

static DESKTOP_DOUBLE_CLICK: AtomicBool = AtomicBool::new(false);
static LEFT_RIGHT_CLICK: AtomicBool = AtomicBool::new(false);

thread_local! {
    static KEYS: RefCell<(TapFilter, DoubleTapDetector)> = RefCell::default();
    static MOUSE: RefCell<Mouse> = RefCell::new(Mouse::default());
}

/// Mouse hook state (desktop thread only).
struct Mouse {
    hook: HHOOK,
    clicks: DoubleClickDetector,
    left_down: bool,
    /// The right press was swallowed, so is its release.
    swallow_right_up: bool,
}

impl Default for Mouse {
    fn default() -> Self {
        Self {
            hook: std::ptr::null_mut(),
            clicks: DoubleClickDetector::new(),
            left_down: false,
            swallow_right_up: false,
        }
    }
}

/// Installs the keyboard hook for double Ctrl (desktop thread).
pub fn install_keyboard() {
    // SAFETY: the hook procedure is a valid `extern "system"` function of
    // this module, which stays loaded.
    let hook = unsafe {
        SetWindowsHookExW(
            WH_KEYBOARD_LL,
            Some(keyboard_proc),
            GetModuleHandleW(std::ptr::null()),
            0,
        )
    };
    if hook.is_null() {
        eprintln!("Keyboard hook failed: {}", std::io::Error::last_os_error());
    }
}

/// Records which mouse triggers are on (any thread); the desktop thread
/// applies them in [`sync_mouse_hook`].
pub fn set_mouse_triggers(desktop_double_click: bool, left_right_click: bool) {
    DESKTOP_DOUBLE_CLICK.store(desktop_double_click, Ordering::Relaxed);
    LEFT_RIGHT_CLICK.store(left_right_click, Ordering::Relaxed);
}

/// Installs the mouse hook while a mouse trigger is on, removes it otherwise
/// (desktop thread). Without mouse triggers no mouse input is watched.
pub fn sync_mouse_hook() {
    let needed =
        DESKTOP_DOUBLE_CLICK.load(Ordering::Relaxed) || LEFT_RIGHT_CLICK.load(Ordering::Relaxed);
    MOUSE.with_borrow_mut(|mouse| {
        // SAFETY: as for the keyboard hook; `mouse.hook` is ours.
        unsafe {
            if needed && mouse.hook.is_null() {
                mouse.hook = SetWindowsHookExW(
                    WH_MOUSE_LL,
                    Some(mouse_proc),
                    GetModuleHandleW(std::ptr::null()),
                    0,
                );
                if mouse.hook.is_null() {
                    eprintln!("Mouse hook failed: {}", std::io::Error::last_os_error());
                }
            } else if !needed && !mouse.hook.is_null() {
                UnhookWindowsHookEx(mouse.hook);
                *mouse = Mouse::default();
            }
        }
    });
}

/// Whether to act on an event that is injected or not.
fn counts(injected: bool) -> bool {
    static CHECKS: OnceLock<bool> = OnceLock::new();
    !injected || *CHECKS.get_or_init(|| std::env::var_os("UTI_DEBUG_KEYS").is_some())
}

/// Whether a mouse button was pressed since the last key: Ctrl + click twice
/// is no double Ctrl. Asked instead of watched: a mouse hook would see every
/// movement of the mouse.
fn clicked() -> bool {
    [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON]
        .into_iter()
        // SAFETY: a plain query. The lowest bit means pressed since the last one.
        .filter(|&button| unsafe { GetAsyncKeyState(i32::from(button)) } & 1 != 0)
        // Not `any`: each has to be asked, or it counts for the next key.
        .count()
        > 0
}

/// Whether a key other than Ctrl is held: Ctrl pressed twice then belongs to
/// that key, as in a game.
fn other_key_held() -> bool {
    (VK_BACK..=VK_OEM_CLEAR).any(|vk| {
        !is_ctrl(u32::from(vk))
            // SAFETY: a plain query. The highest bit means held.
            && unsafe { GetAsyncKeyState(i32::from(vk)) } < 0
    })
}

unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for WH_KEYBOARD_LL with HC_ACTION, lparam points to a KBDLLHOOKSTRUCT.
        let info = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
        let down = match wparam as u32 {
            WM_KEYDOWN | WM_SYSKEYDOWN => Some(true),
            WM_KEYUP | WM_SYSKEYUP => Some(false),
            _ => None,
        };
        if let Some(down) = down.filter(|_| counts(info.flags & LLKHF_INJECTED != 0)) {
            let fired = KEYS.with_borrow_mut(|(filter, detector)| {
                if clicked() {
                    detector.feed(KeyEvent::OtherDown, Instant::now());
                }
                let event = filter.classify(info.vkCode, down);
                event
                    .filter(|e| *e != KeyEvent::CtrlDown || !other_key_held())
                    .is_some_and(|e| detector.feed(e, Instant::now()))
            });
            if fired {
                emit(DesktopEvent::Toggle);
            }
        }
    }
    // SAFETY: passing the event on unchanged.
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for WH_MOUSE_LL with HC_ACTION, lparam points to an MSLLHOOKSTRUCT.
        let info = unsafe { &*(lparam as *const MSLLHOOKSTRUCT) };
        if counts(info.flags & LLMHF_INJECTED != 0) && mouse_event(wparam as u32) {
            return 1;
        }
    }
    // SAFETY: passing the event on unchanged.
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
}

/// Handles one real mouse button event; `true` swallows it.
fn mouse_event(message: u32) -> bool {
    let mut event = None;
    let swallow = MOUSE.with_borrow_mut(|mouse| match message {
        WM_LBUTTONDOWN => {
            mouse.left_down = true;
            if DESKTOP_DOUBLE_CLICK.load(Ordering::Relaxed) && mouse.clicks.press(Instant::now()) {
                event = Some(DesktopEvent::DoubleClicked);
            }
            false
        },
        WM_LBUTTONUP => {
            mouse.left_down = false;
            false
        },
        WM_RBUTTONDOWN if mouse.left_down && LEFT_RIGHT_CLICK.load(Ordering::Relaxed) => {
            mouse.swallow_right_up = true;
            event = Some(DesktopEvent::LeftRightClicked);
            true
        },
        WM_RBUTTONUP => std::mem::take(&mut mouse.swallow_right_up),
        _ => false,
    });
    if let Some(event) = event {
        emit(event);
    }
    swallow
}
