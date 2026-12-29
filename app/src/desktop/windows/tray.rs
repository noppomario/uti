//! Tray icon: left click toggles the window, the right-click menu shows it,
//! opens Settings or quits (the GNOME extension's panel menu)

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, LPARAM, POINT};
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconFromResourceEx, CreatePopupMenu, DestroyMenu, GetCursorPos,
    GetSystemMetrics, LoadIconW, PostMessageW, RegisterWindowMessageW, SetForegroundWindow,
    TrackPopupMenu, HICON, IDI_APPLICATION, LR_DEFAULTCOLOR, MF_SEPARATOR, MF_STRING, SM_CXSMICON,
    TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_CONTEXTMENU, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_NULL, WM_RBUTTONUP,
};

use super::{emit, WM_APP_TRAY};
use crate::desktop::DesktopEvent;
use crate::i18n::t;
use crate::sys::wide;

/// The app icon, decoded by Windows (PNG inside icon resources is allowed).
const ICON_PNG: &[u8] =
    include_bytes!("../../../packaging/icons/hicolor/32x32/apps/io.github.noppomario.uti.png");

const ICON_ID: u32 = 1;
const CMD_SHOW: usize = 1;
const CMD_SETTINGS: usize = 2;
const CMD_QUIT: usize = 3;

/// Menu texts in the main window's language, read on the main thread.
#[derive(Clone)]
pub struct Labels {
    show: String,
    settings: String,
    quit: String,
}

impl Labels {
    /// Texts for the current language.
    pub fn current() -> Self {
        Self {
            show: t("main.tray.show").to_string(),
            settings: t("main.tray.settings").to_string(),
            quit: t("main.tray.quit").to_string(),
        }
    }
}

/// Texts for the next menu.
static LABELS: Mutex<Option<Labels>> = Mutex::new(None);

/// Sets the menu's texts to the current language (main thread).
pub fn update_labels() {
    if let Ok(mut labels) = LABELS.lock() {
        *labels = Some(Labels::current());
    }
}

/// The icon was removed for good.
static ENDED: AtomicBool = AtomicBool::new(false);

thread_local! {
    /// When the left button went down on the icon.
    static PRESSED: Cell<Option<Instant>> = const { Cell::new(None) };
    /// The left button went down for the second time of a double click.
    static DOUBLE: Cell<bool> = const { Cell::new(false) };
    static TASKBAR_CREATED: Cell<u32> = const { Cell::new(0) };
}

/// Adds the icon (desktop thread).
pub fn init(hwnd: HWND) {
    let name = wide("TaskbarCreated");
    // SAFETY: NUL-terminated string.
    TASKBAR_CREATED.set(unsafe { RegisterWindowMessageW(name.as_ptr()) });
    add(hwnd);
}

/// Whether `message` says Explorer restarted (the icon must be added again).
pub fn is_taskbar_created(message: u32) -> bool {
    let id = TASKBAR_CREATED.get();
    id != 0 && message == id
}

/// How often adding the icon is tried, and the pause in between: right after
/// the login, the taskbar takes a while.
const TRIES: u32 = 30;
const PAUSE: Duration = Duration::from_secs(2);

/// Adds the icon to the notification area, on a thread of its own: a busy
/// taskbar takes seconds to answer, and the desktop thread's hooks would hold
/// up every key meanwhile.
pub fn add(hwnd: HWND) {
    let window = hwnd as usize;
    let spawned = std::thread::Builder::new().name("uti-tray".into()).spawn(move || {
        for _ in 0..TRIES {
            if ENDED.load(Ordering::Acquire) || try_add(window as HWND) {
                return;
            }
            std::thread::sleep(PAUSE);
        }
        eprintln!("Tray icon failed");
    });
    if let Err(e) = spawned {
        eprintln!("Tray icon thread failed to start: {e}");
    }
}

/// Adds the icon once; whether it is there then.
fn try_add(hwnd: HWND) -> bool {
    let mut data = icon_data(hwnd);
    data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    data.uCallbackMessage = WM_APP_TRAY;
    data.hIcon = icon();
    for (dst, src) in data.szTip.iter_mut().zip("uti".encode_utf16()) {
        *dst = src;
    }
    // SAFETY: `data` is fully initialized for NIM_ADD.
    // Adding also fails for one that was added although the taskbar
    // answered too late to say so.
    unsafe { Shell_NotifyIconW(NIM_ADD, &data) != 0 || Shell_NotifyIconW(NIM_MODIFY, &data) != 0 }
}

/// Removes the icon (any thread).
pub fn remove(hwnd: HWND) {
    ENDED.store(true, Ordering::Release);
    let data = icon_data(hwnd);
    // SAFETY: identifies our icon by window and id.
    unsafe { Shell_NotifyIconW(NIM_DELETE, &data) };
}

/// Handles a tray notification (`lparam` holds the mouse message).
pub fn notified(hwnd: HWND, lparam: LPARAM) {
    match lparam as u32 & 0xFFFF {
        WM_LBUTTONDOWN => PRESSED.set(Some(Instant::now())),
        // The second click of a double click: whoever double-clicks an icon
        // wants the window, not to hide it again.
        WM_LBUTTONDBLCLK => DOUBLE.set(true),
        WM_LBUTTONUP if DOUBLE.take() => emit(DesktopEvent::Show),
        WM_LBUTTONUP => {
            let pressed = PRESSED.take().unwrap_or_else(Instant::now);
            emit(DesktopEvent::TrayClicked(pressed));
        },
        WM_RBUTTONUP | WM_CONTEXTMENU => menu(hwnd),
        _ => {},
    }
}

fn icon_data(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: ICON_ID,
        // SAFETY: all-zero is a valid NOTIFYICONDATAW.
        ..unsafe { std::mem::zeroed() }
    }
}

fn icon() -> HICON {
    // SAFETY: ICON_PNG is a complete PNG image; the size comes from the system.
    unsafe {
        let size = GetSystemMetrics(SM_CXSMICON);
        let icon = CreateIconFromResourceEx(
            ICON_PNG.as_ptr(),
            ICON_PNG.len() as u32,
            1,
            0x0003_0000,
            size,
            size,
            LR_DEFAULTCOLOR,
        );
        if icon.is_null() {
            LoadIconW(std::ptr::null_mut(), IDI_APPLICATION)
        } else {
            icon
        }
    }
}

/// Shows the right-click menu at the pointer and acts on the choice.
fn menu(hwnd: HWND) {
    let labels = LABELS.lock().ok().and_then(|labels| labels.clone());
    let command = labels.map(|labels| {
        let items = [
            (CMD_SHOW, wide(&labels.show)),
            (CMD_SETTINGS, wide(&labels.settings)),
            (CMD_QUIT, wide(&labels.quit)),
        ];
        // SAFETY: the menu and strings live until the menu is destroyed below.
        unsafe {
            let menu = CreatePopupMenu();
            for (id, text) in &items {
                if *id == CMD_QUIT {
                    AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
                }
                AppendMenuW(menu, MF_STRING, *id, text.as_ptr());
            }
            let mut at = POINT { x: 0, y: 0 };
            GetCursorPos(&mut at);
            // Without this the menu stays open when clicking elsewhere.
            SetForegroundWindow(hwnd);
            let chosen = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON,
                at.x,
                at.y,
                0,
                hwnd,
                std::ptr::null(),
            );
            PostMessageW(hwnd, WM_NULL, 0, 0);
            DestroyMenu(menu);
            chosen as usize
        }
    });
    match command {
        Some(CMD_SHOW) => emit(DesktopEvent::Show),
        Some(CMD_SETTINGS) => emit(DesktopEvent::OpenSettings),
        Some(CMD_QUIT) => emit(DesktopEvent::Quit),
        _ => {},
    }
}
