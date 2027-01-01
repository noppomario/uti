//! Desktop integration: what the main window needs beyond GTK
//!
//! GTK cannot place a window, keep it above others, watch the clipboard in
//! the background or see global keys on every platform. Each [`Desktop`]
//! implementation gets these from its environment: `gnome.rs` from the GNOME
//! extension and the daemon over D-Bus, `wayland/` from Wayland protocols,
//! the compositor and the daemon, `windows/` from Win32. Linux picks at run
//! time, Windows at compile time.

#[cfg(unix)]
mod daemon;
#[cfg(unix)]
mod gnome;
#[cfg(target_os = "linux")]
mod wayland;
#[cfg(windows)]
pub mod windows;

use crate::config::AppConfig;

/// Keeps `popover` above its window where popovers are separate native
/// windows (Windows; elsewhere the compositor already does), and gives the
/// keyboard back when it closes (Hyprland).
pub fn keep_popover_above(popover: &gtk::Popover) {
    #[cfg(windows)]
    windows::keep_popover_above(popover);
    #[cfg(target_os = "linux")]
    wayland::return_keyboard(popover);
}

/// Lets `widget` be dragged while `content` returns something. `on_begin`
/// gets the drag and where on the widget it was taken.
pub fn drag_source(
    widget: &gtk::Widget,
    content: impl Fn() -> Option<gtk::gdk::ContentProvider> + 'static,
    on_begin: impl Fn(&gtk::gdk::Drag, (i32, i32)) + 'static,
    on_end: impl Fn() + 'static,
) {
    #[cfg(windows)]
    windows::drag::source(widget, content, on_begin, on_end);
    #[cfg(not(windows))]
    {
        use gtk::prelude::WidgetExt;
        let source = gtk::DragSource::builder().actions(gtk::gdk::DragAction::MOVE).build();
        let hot = std::rc::Rc::new(std::cell::Cell::new((0, 0)));
        let h = hot.clone();
        source.connect_prepare(move |_, x, y| {
            h.set((x as i32, y as i32));
            content()
        });
        source.connect_drag_begin(move |_, drag| on_begin(drag, hot.get()));
        source.connect_drag_end(move |_, _, _| on_end());
        widget.add_controller(source);
    }
}

/// Shows `popover`, a Launcher level that may lie in another one: on Hyprland
/// once that one is drawn.
pub fn open_level(popover: &gtk::Popover) {
    #[cfg(target_os = "linux")]
    if wayland::open_when_parent_is_drawn(popover) {
        return;
    }
    gtk::prelude::PopoverExt::popup(popover);
}

/// Shows `dialog` in front of `window`.
pub fn present_dialog(dialog: &adw::AlertDialog, window: &gtk::Window) {
    use adw::prelude::*;
    // libadwaita gives the dialog of a window of fixed size one of its own,
    // which would be behind the popup where that is above all windows.
    let inside = above_all(window) && !window.is_resizable();
    if inside {
        window.set_resizable(true);
    }
    dialog.present(Some(window));
    if inside {
        window.set_resizable(false);
    }
}

/// Whether `window` is a layer surface, above all windows.
fn above_all(window: &gtk::Window) -> bool {
    #[cfg(target_os = "linux")]
    return gtk4_layer_shell::LayerShell::is_layer_window(window);
    #[cfg(not(target_os = "linux"))]
    {
        let _ = window;
        false
    }
}

/// Whether `dialog`, shown with [`present_dialog`], can be seen.
pub fn is_in_front(dialog: &adw::AlertDialog, window: &gtk::Window) -> bool {
    use adw::prelude::*;
    dialog.is_mapped() && (!above_all(window) || dialog.is_ancestor(window))
}

/// Sets the default size of `window` and, where that does not resize a shown
/// one (Windows), its size.
pub fn set_size(window: &gtk::Window, width: i32, height: i32) {
    gtk::prelude::GtkWindowExt::set_default_size(window, width, height);
    #[cfg(windows)]
    windows::resize(window, width, height);
}

/// Application id; on Linux also the bus name the extension and daemon trust.
pub const APP_ID: &str = "io.github.noppomario.uti";

/// Type offered by password managers (KeePassXC, KDE) with secrets that
/// clipboard histories should not keep.
pub const SECRET_HINT: &str = "x-kde-passwordManagerHint";

/// Something the desktop reports to the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DesktopEvent {
    /// Double Ctrl (or the configured shortcut), or a panel / tray click.
    Toggle,
    /// The tray icon was clicked; the mouse button went down at that time.
    #[cfg(windows)]
    TrayClicked(std::time::Instant),
    /// uti was started again, or Show was chosen in the tray menu.
    Show,
    /// Settings was chosen in the tray menu.
    OpenSettings,
    /// Quit was chosen in the tray menu.
    Quit,
    /// Left double click somewhere.
    DoubleClicked,
    /// Right press while left is held.
    LeftRightClicked,
    /// New clipboard text.
    ClipboardText(String),
    /// A click outside the window that its focus may not report: GNOME
    /// Shell (desktop background, panel) pressed, or on Windows another
    /// app's window taking the foreground. On other desktops such a click
    /// takes the focus, which hides the window anyway.
    ShellPressed,
    /// The helpers (re)appeared and need the current mouse settings.
    ServicesAppeared,
}

/// Window placement, stacking, focus and mouse triggers.
pub trait Desktop {
    /// Sets up `window` before it is first shown (realized).
    fn init_window(&self, _window: &gtk::Window) {}

    /// Whether what is behind a see-through window is blurred. Asked before
    /// each show: it may be a setting of the desktop. Not on Windows: GTK does
    /// not ask it for the blur.
    fn blurs(&self) -> bool {
        false
    }

    /// Prepares showing the hidden window at the pointer; calls `ready` once
    /// [`Desktop::present`] may run.
    fn position_at_pointer(&self, ready: Box<dyn FnOnce()>);

    /// Shows and focuses `window`.
    fn present(&self, window: &gtk::Window);

    /// Shows another window of the app (Settings) in front, with the focus.
    fn raise(&self, window: &gtk::Window) {
        gtk::prelude::GtkWindowExt::present(window);
    }

    /// Another program's window is about to open: the main window must not
    /// keep the keyboard from it.
    fn leaving(&self) {}

    /// Whether `window` losing the focus means the user went elsewhere.
    fn left(&self, _window: &gtk::Window) -> bool {
        true
    }

    /// `window` was hidden.
    fn hidden(&self, _window: &gtk::Window) {}

    /// Whether every copy is reported ([`DesktopEvent::ClipboardText`]).
    /// Otherwise the app reads the clipboard whenever its window is focused.
    fn watches_clipboard(&self) -> bool {
        true
    }

    /// Answers whether the pointer is over the desktop background.
    fn pointer_on_desktop(&self, reply: Box<dyn FnOnce(bool)>);

    /// Keeps `window` above other windows, or stops doing so.
    fn set_above(&self, window: &gtk::Window, above: bool);

    /// The language of the main window changed.
    fn language_changed(&self) {}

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
    #[cfg(target_os = "linux")]
    if wayland::wanted(&wayland::current_desktop(), gtk4_layer_shell::is_supported()) {
        return Box::new(wayland::Wayland::connect(app, events));
    }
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
