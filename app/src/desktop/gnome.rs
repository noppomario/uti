//! GNOME: the "uti for GNOME" extension and uti-daemon over D-Bus
//!
//! Calls go over the GApplication's own connection: the extension and the
//! daemon only accept calls from the owner of [`super::APP_ID`]. Without a
//! session bus, or without the extension, the window opens where GTK puts
//! it (screen center) and the pin only stops auto-hide.

use gtk::{gio, glib, prelude::*};

use super::{Desktop, DesktopEvent};

const DAEMON_BUS_NAME: &str = "io.github.noppomario.uti.Daemon";
const DAEMON_OBJECT_PATH: &str = "/io/github/noppomario/uti/Daemon";
const DAEMON_INTERFACE: &str = "io.github.noppomario.uti.Daemon1";

const SHELL_BUS_NAME: &str = "io.github.noppomario.uti.Shell";
const SHELL_OBJECT_PATH: &str = "/io/github/noppomario/uti/Shell";
const SHELL_INTERFACE: &str = "io.github.noppomario.uti.Shell1";

const CALL_TIMEOUT_MS: i32 = 2000;

/// Subscribes to `Daemon1.Triggered` (double Ctrl).
fn on_triggered(
    conn: &gio::DBusConnection,
    callback: impl Fn() + 'static,
) -> gio::SignalSubscription {
    conn.subscribe_to_signal(
        Some(DAEMON_BUS_NAME),
        Some(DAEMON_INTERFACE),
        Some("Triggered"),
        Some(DAEMON_OBJECT_PATH),
        None,
        gio::DBusSignalFlags::NONE,
        move |_| callback(),
    )
}

/// Subscribes to `Daemon1.DoubleClicked` (left double click anywhere).
fn on_double_clicked(
    conn: &gio::DBusConnection,
    callback: impl Fn() + 'static,
) -> gio::SignalSubscription {
    conn.subscribe_to_signal(
        Some(DAEMON_BUS_NAME),
        Some(DAEMON_INTERFACE),
        Some("DoubleClicked"),
        Some(DAEMON_OBJECT_PATH),
        None,
        gio::DBusSignalFlags::NONE,
        move |_| callback(),
    )
}

/// Subscribes to `Daemon1.LeftRightClicked` (right press while left is held).
fn on_left_right_clicked(
    conn: &gio::DBusConnection,
    callback: impl Fn() + 'static,
) -> gio::SignalSubscription {
    conn.subscribe_to_signal(
        Some(DAEMON_BUS_NAME),
        Some(DAEMON_INTERFACE),
        Some("LeftRightClicked"),
        Some(DAEMON_OBJECT_PATH),
        None,
        gio::DBusSignalFlags::NONE,
        move |_| callback(),
    )
}

/// Calls `on_appeared` whenever the daemon or the extension (re)appears on
/// the bus, including right away if they are already running.
fn watch_services(
    conn: &gio::DBusConnection,
    on_appeared: impl Fn() + Clone + 'static,
) -> [gio::WatcherId; 2] {
    [DAEMON_BUS_NAME, SHELL_BUS_NAME].map(|name| {
        let f = on_appeared.clone();
        gio::bus_watch_name_on_connection(
            conn,
            name,
            gio::BusNameWatcherFlags::NONE,
            move |_, _, _| f(),
            |_, _| {},
        )
    })
}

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

async fn call(
    conn: &gio::DBusConnection,
    service: (&str, &str, &str),
    method: &str,
    params: glib::Variant,
) -> Result<glib::Variant, glib::Error> {
    let (name, path, iface) = service;
    conn.call_future(
        Some(name),
        path,
        iface,
        method,
        Some(&params),
        None,
        gio::DBusCallFlags::NONE,
        CALL_TIMEOUT_MS,
    )
    .await
}

const SHELL: (&str, &str, &str) = (SHELL_BUS_NAME, SHELL_OBJECT_PATH, SHELL_INTERFACE);

/// Asks the extension to move the main window to the pointer on its next frame.
async fn position_at_pointer(conn: &gio::DBusConnection) {
    if let Err(e) = call(conn, SHELL, "PositionAtPointer", (false,).to_variant()).await {
        eprintln!("Shell1.PositionAtPointer failed: {e}");
    }
}

const DAEMON: (&str, &str, &str) = (DAEMON_BUS_NAME, DAEMON_OBJECT_PATH, DAEMON_INTERFACE);

/// Turns the left-held + right click trigger on or off: the daemon's mouse
/// grab and the extension's blocking of background long presses.
async fn set_left_right_click(conn: &gio::DBusConnection, enabled: bool) {
    if let Err(e) = call(conn, DAEMON, "SetMouseGrab", (enabled,).to_variant()).await {
        eprintln!("Daemon1.SetMouseGrab failed: {e}");
    }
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

/// Bus name watchers, unwatched on drop.
struct Watchers(Option<[gio::WatcherId; 2]>);

impl Drop for Watchers {
    fn drop(&mut self) {
        for id in self.0.take().into_iter().flatten() {
            gio::bus_unwatch_name(id);
        }
    }
}

/// The extension and the daemon, reached over the app's bus connection.
pub struct Gnome {
    conn: Option<gio::DBusConnection>,
    _subscriptions: Vec<gio::SignalSubscription>,
    _watchers: Watchers,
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
                _subscriptions: Vec::new(),
                _watchers: Watchers(None),
            };
        };
        let on = |event: DesktopEvent| {
            let events = events.clone();
            move || events(event.clone())
        };
        let e = events.clone();
        let subscriptions = vec![
            on_triggered(c, on(DesktopEvent::Toggle)),
            on_double_clicked(c, on(DesktopEvent::DoubleClicked)),
            on_left_right_clicked(c, on(DesktopEvent::LeftRightClicked)),
            on_clipboard_changed(c, move |text| e(DesktopEvent::ClipboardText(text))),
            on_shell_pressed(c, on(DesktopEvent::ShellPressed)),
        ];
        let watchers = watch_services(c, on(DesktopEvent::ServicesAppeared));
        Self {
            conn,
            _subscriptions: subscriptions,
            _watchers: Watchers(Some(watchers)),
        }
    }
}

impl Desktop for Gnome {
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
    fn set_mouse_triggers(&self, _desktop_double_click: bool, left_right_click: bool) {
        if let Some(conn) = self.conn.clone() {
            glib::spawn_future_local(async move {
                set_left_right_click(&conn, left_right_click).await;
            });
        }
    }
}
