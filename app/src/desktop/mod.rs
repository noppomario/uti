//! Desktop integration: what the main window needs beyond GTK
//!
//! GTK cannot place a window, keep it above others, watch the clipboard in
//! the background or see global keys on every platform. Each [`Desktop`]
//! implementation gets these from its environment: `gnome.rs` from the GNOME
//! extension and the daemon over D-Bus, `windows/` from Win32. Linux picks
//! at run time, Windows at compile time.

#[cfg(unix)]
mod gnome;
#[cfg(windows)]
pub mod windows;

use crate::config::AppConfig;

/// Keeps `popover` above its window where popovers are separate native
/// windows (Windows); elsewhere the compositor already does.
pub fn keep_popover_above(popover: &gtk::Popover) {
    #[cfg(windows)]
    windows::keep_popover_above(popover);
    #[cfg(not(windows))]
    let _ = popover;
}

/// Application id; on Linux also the bus name the extension and daemon trust.
pub const APP_ID: &str = "io.github.noppomario.uti";

/// Something the desktop reports to the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DesktopEvent {
    /// Double Ctrl (or the configured shortcut), or a panel / tray click.
    Toggle,
    /// uti was started again, or Show was chosen in the tray menu.
    #[cfg_attr(not(windows), allow(dead_code))]
    Show,
    /// Settings was chosen in the tray menu.
    #[cfg_attr(not(windows), allow(dead_code))]
    OpenSettings,
    /// Quit was chosen in the tray menu.
    #[cfg_attr(not(windows), allow(dead_code))]
    Quit,
    /// Left double click somewhere.
    DoubleClicked,
    /// Right press while left is held.
    LeftRightClicked,
    /// New clipboard text.
    ClipboardText(String),
    /// A click outside the window that its focus may not report: GNOME
    /// Shell (desktop background, panel) pressed, or on Windows another
    /// app's window taking the foreground.
    ShellPressed,
    /// The helpers (re)appeared and need the current mouse settings.
    ServicesAppeared,
}

/// Window placement, stacking, focus and mouse triggers.
pub trait Desktop {
    /// Prepares showing the hidden window at the pointer; calls `ready` once
    /// [`Desktop::present`] may run.
    fn position_at_pointer(&self, ready: Box<dyn FnOnce()>);

    /// Shows and focuses `window`.
    fn present(&self, window: &gtk::Window);

    /// Shows another window of the app (Settings) in front, with the focus.
    fn raise(&self, window: &gtk::Window) {
        gtk::prelude::GtkWindowExt::present(window);
    }

    /// `window` was hidden.
    fn hidden(&self, _window: &gtk::Window) {}

    /// Answers whether the pointer is over the desktop background.
    fn pointer_on_desktop(&self, reply: Box<dyn FnOnce(bool)>);

    /// Keeps `window` above other windows, or stops doing so.
    fn set_above(&self, window: &gtk::Window, above: bool);

    /// Turns the mouse triggers on or off.
    fn set_mouse_triggers(&self, desktop_double_click: bool, left_right_click: bool);
}

/// Connects to the desktop; `events` runs on the GTK main thread.
#[cfg(unix)]
pub fn connect(
    app: &adw::Application,
    _config: &AppConfig,
    events: impl Fn(DesktopEvent) + Clone + 'static,
) -> Box<dyn Desktop> {
    Box::new(gnome::Gnome::connect(app, events))
}

/// Connects to the desktop; `events` runs on the GTK main thread.
#[cfg(windows)]
pub fn connect(
    _app: &adw::Application,
    config: &AppConfig,
    events: impl Fn(DesktopEvent) + Clone + 'static,
) -> Box<dyn Desktop> {
    Box::new(windows::Win32::connect(config, events))
}
