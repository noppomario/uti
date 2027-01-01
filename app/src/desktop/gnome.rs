//! GNOME: the "uti for GNOME" extension and uti-daemon over D-Bus
//!
//! Calls go over the GApplication's own connection: the extension only
//! accepts calls from the owner of [`super::APP_ID`]. Without a
//! session bus, or without the extension, the window opens where GTK puts
//! it (screen center) and the pin only stops auto-hide.

use std::cell::Cell;
use std::rc::Rc;

use gtk::{gio, glib, prelude::*};

use super::daemon::{call, watch_presence, Daemon, Watcher};
use super::{Desktop, DesktopEvent};

const SHELL_BUS_NAME: &str = "io.github.noppomario.uti.Shell";
const SHELL_OBJECT_PATH: &str = "/io/github/noppomario/uti/Shell";
const SHELL_INTERFACE: &str = "io.github.noppomario.uti.Shell1";

/// Subscribes to `Shell1.ClipboardChanged(s)`.
fn on_clipboard_changed(
    conn: &gio::DBusConnection,
    callback: impl Fn(String) + 'static,
) -> gio::SignalSubscription {
    conn.subscribe_to_signal(
        Some(SHELL_BUS_NAME),
        Some(SHELL_INTERFACE),
        Some("ClipboardChanged"),
        Some(SHELL_OBJECT_PATH),
        None,
        gio::DBusSignalFlags::NONE,
        move |signal| {
            if let Some((text,)) = signal.parameters.get::<(String,)>() {
                callback(text);
            }
        },
    )
}

/// Subscribes to `Shell1.ShellPressed()` (desktop background or panel clicked).
fn on_shell_pressed(
    conn: &gio::DBusConnection,
    callback: impl Fn() + 'static,
) -> gio::SignalSubscription {
    conn.subscribe_to_signal(
        Some(SHELL_BUS_NAME),
        Some(SHELL_INTERFACE),
        Some("ShellPressed"),
        Some(SHELL_OBJECT_PATH),
        None,
        gio::DBusSignalFlags::NONE,
        move |_| callback(),
    )
}

const SHELL: (&str, &str, &str) = (SHELL_BUS_NAME, SHELL_OBJECT_PATH, SHELL_INTERFACE);

/// Asks the extension to move the main window to the pointer on its next frame.
async fn position_at_pointer(conn: &gio::DBusConnection) {
    if let Err(e) = call(conn, SHELL, "PositionAtPointer", (false,).to_variant()).await {
        eprintln!("Shell1.PositionAtPointer failed: {e}");
    }
}

/// Blocks GNOME's long-press menu on the background while the left-held +
/// right click trigger is on.
async fn set_block_background_press(conn: &gio::DBusConnection, enabled: bool) {
    if let Err(e) = call(conn, SHELL, "SetBlockBackgroundPress", (enabled,).to_variant()).await {
        eprintln!("Shell1.SetBlockBackgroundPress failed: {e}");
    }
}

/// Whether the pointer is over the desktop; `false` if the extension is missing.
async fn pointer_on_desktop(conn: &gio::DBusConnection) -> bool {
    match call(conn, SHELL, "PointerOnDesktop", ().to_variant()).await {
        Ok(reply) => reply.get::<(bool,)>().is_some_and(|(b,)| b),
        Err(e) => {
            eprintln!("Shell1.PointerOnDesktop failed: {e}");
            false
        },
    }
}

/// Keeps the main window above other windows (or stops doing so).
async fn set_above(conn: &gio::DBusConnection, above: bool) {
    if let Err(e) = call(conn, SHELL, "SetAbove", (above,).to_variant()).await {
        eprintln!("Shell1.SetAbove failed: {e}");
    }
}

/// The extension and the daemon, reached over the app's bus connection.
pub struct Gnome {
    conn: Option<gio::DBusConnection>,
    daemon: Option<Daemon>,
    /// Whether the extension is there.
    extension: Rc<Cell<bool>>,
    _subscriptions: Vec<gio::SignalSubscription>,
    _watcher: Option<Watcher>,
}

impl Gnome {
    /// Subscribes to the daemon's and the extension's signals.
    pub fn connect(
        app: &adw::Application,
        events: impl Fn(DesktopEvent) + Clone + 'static,
    ) -> Self {
        let conn = app.dbus_connection();
        let Some(c) = &conn else {
            eprintln!("No D-Bus connection: double Ctrl and extension features disabled");
            return Self {
                conn,
                daemon: None,
                extension: Rc::default(),
                _subscriptions: Vec::new(),
                _watcher: None,
            };
        };
        let e = events.clone();
        let subscriptions = vec![
            on_clipboard_changed(c, move |text| e(DesktopEvent::ClipboardText(text))),
            on_shell_pressed(c, {
                let e = events.clone();
                move || e(DesktopEvent::ShellPressed)
            }),
        ];
        let e = events.clone();
        let extension = Rc::new(Cell::new(false));
        let present = extension.clone();
        let watcher = watch_presence(c, SHELL_BUS_NAME, move |there| {
            present.set(there);
            if there {
                e(DesktopEvent::ServicesAppeared);
            }
        });
        Self {
            daemon: Some(Daemon::connect(c, events)),
            conn,
            extension,
            _subscriptions: subscriptions,
            _watcher: Some(Watcher::new(watcher)),
        }
    }
}

impl Desktop for Gnome {
    #[cfg(target_os = "linux")]
    fn blurs(&self) -> bool {
        super::wayland::blur::supported()
    }

    fn position_at_pointer(&self, ready: Box<dyn FnOnce()>) {
        match self.conn.clone() {
            Some(conn) => {
                glib::spawn_future_local(async move {
                    position_at_pointer(&conn).await;
                    ready();
                });
            },
            None => ready(),
        }
    }

    fn present(&self, window: &gtk::Window) {
        window.present();
    }

    fn watches_clipboard(&self) -> bool {
        self.extension.get()
    }

    fn pointer_on_desktop(&self, reply: Box<dyn FnOnce(bool)>) {
        if let Some(conn) = self.conn.clone() {
            glib::spawn_future_local(async move { reply(pointer_on_desktop(&conn).await) });
        }
    }

    fn set_above(&self, _window: &gtk::Window, above: bool) {
        if let Some(conn) = self.conn.clone() {
            glib::spawn_future_local(async move { set_above(&conn, above).await });
        }
    }

    /// Desktop double clicks need no setup: the daemon always reports them.
    /// The left-held + right click needs the daemon's mouse grab and the
    /// extension's blocking of background long presses.
    fn set_mouse_triggers(&self, _desktop_double_click: bool, left_right_click: bool) {
        if let Some(daemon) = &self.daemon {
            daemon.set_mouse_grab(left_right_click);
        }
        if let Some(conn) = self.conn.clone() {
            glib::spawn_future_local(async move {
                set_block_background_press(&conn, left_right_click).await;
            });
        }
    }
}
