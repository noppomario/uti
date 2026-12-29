//! uti input daemon
//!
//! Watches all keyboards and mice (including ones plugged in later) for a
//! double Ctrl tap and a left double click, announced on D-Bus as
//! `io.github.noppomario.uti.Daemon1.Triggered` and `DoubleClicked`. While
//! the app enables it (`SetMouseGrab`), mice are grabbed and mirrored through
//! uinput so a left-held + right click (`LeftRightClicked`) opens no menu.
//! Only the owner of the app's bus name may call it.

mod mouse;

use std::collections::HashSet;
use std::io;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use evdev::uinput::VirtualDevice;
use evdev::{
    AttributeSetRef, Device, EventStream, EventType, InputEvent, KeyCode, RelativeAxisCode,
    SynchronizationCode,
};
use futures_util::StreamExt;
use inotify::{EventMask, EventStream as InotifyEvents, Inotify, WatchMask};
use log::{debug, error, info, warn};
use mouse::{ChordFilter, VIRTUAL_MOUSE_NAME};
use tokio::sync::{mpsc, watch};
use uti_core::click::DoubleClickDetector;
use uti_core::detector::{DoubleTapDetector, KeyEvent};
use zbus::message::Header;
use zbus::object_server::SignalEmitter;
use zbus::{fdo, Connection};

// D-Bus names; the app and the GNOME extension use the same literals.
const APP_BUS_NAME: &str = "io.github.noppomario.uti";
const BUS_NAME: &str = "io.github.noppomario.uti.Daemon";
const OBJECT_PATH: &str = "/io/github/noppomario/uti/Daemon";
#[cfg(test)]
const DAEMON_INTERFACE: &str = "io.github.noppomario.uti.Daemon1";
const INPUT_DIR: &str = "/dev/input";

/// Pause before a device that stopped is looked for again.
const RESCAN_DELAY: Duration = Duration::from_secs(1);

/// Pause before a hotplug watch that failed is started again.
const HOTPLUG_DELAY: Duration = Duration::from_secs(10);

/// Maps a raw key event to a detector event; `None` for irrelevant events.
///
/// Auto-repeat (`value == 2`) and releases of non-Ctrl keys are ignored.
fn classify(code: KeyCode, value: i32) -> Option<KeyEvent> {
    let is_ctrl = code == KeyCode::KEY_LEFTCTRL || code == KeyCode::KEY_RIGHTCTRL;
    match (is_ctrl, value) {
        (true, 1) => Some(KeyEvent::CtrlDown),
        (true, 0) => Some(KeyEvent::CtrlUp),
        (false, 1) => Some(KeyEvent::OtherDown),
        _ => None,
    }
}

/// Whether a key other than Ctrl is among `keys`, the ones held on a device.
fn has_other_key(keys: &AttributeSetRef<KeyCode>) -> bool {
    let is_ctrl = |key| key == KeyCode::KEY_LEFTCTRL || key == KeyCode::KEY_RIGHTCTRL;
    // As far as the keys to type and to move with. Some keyboards never tell
    // that a key for brightness or sound was released.
    const HOLDABLE: [RangeInclusive<KeyCode>; 10] = [
        KeyCode::KEY_ESC..=KeyCode::KEY_SPACE, // letters, digits, Shift, Alt
        KeyCode::KEY_F1..=KeyCode::KEY_F10,
        KeyCode::KEY_KP7..=KeyCode::KEY_KPDOT,
        KeyCode::KEY_102ND..=KeyCode::KEY_RO,
        KeyCode::KEY_HENKAN..=KeyCode::KEY_HENKAN,
        KeyCode::KEY_MUHENKAN..=KeyCode::KEY_MUHENKAN,
        KeyCode::KEY_KPENTER..=KeyCode::KEY_KPSLASH,
        KeyCode::KEY_RIGHTALT..=KeyCode::KEY_DELETE, // arrows
        KeyCode::KEY_KPCOMMA..=KeyCode::KEY_KPCOMMA,
        KeyCode::KEY_YEN..=KeyCode::KEY_RIGHTMETA,
    ];
    keys.iter()
        .any(|key| !is_ctrl(key) && HOLDABLE.iter().any(|keys| keys.contains(&key)))
}

/// Longest delay taken for one; more is a changed system clock.
const MAX_DELAY: Duration = Duration::from_secs(5);

/// When the kernel saw an event of time `stamp` that is read at `now`
/// (`wall` on the system clock): on a busy machine events are read late, and
/// slow taps would look quick.
fn pressed_at(stamp: SystemTime, wall: SystemTime, now: Instant) -> Instant {
    let delay = wall.duration_since(stamp).unwrap_or_default();
    if delay > MAX_DELAY {
        return now;
    }
    now.checked_sub(delay).unwrap_or(now)
}

/// Events the device readers forward to the main loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Input {
    Key(KeyEvent),
    LeftPress,
    /// Right press while left is held, on a grabbed mouse.
    LeftRight,
}

/// What a device is monitored for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DeviceKind {
    keyboard: bool,
    pointer: bool,
}

impl DeviceKind {
    /// Real keyboards (`KEY_A`) and pointers (`BTN_LEFT`), excluding uti's
    /// own virtual mouse.
    fn of(name: Option<&str>, has_key_a: bool, has_btn_left: bool) -> Self {
        let own = name == Some(VIRTUAL_MOUSE_NAME);
        Self {
            keyboard: has_key_a && !own,
            pointer: has_btn_left && !own,
        }
    }

    fn is_monitored(self) -> bool {
        self.keyboard || self.pointer
    }

    /// Maps a raw event of this device to an [`Input`]. Buttons and the wheel
    /// count as other keys: Ctrl + click twice is no double Ctrl.
    fn input(self, kind: EventType, code: u16, value: i32) -> Option<Input> {
        const OTHER: Option<Input> = Some(Input::Key(KeyEvent::OtherDown));
        if kind == EventType::RELATIVE {
            let wheel = [RelativeAxisCode::REL_WHEEL.0, RelativeAxisCode::REL_HWHEEL.0];
            return if self.pointer && wheel.contains(&code) {
                OTHER
            } else {
                None
            };
        }
        if kind != EventType::KEY {
            return None;
        }
        let code = KeyCode::new(code);
        if code == KeyCode::BTN_LEFT {
            return (self.pointer && value == 1).then_some(Input::LeftPress);
        }
        if (KeyCode::BTN_RIGHT..=KeyCode::BTN_TASK).contains(&code) {
            return if self.pointer && value == 1 {
                OTHER
            } else {
                None
            };
        }
        if self.keyboard {
            classify(code, value).map(Input::Key)
        } else {
            None
        }
    }
}

fn is_event_node(path: &Path) -> bool {
    path.file_name().is_some_and(|n| n.to_string_lossy().starts_with("event"))
}

/// Tracks monitored device nodes and spawns one reader task per device.
#[derive(Clone)]
struct Devices {
    active: Arc<Mutex<HashSet<PathBuf>>>,
    /// What was pressed, and when.
    tx: mpsc::UnboundedSender<(Input, Instant)>,
    /// Whether grabbable mice should be grabbed (set by the app).
    grab: watch::Receiver<bool>,
}

/// A grabbed mouse: its events are filtered and re-emitted through `mirror`.
struct Grab {
    mirror: VirtualDevice,
    filter: ChordFilter,
    batch: Vec<InputEvent>,
}

impl Grab {
    /// Creates the mirror, then grabs the device; `None` (not grabbed) if a
    /// button is held.
    fn start(stream: &mut EventStream, name: &str) -> io::Result<Option<Self>> {
        if mouse::is_held(stream.device()) {
            return Ok(None);
        }
        let mirror = mouse::mirror(stream.device())?;
        stream.device_mut().grab()?;
        // Pressed since it was looked at.
        if mouse::is_held(stream.device()) {
            stream.device_mut().ungrab()?;
            return Ok(None);
        }
        info!("[{name}] grabbed");
        Ok(Some(Self {
            mirror,
            filter: ChordFilter::new(),
            batch: Vec::new(),
        }))
    }

    /// Filters and re-emits `ev`; returns whether it completed the gesture.
    fn handle(&mut self, ev: InputEvent) -> io::Result<bool> {
        match ev.event_type() {
            EventType::SYNCHRONIZATION => {
                if ev.code() == SynchronizationCode::SYN_REPORT.0 && !self.batch.is_empty() {
                    self.mirror.emit(&self.batch)?;
                    self.batch.clear();
                }
                Ok(false)
            },
            EventType::KEY => {
                let verdict = self.filter.feed(KeyCode::new(ev.code()), ev.value());
                if verdict.forward {
                    self.batch.push(ev);
                }
                Ok(verdict.chord)
            },
            // MSC_SCAN and the like: not declared on the mirror.
            EventType::MISC => Ok(false),
            _ => {
                self.batch.push(ev);
                Ok(false)
            },
        }
    }
}

impl Devices {
    /// Starts monitoring `path` if it is a keyboard or pointer not monitored yet.
    fn try_add(&self, path: PathBuf) {
        if !is_event_node(&path) {
            return;
        }
        // Held to the end: a second reader would double every key.
        let mut active = self.active.lock().unwrap();
        if active.contains(&path) {
            return;
        }
        let Ok(device) = Device::open(&path) else {
            return; // Not readable (yet); udev may fix permissions (IN_ATTRIB).
        };
        let keys = device.supported_keys();
        let name = device.name().unwrap_or("unknown").to_owned();
        let kind = DeviceKind::of(
            Some(&name),
            keys.is_some_and(|k| k.contains(KeyCode::KEY_A)),
            keys.is_some_and(|k| k.contains(KeyCode::BTN_LEFT)),
        );
        if !kind.is_monitored() {
            return;
        }
        let grabbable = kind.pointer && mouse::device_is_grabbable(&device);
        let stream = match device.into_event_stream() {
            Ok(s) => s,
            Err(e) => return warn!("[{name}] cannot stream events: {e}"),
        };
        active.insert(path.clone());
        info!("[{name}] monitoring {}", path.display());

        let this = self.clone();
        tokio::spawn(async move {
            let mut stream = stream;
            let mut grab_rx = this.grab.clone();
            let mut grab = None;
            // Wanted, but not there yet: a button is held, or it failed and is
            // tried again.
            let mut pending = grabbable && *grab_rx.borrow_and_update();
            let mut failed: Option<tokio::time::Instant> = None;
            loop {
                if pending && failed.is_none_or(|at| at.elapsed() >= RESCAN_DELAY) {
                    match Grab::start(&mut stream, &name) {
                        Ok(started) => {
                            failed = None;
                            pending = started.is_none();
                            grab = started;
                        },
                        Err(e) => {
                            if failed.is_none() {
                                warn!("[{name}] cannot grab, trying again: {e}");
                            }
                            failed = Some(tokio::time::Instant::now());
                        },
                    }
                }
                let retry = failed.map_or_else(tokio::time::Instant::now, |at| at + RESCAN_DELAY);
                tokio::select! {
                    () = tokio::time::sleep_until(retry), if pending && failed.is_some() => {},
                    ev = stream.next_event() => {
                        let ev = match ev {
                            Ok(ev) => ev,
                            Err(e) => {
                                info!("[{name}] stopped: {e}");
                                break;
                            },
                        };
                        if let Some(g) = grab.as_mut() {
                            match g.handle(ev) {
                                Ok(true) => {
                                    if this.tx.send((Input::LeftRight, Instant::now())).is_err() {
                                        break;
                                    }
                                },
                                Ok(false) => {},
                                Err(e) => {
                                    // Never keep a grab whose events go nowhere.
                                    error!("[{name}] mirror failed, releasing grab: {e}");
                                    let _ = stream.device_mut().ungrab();
                                    grab = None;
                                    pending = true;
                                    failed = Some(tokio::time::Instant::now());
                                },
                            }
                        }
                        if let Some(input) = kind.input(ev.event_type(), ev.code(), ev.value()) {
                            let at = pressed_at(ev.timestamp(), SystemTime::now(), Instant::now());
                            if this.tx.send((input, at)).is_err() {
                                break;
                            }
                        }
                    },
                    Ok(()) = grab_rx.changed(), if grabbable => {
                        let wanted = *grab_rx.borrow_and_update();
                        pending = wanted && grab.is_none();
                        if !wanted && grab.is_some() {
                            // Dropping the mirror releases anything it holds.
                            grab = None;
                            match stream.device_mut().ungrab() {
                                Ok(()) => info!("[{name}] released"),
                                Err(e) => warn!("[{name}] cannot release grab: {e}"),
                            }
                        }
                    },
                }
            }
            drop(grab);
            drop(stream);
            this.active.lock().unwrap().remove(&path);
            // Another device may have got the same path before this one was gone.
            tokio::time::sleep(RESCAN_DELAY).await;
            this.try_add(path);
        });
    }

    /// Whether a key other than Ctrl is held on a keyboard: Ctrl pressed twice
    /// then belongs to that key, as in a game. The kernel is asked, on a handle
    /// of its own: on one that is read, asking drops the events still to come,
    /// and counting presses goes wrong when a release is missed.
    fn other_key_held(&self) -> bool {
        self.active
            .lock()
            .unwrap()
            .iter()
            .filter_map(|path| Device::open(path).ok())
            .any(|device| {
                device.supported_keys().is_some_and(|keys| keys.contains(KeyCode::KEY_A))
                    && device.get_key_state().is_ok_and(|keys| has_other_key(&keys))
            })
    }

    fn scan(&self) {
        match std::fs::read_dir(INPUT_DIR) {
            Ok(entries) => entries.flatten().for_each(|e| self.try_add(e.path())),
            Err(e) => error!("cannot read {INPUT_DIR}: {e}"),
        }
    }
}

/// New device nodes in `/dev/input`, from now on.
fn hotplug_events() -> io::Result<InotifyEvents<[u8; 4096]>> {
    let inotify = Inotify::init()?;
    inotify.watches().add(INPUT_DIR, WatchMask::CREATE | WatchMask::ATTRIB)?;
    inotify.into_event_stream([0u8; 4096])
}

/// Monitors the devices that `events` tells of.
async fn watch_hotplug(devices: Devices, mut events: InotifyEvents<[u8; 4096]>) -> io::Result<()> {
    while let Some(event) = events.next().await {
        let event = event?;
        if event.mask.contains(EventMask::Q_OVERFLOW) {
            devices.scan();
        }
        if let Some(name) = event.name {
            debug!("hotplug: {}", name.to_string_lossy());
            devices.try_add(Path::new(INPUT_DIR).join(name));
        }
    }
    Ok(())
}

/// Rejects callers that do not own the app's bus name.
async fn check_caller(method: &str, header: &Header<'_>, conn: &Connection) -> fdo::Result<()> {
    let sender = header.sender().map(|s| s.to_string());
    let owner = fdo::DBusProxy::new(conn)
        .await?
        .get_name_owner(zbus::names::BusName::try_from(APP_BUS_NAME)?)
        .await
        .ok()
        .map(|o| o.to_string());
    if sender.is_none() || sender != owner {
        warn!("{method} denied for {sender:?} (owner {owner:?})");
        return Err(fdo::Error::AccessDenied(format!("caller does not own {APP_BUS_NAME}")));
    }
    Ok(())
}

/// `io.github.noppomario.uti.Daemon1`
struct Daemon1 {
    grab: Arc<watch::Sender<bool>>,
}

#[zbus::interface(name = "io.github.noppomario.uti.Daemon1")]
impl Daemon1 {
    /// Grabs mice (or releases them) for left-held + right click detection.
    /// Released again when the app leaves the bus.
    async fn set_mouse_grab(
        &self,
        enabled: bool,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &Connection,
    ) -> fdo::Result<()> {
        check_caller("SetMouseGrab", &header, conn).await?;
        info!("mouse grab {}", if enabled { "enabled" } else { "disabled" });
        self.grab.send_replace(enabled);
        if enabled {
            // It may have left the bus since it was checked.
            let still = check_caller("SetMouseGrab", &header, conn).await;
            if still.is_err() {
                self.grab.send_replace(false);
            }
            return still;
        }
        Ok(())
    }

    /// Emitted on a double Ctrl tap.
    #[zbus(signal)]
    async fn triggered(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

    /// Emitted on a left double click, wherever the pointer is.
    #[zbus(signal)]
    async fn double_clicked(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

    /// Emitted on a right press while left is held, on a grabbed mouse.
    #[zbus(signal)]
    async fn left_right_clicked(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}

/// Signals of [`Daemon1`].
#[derive(Debug, Clone, Copy)]
enum Signal {
    Triggered,
    DoubleClicked,
    LeftRightClicked,
}

async fn announce(conn: &Connection, signal: Signal) {
    let emitter = match SignalEmitter::new(conn, OBJECT_PATH) {
        Ok(emitter) => emitter,
        Err(e) => return error!("invalid object path: {e}"),
    };
    let result = match signal {
        Signal::Triggered => Daemon1::triggered(&emitter).await,
        Signal::DoubleClicked => Daemon1::double_clicked(&emitter).await,
        Signal::LeftRightClicked => Daemon1::left_right_clicked(&emitter).await,
    };
    if let Err(e) = result {
        error!("failed to emit {signal:?}: {e}");
    }
}

/// Turns the mouse grab off whenever the app's bus name loses its owner. Ends
/// when that can no longer be seen.
async fn release_grab_when_app_leaves(conn: Connection, grab: Arc<watch::Sender<bool>>) {
    let result: zbus::Result<()> = async {
        let proxy = fdo::DBusProxy::new(&conn).await?;
        let mut changes = proxy.receive_name_owner_changed_with_args(&[(0, APP_BUS_NAME)]).await?;
        while let Some(change) = changes.next().await {
            if change.args()?.new_owner().is_none() && grab.send_replace(false) {
                info!("app left the bus, mouse grab disabled");
            }
        }
        Ok(())
    }
    .await;
    if let Err(e) = result {
        error!("cannot watch {APP_BUS_NAME}: {e}");
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    info!("uti-daemon starting");

    let (grab_tx, grab_rx) = watch::channel(false);
    let grab_tx = Arc::new(grab_tx);
    let conn = zbus::connection::Builder::session()
        .name(BUS_NAME)
        .serve_at(
            OBJECT_PATH,
            Daemon1 {
                grab: Arc::clone(&grab_tx),
            },
        )
        .build()
        .await?;
    info!("D-Bus ready as {BUS_NAME}");
    let mut bus_lost = tokio::spawn(release_grab_when_app_leaves(conn.clone(), grab_tx));

    let (tx, mut rx) = mpsc::unbounded_channel();
    let devices = Devices {
        active: Arc::default(),
        tx,
        grab: grab_rx,
    };
    // Watched before the scan, so that none is missed in between.
    let mut events = hotplug_events();
    devices.scan();
    let keyboards = devices.clone();
    tokio::spawn(async move {
        loop {
            let result = match events {
                Ok(events) => watch_hotplug(devices.clone(), events).await,
                Err(e) => Err(e),
            };
            error!("hotplug watch stopped, starting it again: {result:?}");
            tokio::time::sleep(HOTPLUG_DELAY).await;
            events = hotplug_events();
            devices.scan();
        }
    });

    let mut ctrl = DoubleTapDetector::new();
    let mut click = DoubleClickDetector::new();
    loop {
        let (input, at) = tokio::select! {
            input = rx.recv() => input.ok_or("event channel closed")?,
            // Nobody could be told, and a grab would never end. systemd starts
            // the daemon again.
            _ = &mut bus_lost => return Err("D-Bus connection lost".into()),
        };
        if input == Input::LeftPress {
            ctrl.feed(KeyEvent::OtherDown, at);
        }
        match input {
            Input::Key(event) if ctrl.feed(event, at) => {
                if keyboards.other_key_held() {
                    debug!("double Ctrl ignored: another key is held");
                    continue;
                }
                info!("double Ctrl detected");
                announce(&conn, Signal::Triggered).await;
            },
            Input::LeftPress if click.press(at) => {
                debug!("double click detected");
                announce(&conn, Signal::DoubleClicked).await;
            },
            Input::LeftRight => {
                debug!("left-held + right click detected");
                announce(&conn, Signal::LeftRightClicked).await;
            },
            _ => {},
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use evdev::AttributeSet;

    #[test]
    fn classify_ctrl_press_and_release() {
        assert_eq!(classify(KeyCode::KEY_LEFTCTRL, 1), Some(KeyEvent::CtrlDown));
        assert_eq!(classify(KeyCode::KEY_RIGHTCTRL, 0), Some(KeyEvent::CtrlUp));
    }

    #[test]
    fn only_keys_to_type_and_move_with_are_held() {
        let held = |keys: &[KeyCode]| has_other_key(&keys.iter().collect::<AttributeSet<_>>());
        assert!(!held(&[KeyCode::KEY_LEFTCTRL, KeyCode::KEY_RIGHTCTRL]));
        assert!(!held(&[KeyCode::BTN_LEFT, KeyCode::KEY_BRIGHTNESSUP, KeyCode::KEY_CAPSLOCK]));
        for key in [KeyCode::KEY_W, KeyCode::KEY_LEFTSHIFT, KeyCode::KEY_UP, KeyCode::KEY_YEN] {
            assert!(held(&[KeyCode::KEY_LEFTCTRL, key]), "{key:?}");
        }
    }

    #[test]
    fn an_event_read_late_counts_from_when_it_happened() {
        let (wall, now) = (SystemTime::now(), Instant::now());
        let late = Duration::from_millis(200);
        assert_eq!(pressed_at(wall - late, wall, now), now - late);
        assert_eq!(pressed_at(wall, wall, now), now);
    }

    #[test]
    fn a_changed_clock_does_not_move_an_event() {
        let (wall, now) = (SystemTime::now(), Instant::now());
        let hour = Duration::from_secs(3600);
        assert_eq!(pressed_at(wall + hour, wall, now), now);
        assert_eq!(pressed_at(wall - hour, wall, now), now);
    }

    #[test]
    fn classify_ignores_repeat_and_other_releases() {
        assert_eq!(classify(KeyCode::KEY_LEFTCTRL, 2), None);
        assert_eq!(classify(KeyCode::KEY_C, 0), None);
        assert_eq!(classify(KeyCode::KEY_C, 1), Some(KeyEvent::OtherDown));
    }

    fn key(device: DeviceKind, code: KeyCode, value: i32) -> Option<Input> {
        device.input(EventType::KEY, code.0, value)
    }

    #[test]
    fn own_virtual_devices_are_not_monitored() {
        assert!(!DeviceKind::of(Some(VIRTUAL_MOUSE_NAME), false, true).is_monitored());
        assert!(DeviceKind::of(Some("Topre REALFORCE 112JP"), true, false).keyboard);
    }

    #[test]
    fn mice_are_monitored_for_left_presses() {
        let mouse = DeviceKind::of(Some("Logitech MX Anywhere 3"), false, true);
        assert!(mouse.is_monitored() && !mouse.keyboard);
        assert_eq!(key(mouse, KeyCode::BTN_LEFT, 1), Some(Input::LeftPress));
        assert_eq!(key(mouse, KeyCode::BTN_LEFT, 0), None);
        assert_eq!(key(mouse, KeyCode::KEY_LEFTCTRL, 1), None);
    }

    #[test]
    fn other_buttons_and_the_wheel_count_as_other_keys() {
        let other = Some(Input::Key(KeyEvent::OtherDown));
        let mouse = DeviceKind::of(Some("Logitech MX Anywhere 3"), false, true);
        assert_eq!(key(mouse, KeyCode::BTN_RIGHT, 1), other);
        assert_eq!(key(mouse, KeyCode::BTN_RIGHT, 0), None);
        let turn = |axis: RelativeAxisCode| mouse.input(EventType::RELATIVE, axis.0, 1);
        assert_eq!(turn(RelativeAxisCode::REL_WHEEL), other);
        assert_eq!(turn(RelativeAxisCode::REL_X), None);
        assert_eq!(mouse.input(EventType::SYNCHRONIZATION, 0, 0), None);
    }

    #[test]
    fn combined_receiver_reports_keys_and_clicks() {
        let combo = DeviceKind::of(Some("Logitech USB Receiver"), true, true);
        assert_eq!(key(combo, KeyCode::KEY_LEFTCTRL, 1), Some(Input::Key(KeyEvent::CtrlDown)));
        assert_eq!(key(combo, KeyCode::BTN_LEFT, 1), Some(Input::LeftPress));
    }

    #[test]
    fn interface_macro_name_matches_shared_constant() {
        // `#[zbus::interface(name = ...)]` needs a literal.
        assert_eq!(<Daemon1 as zbus::object_server::Interface>::name().as_str(), DAEMON_INTERFACE);
    }

    #[test]
    fn only_event_nodes_are_considered() {
        assert!(is_event_node(Path::new("/dev/input/event13")));
        assert!(!is_event_node(Path::new("/dev/input/mice")));
        assert!(!is_event_node(Path::new("/dev/input/by-id")));
    }
}
