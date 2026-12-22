//! uti-daemon over D-Bus: double Ctrl, mouse triggers and the mouse grab
//!
//! Shared by every Linux desktop: the daemon reads evdev, so it works the
//! same under any compositor. Calls go over the GApplication's connection,
//! because the daemon only accepts calls from the owner of
//! [`super::APP_ID`].

use gtk::{gio, glib, prelude::*};

use super::DesktopEvent;

const BUS_NAME: &str = "io.github.noppomario.uti.Daemon";
const OBJECT_PATH: &str = "/io/github/noppomario/uti/Daemon";
const INTERFACE: &str = "io.github.noppomario.uti.Daemon1";

/// Timeout of method calls to the helpers.
pub const CALL_TIMEOUT_MS: i32 = 2000;

/// Calls `method` of `(bus name, object path, interface)`.
pub async fn call(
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

/// Calls `on_appeared` whenever `name` (re)appears on the bus, including
/// right away if it is already there.
pub fn watch_name(
    conn: &gio::DBusConnection,
    name: &str,
    on_appeared: impl Fn() + 'static,
) -> gio::WatcherId {
    watch_presence(conn, name, move |there| {
        if there {
            on_appeared();
        }
    })
}

/// Calls `on_change` with whether `name` is on the bus: now and whenever
/// that changes.
pub fn watch_presence(
    conn: &gio::DBusConnection,
    name: &str,
    on_change: impl Fn(bool) + 'static,
) -> gio::WatcherId {
    let on_change = std::rc::Rc::new(on_change);
    let gone = on_change.clone();
    gio::bus_watch_name_on_connection(
        conn,
        name,
        gio::BusNameWatcherFlags::NONE,
        move |_, _, _| on_change(true),
        move |_, _| gone(false),
    )
}

/// A bus name watcher, unwatched on drop.
pub struct Watcher(Option<gio::WatcherId>);

impl Watcher {
    /// Takes ownership of `id`.
    pub fn new(id: gio::WatcherId) -> Self {
        Self(Some(id))
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        if let Some(id) = self.0.take() {
            gio::bus_unwatch_name(id);
        }
    }
}

/// Subscribes to signal `member` of the daemon.
fn on_signal(
    conn: &gio::DBusConnection,
    member: &str,
    callback: impl Fn() + 'static,
) -> gio::SignalSubscription {
    conn.subscribe_to_signal(
        Some(BUS_NAME),
        Some(INTERFACE),
        Some(member),
        Some(OBJECT_PATH),
        None,
        gio::DBusSignalFlags::NONE,
        move |_| callback(),
    )
}

/// The daemon's signals, and its methods over `conn`.
pub struct Daemon {
    conn: gio::DBusConnection,
    _subscriptions: [gio::SignalSubscription; 3],
    _watcher: Watcher,
}

impl Daemon {
    /// Reports `Triggered` (double Ctrl) as [`DesktopEvent::Toggle`], the
    /// mouse triggers, and the daemon's (re)appearance as
    /// [`DesktopEvent::ServicesAppeared`].
    pub fn connect(
        conn: &gio::DBusConnection,
        events: impl Fn(DesktopEvent) + Clone + 'static,
    ) -> Self {
        let on = |event: DesktopEvent| {
            let events = events.clone();
            move || events(event.clone())
        };
        Self {
            conn: conn.clone(),
            _subscriptions: [
                on_signal(conn, "Triggered", on(DesktopEvent::Toggle)),
                on_signal(conn, "DoubleClicked", on(DesktopEvent::DoubleClicked)),
                on_signal(conn, "LeftRightClicked", on(DesktopEvent::LeftRightClicked)),
            ],
            _watcher: Watcher::new(watch_name(conn, BUS_NAME, on(DesktopEvent::ServicesAppeared))),
        }
    }

    /// Grabs the mice for the left-held + right click trigger, or lets go.
    pub fn set_mouse_grab(&self, enabled: bool) {
        let conn = self.conn.clone();
        glib::spawn_future_local(async move {
            let service = (BUS_NAME, OBJECT_PATH, INTERFACE);
            if let Err(e) = call(&conn, service, "SetMouseGrab", (enabled,).to_variant()).await {
                eprintln!("Daemon1.SetMouseGrab failed: {e}");
            }
        });
    }
}
