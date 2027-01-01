//! Windows: Win32 in place of the GNOME extension and the daemon
//!
//! A thread of its own owns a hidden window (found by a second uti to show
//! the first), the keyboard and mouse hooks or the hotkey, and the tray icon;
//! another one watches the clipboard. They report to the GTK main thread
//! through a channel. Placement, stacking and focus of the GTK window happen on the
//! main thread through its HWND.

mod clipboard;
pub mod drag;
mod drop;
mod glass;
mod hook;
mod tray;
mod window;

use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicPtr, AtomicU32, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use gtk::glib;
use uti_core::vk::Hotkey;
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HWND, LPARAM, LRESULT, POINT, WPARAM,
};
use windows_sys::Win32::System::DataExchange::AddClipboardFormatListener;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, MOD_NOREPEAT};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, ChangeWindowMessageFilterEx, CreateWindowExW, DefWindowProcW,
    DispatchMessageW, FindWindowW, GetMessageW, GetWindowThreadProcessId, KillTimer, PostMessageW,
    RegisterClassW, SetTimer, TranslateMessage, MSG, MSGFLT_ALLOW, WM_APP, WM_CLIPBOARDUPDATE,
    WM_HOTKEY, WM_TIMER, WNDCLASSW, WS_EX_TOOLWINDOW, WS_POPUP,
};

use super::{Desktop, DesktopEvent};
use crate::config::AppConfig;
use crate::sys::wide;

/// Class of the hidden window; a second uti finds the first by it.
const WINDOW_CLASS: &str = "io.github.noppomario.uti.Desktop";

/// Class of the window that is told of clipboard changes.
const CLIPBOARD_CLASS: &str = "io.github.noppomario.uti.Clipboard";

/// Held while uti runs. The hidden window comes some time after the start,
/// and a second start in between would not find it.
const INSTANCE_MUTEX: &str = r"Local\io.github.noppomario.uti.Instance";

/// How long a second start waits for the window of the first.
const INSTANCE_TIMEOUT: Duration = Duration::from_secs(10);

/// Timer that retries a clipboard read while another process holds it.
const CLIPBOARD_TIMER: usize = 1;

/// Clipboard read retries: every 50 ms for up to 2 s.
const CLIPBOARD_RETRY_MS: u32 = 50;
const CLIPBOARD_RETRIES: u32 = 40;

/// Retries left for the current clipboard change.
static CLIPBOARD_RETRIES_LEFT: AtomicU32 = AtomicU32::new(0);

/// Sent by a second uti: show the window.
const WM_APP_SHOW: u32 = WM_APP + 1;
/// Sent by a second uti started with `--settings`.
const WM_APP_SETTINGS: u32 = WM_APP + 4;
/// Sent by a second uti started with `--toggle`.
const WM_APP_TOGGLE: u32 = WM_APP + 5;
/// Posted to the hidden window: re-read the mouse trigger flags.
const WM_APP_MOUSE: u32 = WM_APP + 2;
/// Tray icon notifications.
const WM_APP_TRAY: u32 = WM_APP + 3;

static EVENTS: OnceLock<async_channel::Sender<DesktopEvent>> = OnceLock::new();

/// The hidden window, for removing the tray icon at exit.
static HIDDEN_WINDOW: AtomicPtr<std::ffi::c_void> = AtomicPtr::new(std::ptr::null_mut());

/// Sends `event` to the GTK main thread.
fn emit(event: DesktopEvent) {
    if let Some(tx) = EVENTS.get() {
        let _ = tx.try_send(event);
    }
}

/// What a second start asks of the running uti.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    /// Show the window (a plain start).
    Show,
    /// Show or hide the window (`--toggle`).
    Toggle,
    /// Open Settings (`--settings`).
    Settings,
    /// Nothing (`--minimized`, e.g. autostart).
    Nothing,
}

/// Passes `request` to an already running uti, also one that is only just
/// starting.
///
/// # Returns
///
/// `true` if another uti runs (this one should exit).
pub fn signal_running_instance(request: Request) -> bool {
    let end = Instant::now() + INSTANCE_TIMEOUT;
    loop {
        if signal_window(request) {
            return true;
        }
        if claim_instance() {
            return false;
        }
        // Starting, or just quitting.
        if Instant::now() > end {
            eprintln!("Another uti runs but does not answer");
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Makes this process the one uti of the session, unless there is one. Windows
/// frees the mutex when the process ends.
fn claim_instance() -> bool {
    let name = wide(INSTANCE_MUTEX);
    // SAFETY: a NUL-terminated name; the handle is closed only if another
    // process has made the mutex.
    unsafe {
        let mutex = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
        // Without a mutex uti still starts.
        if mutex.is_null() || GetLastError() != ERROR_ALREADY_EXISTS {
            return true;
        }
        CloseHandle(mutex);
    }
    false
}

/// Posts `request` to the hidden window of the running uti, if there is one.
fn signal_window(request: Request) -> bool {
    let class = wide(WINDOW_CLASS);
    // SAFETY: `class` is a NUL-terminated string; the window may belong to
    // another process, which only receives a posted message.
    unsafe {
        let hwnd = FindWindowW(class.as_ptr(), std::ptr::null());
        if hwnd.is_null() {
            return false;
        }
        let message = match request {
            Request::Show => WM_APP_SHOW,
            Request::Toggle => WM_APP_TOGGLE,
            Request::Settings => WM_APP_SETTINGS,
            Request::Nothing => return true,
        };
        // This process was started by the user, so it may hand the
        // foreground to the running one.
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        AllowSetForegroundWindow(pid);
        if PostMessageW(hwnd, message, 0, 0) == 0 {
            let error = std::io::Error::last_os_error();
            eprintln!("The running uti cannot be reached: {error}");
        }
    }
    true
}

/// Removes the tray icon (call before exiting).
pub fn shutdown() {
    let hwnd = HIDDEN_WINDOW.load(Ordering::Acquire);
    if !hwnd.is_null() {
        tray::remove(hwnd);
    }
}

/// The Win32 desktop: the hidden window's thread plus per-show state.
pub struct Win32 {
    /// Pointer position when the show was requested.
    pointer: Cell<Option<POINT>>,
    /// Window that had the focus before uti was shown.
    previous: Cell<HWND>,
    above: Cell<bool>,
    /// Counts the windows shown: only the last one takes the focus.
    shown: Rc<Cell<u32>>,
}

impl Win32 {
    /// Starts the hidden window's thread.
    pub fn connect(config: &AppConfig, events: impl Fn(DesktopEvent) + 'static) -> Self {
        drop::register();
        let (tx, rx) = async_channel::unbounded();
        let _ = EVENTS.set(tx);
        glib::spawn_future_local(async move {
            while let Ok(event) = rx.recv().await {
                events(event);
            }
        });
        let hotkey = config.hotkey.as_deref().and_then(|text| {
            let parsed = Hotkey::parse(text);
            if parsed.is_none() {
                eprintln!("Invalid hotkey '{text}': using double Ctrl");
            }
            parsed
        });
        tray::update_labels();
        let watch = std::thread::Builder::new().name("uti-clipboard".into());
        if let Err(e) = watch.spawn(watch_clipboard) {
            eprintln!("Clipboard thread failed to start: {e}");
        }
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("uti-desktop".into())
            .spawn(move || run(hotkey, &ready_tx));
        match spawned {
            // Messages for the hidden window get there from now on.
            Ok(_) => _ = ready_rx.recv(),
            Err(e) => eprintln!("Desktop thread failed to start: {e}"),
        }
        emit(DesktopEvent::ServicesAppeared);
        Self {
            pointer: Cell::new(None),
            previous: Cell::new(std::ptr::null_mut()),
            above: Cell::new(false),
            shown: Rc::default(),
        }
    }

    /// Moves `window` to the pointer position of the current show.
    fn place(&self, window: &gtk::Window) {
        if let (Some(hwnd), Some(pointer)) = (window::hwnd(window), self.pointer.get()) {
            window::move_to_pointer(hwnd, window, pointer);
        }
    }
}

impl Desktop for Win32 {
    fn blurs(&self) -> bool {
        glass::supported()
    }

    fn set_glass(&self, window: &gtk::Window, on: bool) {
        glass::set(on);
        if let Some(hwnd) = window::hwnd(window) {
            glass::apply(hwnd, adw::StyleManager::default().is_dark());
        }
    }

    fn position_at_pointer(&self, ready: Box<dyn FnOnce()>) {
        self.pointer.set(window::pointer());
        self.previous.set(window::focused_app());
        ready();
    }

    fn present(&self, window: &gtk::Window) {
        self.shown.set(self.shown.get() + 1);
        // Realized first, so the window never shows on the taskbar.
        gtk::prelude::WidgetExt::realize(window);
        let hwnd = window::hwnd(window);
        if let Some(hwnd) = hwnd {
            glass::apply(hwnd, adw::StyleManager::default().is_dark());
            window::hide_from_taskbar(hwnd);
            window::forward_ime(hwnd, window);
        }
        self.place(window);
        window::claim_input();
        gtk::prelude::GtkWindowExt::present(window);
        let Some(hwnd) = hwnd else { return };
        // GDK may restore its own position on map: place again.
        self.place(window);
        window::set_topmost(hwnd, self.above.get());
        window::activate(hwnd);
        // Once laid out, the size may differ from the first guess.
        let (w, pointer) = (window.clone(), self.pointer.get());
        glib::idle_add_local_once(move || {
            if let (Some(hwnd), Some(pointer)) = (window::hwnd(&w), pointer) {
                window::move_to_pointer(hwnd, &w, pointer);
            }
        });
    }

    fn raise(&self, window: &gtk::Window) {
        // It keeps the focus when the popup hides.
        self.previous.set(std::ptr::null_mut());
        gtk::prelude::GtkWindowExt::present(window);
        // A new window is mapped after this returns: activate once it is.
        let (w, shown) = (window.clone(), self.shown.clone());
        shown.set(shown.get() + 1);
        let this = shown.get();
        glib::timeout_add_local_once(Duration::from_millis(100), move || {
            // Its button may have opened the popup by now.
            if let Some(hwnd) = window::hwnd(&w).filter(|_| shown.get() == this) {
                window::activate(hwnd);
            }
        });
    }

    fn left(&self, window: &gtk::Window) -> bool {
        // For Settings, not by another app: nothing to give back then.
        if window::hwnd(window).is_some_and(window::is_other_own_window_focused) {
            self.previous.set(std::ptr::null_mut());
        }
        true
    }

    fn language_changed(&self) {
        tray::update_labels();
    }

    fn hidden(&self, _window: &gtk::Window) {
        window::restore_focus(self.previous.replace(std::ptr::null_mut()));
    }

    fn pointer_on_desktop(&self, reply: Box<dyn FnOnce(bool)>) {
        reply(window::pointer_on_desktop());
    }

    fn set_above(&self, window: &gtk::Window, above: bool) {
        self.above.set(above);
        if let Some(hwnd) = window::hwnd(window) {
            window::set_topmost(hwnd, above);
        }
    }

    fn set_mouse_triggers(&self, desktop_double_click: bool, left_right_click: bool) {
        hook::set_mouse_triggers(desktop_double_click, left_right_click);
        // To the window, not the thread: the loop of the tray icon's menu drops
        // what is for no window.
        let hwnd = HIDDEN_WINDOW.load(Ordering::Acquire);
        if !hwnd.is_null() {
            // SAFETY: posting to our own window.
            unsafe { PostMessageW(hwnd, WM_APP_MOUSE, 0, 0) };
        }
    }
}

/// Body of the desktop thread: creates the hidden window, hooks and tray
/// icon, then runs the message loop the hooks need.
fn run(hotkey: Option<Hotkey>, ready: &std::sync::mpsc::Sender<()>) {
    // SAFETY: Win32 calls on this thread with valid arguments; the window
    // procedure only runs inside this thread's message loop.
    unsafe {
        let hwnd = create_hidden_window(WINDOW_CLASS, window_proc);
        if !hwnd.is_null() {
            HIDDEN_WINDOW.store(hwnd, Ordering::Release);
        }
        let _ = ready.send(());
        if hwnd.is_null() {
            eprintln!("Hidden window failed: {}", std::io::Error::last_os_error());
            return;
        }
        // A second start without administrator rights may ask one with them.
        for message in [WM_APP_SHOW, WM_APP_SETTINGS, WM_APP_TOGGLE] {
            ChangeWindowMessageFilterEx(hwnd, message, MSGFLT_ALLOW, std::ptr::null_mut());
        }
        match hotkey {
            Some(k) => {
                if RegisterHotKey(hwnd, 1, k.modifiers | MOD_NOREPEAT, k.vk) == 0 {
                    eprintln!(
                        "Hotkey is taken by another app, using double Ctrl: {}",
                        std::io::Error::last_os_error()
                    );
                    hook::install_keyboard();
                }
            },
            None => hook::install_keyboard(),
        }
        tray::init(hwnd);
        window::watch_foreground();
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

/// Body of the clipboard thread: a window of its own and its message loop.
fn watch_clipboard() {
    // SAFETY: as for `run`.
    unsafe {
        let hwnd = create_hidden_window(CLIPBOARD_CLASS, clipboard_proc);
        if hwnd.is_null() || AddClipboardFormatListener(hwnd) == 0 {
            eprintln!("Clipboard listener failed: {}", std::io::Error::last_os_error());
            return;
        }
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            DispatchMessageW(&msg);
        }
    }
}

type Proc = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;

/// Creates a never-shown window whose messages go to `proc`.
unsafe fn create_hidden_window(class: &str, proc: Proc) -> HWND {
    let class = wide(class);
    // SAFETY: the class name outlives the calls; Windows copies it.
    unsafe {
        let instance = GetModuleHandleW(std::ptr::null());
        let wc = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance,
            lpszClassName: class.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassW(&wc);
        let title = wide("uti");
        CreateWindowExW(
            WS_EX_TOOLWINDOW,
            class.as_ptr(),
            title.as_ptr(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        )
    }
}

/// Messages of the clipboard thread's window.
unsafe extern "system" fn clipboard_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_CLIPBOARDUPDATE => {
            CLIPBOARD_RETRIES_LEFT.store(CLIPBOARD_RETRIES, Ordering::Relaxed);
            read_clipboard(hwnd);
            0
        },
        WM_TIMER if wparam == CLIPBOARD_TIMER => {
            // SAFETY: our own timer on our own window.
            unsafe { KillTimer(hwnd, CLIPBOARD_TIMER) };
            read_clipboard(hwnd);
            0
        },
        // SAFETY: default handling of a message for our own window.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// Emits the clipboard text, or retries later while the clipboard is busy.
fn read_clipboard(hwnd: HWND) {
    match clipboard::read_text(hwnd) {
        Ok(Some(text)) => emit(DesktopEvent::ClipboardText(text)),
        Ok(None) => {},
        Err(clipboard::Busy) => {
            let left = CLIPBOARD_RETRIES_LEFT.load(Ordering::Relaxed);
            if left > 0 {
                CLIPBOARD_RETRIES_LEFT.store(left - 1, Ordering::Relaxed);
                // SAFETY: our own window; WM_TIMER comes back to `clipboard_proc`.
                unsafe { SetTimer(hwnd, CLIPBOARD_TIMER, CLIPBOARD_RETRY_MS, None) };
            }
        },
    }
}

/// Messages of the desktop thread's window: hotkey, tray and a second uti.
unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_HOTKEY | WM_APP_TOGGLE => {
            emit(DesktopEvent::Toggle);
            0
        },
        WM_APP_SHOW => {
            emit(DesktopEvent::Show);
            0
        },
        WM_APP_SETTINGS => {
            emit(DesktopEvent::OpenSettings);
            0
        },
        WM_APP_MOUSE => {
            hook::sync_mouse_hook();
            0
        },
        WM_APP_TRAY => {
            tray::notified(hwnd, lparam);
            0
        },
        m if tray::is_taskbar_created(m) => {
            tray::add(hwnd);
            0
        },
        // SAFETY: default handling of a message for our own window.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// Keeps `popover` above its window: owned by it once mapped.
pub fn keep_popover_above(popover: &gtk::Popover) {
    use gtk::prelude::*;
    popover.connect_map(|p| {
        let owner = p.root().and_then(|r| r.downcast::<gtk::Window>().ok());
        if let (Some(popup), Some(owner)) = (window::hwnd(p), owner.as_ref().and_then(window::hwnd))
        {
            glass::apply(popup, adw::StyleManager::default().is_dark());
            window::set_owner(popup, owner);
            window::keep_focus_on_click(popup);
        }
    });
}

/// Resizes `window` to its new default size, if it is shown and resizable.
pub fn resize(window: &gtk::Window, width: i32, height: i32) {
    use gtk::prelude::*;
    if let Some(hwnd) =
        window::hwnd(window).filter(|_| window.is_visible() && window.is_resizable())
    {
        window::resize(hwnd, window, width, height);
    }
}
