//! D-Bus, input and pictures through the compositor under test.

use crate::input::{press, Backend};
use crate::{env, read, run, sleep, try_run, wait_for, write, Desktop, Key, Point, Uti};
use evdev::uinput::VirtualDevice;
use evdev::{AttributeSet, EventType, InputEvent, KeyCode, RelativeAxisCode};
use gio::glib::variant::{ObjectPath, ToVariant, Variant};
use std::cell::RefCell;
use std::collections::HashMap;
use std::io::Write;
use std::path::Path;
use std::process::{Child, Command};
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::Instant;
use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::wl_pointer::ButtonState;
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::{
    delegate_noop, event_created_child, Connection, Dispatch, EventQueue, QueueHandle,
};
use wayland_protocols::ext::data_control::v1::client::ext_data_control_device_v1::{
    self, ExtDataControlDeviceV1,
};
use wayland_protocols::ext::data_control::v1::client::ext_data_control_manager_v1::ExtDataControlManagerV1;
use wayland_protocols::ext::data_control::v1::client::ext_data_control_offer_v1::ExtDataControlOfferV1;
use wayland_protocols::ext::data_control::v1::client::ext_data_control_source_v1::{
    self, ExtDataControlSourceV1,
};
use wayland_protocols_wlr::virtual_pointer::v1::client::zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1;
use wayland_protocols_wlr::virtual_pointer::v1::client::zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1;

const APP: &str = "io.github.noppomario.uti";
const DAEMON: &str = "io.github.noppomario.uti.Daemon";
const KEYBOARD: &str = "uti e2e keyboard";
const MOUSE: &str = "uti e2e mouse";
const REMOTE: &str = "org.gnome.Mutter.RemoteDesktop";

/// The one connection: a session of Mutter and the name of the daemon end with it.
fn bus() -> &'static gio::DBusConnection {
    static BUS: OnceLock<gio::DBusConnection> = OnceLock::new();
    BUS.get_or_init(|| {
        gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).expect("a session bus")
    })
}

fn call(
    name: &str,
    path: &str,
    iface: &str,
    method: &str,
    params: Option<Variant>,
) -> Result<Variant, gio::glib::Error> {
    let flags = gio::DBusCallFlags::NONE;
    bus().call_sync(
        Some(name),
        path,
        iface,
        method,
        params.as_ref(),
        None,
        flags,
        -1,
        gio::Cancellable::NONE,
    )
}

pub fn try_action(name: &str, param: &str) -> Option<()> {
    let params: Vec<Variant> = if param.is_empty() {
        vec![]
    } else {
        vec![param.to_variant()]
    };
    let args = (name, params, HashMap::<String, Variant>::new()).to_variant();
    let path = format!("/{}", APP.replace('.', "/"));
    call(APP, &path, "org.freedesktop.Application", "ActivateAction", Some(args))
        .ok()
        .map(drop)
}

/// Runs uti once more with `args`; its output.
pub fn run_uti(args: &str) -> String {
    run("sh", &["-c", &format!("{} {args}", env("E2E_UTI"))])
}

pub fn running(pid: &str) -> bool {
    Path::new("/proc").join(pid).exists()
}

pub fn kill(pid: &str) {
    run("kill", &["-9", pid]);
}

pub fn in_path(program: &str) -> bool {
    std::env::split_paths(&env("PATH")).any(|folder| folder.join(program).exists())
}

pub fn set_dark(dark: bool) {
    let scheme = if dark { "prefer-dark" } else { "default" };
    run("gsettings", &["set", "org.gnome.desktop.interface", "color-scheme", scheme]);
}

pub fn set_high_contrast(on: bool) {
    let on = if on { "true" } else { "false" };
    run("gsettings", &["set", "org.gnome.desktop.a11y.interface", "high-contrast", on]);
}

/// Mutter does from GNOME 51 on and Hyprland always, KWin only with a graphics
/// card, and Sway does not.
pub fn blurs(desktop: Desktop) -> bool {
    let gnome = || {
        let version = run("gnome-shell", &["--version"]);
        let major = version.split([' ', '.']).find_map(|part| part.parse::<u32>().ok());
        major.expect("the version of GNOME Shell") >= 51
    };
    match desktop {
        Desktop::Gnome => gnome(),
        Desktop::Hyprland => true,
        _ => false,
    }
}

/// What starts uti with the session.
pub fn autostart(work: &Path) -> Option<String> {
    std::fs::read_to_string(work.join("config/autostart/uti.desktop")).ok()
}

pub fn restart_daemon(work: &Path) {
    if std::env::var_os("E2E_DAEMON").is_none() {
        // The name that `Devices` has in its place.
        let dbus = "org.freedesktop.DBus";
        for (method, args) in [
            ("ReleaseName", (DAEMON,).to_variant()),
            ("RequestName", (DAEMON, 0u32).to_variant()),
        ] {
            call(dbus, "/org/freedesktop/DBus", dbus, method, Some(args)).expect(method);
        }
        return;
    }
    let opened = || read(work.join("daemon.log")).matches("] monitoring").count();
    let before = opened();
    write(work.join("restart-daemon"), "\n");
    run("kill", &[read(work.join("daemon.pid")).trim()]);
    assert!(wait_for(|| opened() >= before + 2), "uti-daemon opens the devices again");
}

/// Runs `js` in GNOME Shell (`--unsafe-mode`) and returns its result.
fn shell_eval<T: serde::de::DeserializeOwned>(js: &str) -> T {
    let shell = "org.gnome.Shell";
    let answer =
        call(shell, "/org/gnome/Shell", shell, "Eval", Some((js,).to_variant())).expect("Eval");
    let (ok, result) = answer.get::<(bool, String)>().expect("(bs)");
    assert!(ok, "Eval: {result}");
    serde_json::from_str(&result).expect("JSON")
}

pub fn window_origin(uti: &Uti) -> Option<Point> {
    if uti.desktop != Desktop::Gnome {
        return None;
    }
    shell_eval(
        "(() => { const r = global.get_window_actors().map(a => a.meta_window)
        .find(w => w.title === 'uti')?.get_frame_rect(); return r ? [r.x, r.y] : null; })()",
    )
}

const EXTENSION: &str = "uti@noppomario.github.io";

pub fn enable_extension(on: bool) {
    let turn = if on { "enable" } else { "disable" };
    let _: bool =
        shell_eval(&format!("(Main.extensionManager.{turn}Extension('{EXTENSION}'), true)"));
}

/// Sets the clipboard, without a window: GNOME does it itself, elsewhere a
/// clipboard manager may.
pub fn copy(desktop: Desktop, text: &str) {
    if desktop == Desktop::Gnome {
        let text = serde_json::to_string(text).expect("JSON");
        return shell_eval(&format!(
            "(imports.gi.St.Clipboard.get_default()
            .set_text(imports.gi.St.ClipboardType.CLIPBOARD, {text}), null)"
        ));
    }
    let connection = Connection::connect_to_env().expect("a compositor");
    let (globals, mut queue) = registry_queue_init::<Copied>(&connection).expect("its globals");
    let handle = queue.handle();
    let seat: WlSeat = globals.bind(&handle, 1..=1, ()).expect("a seat");
    let manager: ExtDataControlManagerV1 = globals.bind(&handle, 1..=1, ()).expect("data control");
    let source = manager.create_data_source(&handle, ());
    source.offer("text/plain;charset=utf-8".into());
    manager.get_data_device(&seat, &handle, ()).set_selection(Some(&source));
    let mut copied = Copied {
        text: text.into(),
        replaced: false,
    };
    queue.roundtrip(&mut copied).expect("the compositor answers");
    // It gives the text to who asks, until something else is copied.
    std::thread::spawn(
        move || {
            while !copied.replaced && queue.blocking_dispatch(&mut copied).is_ok() {}
        },
    );
}

/// A text in the clipboard.
struct Copied {
    text: String,
    replaced: bool,
}
impl Dispatch<WlRegistry, GlobalListContents> for Copied {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
impl Dispatch<ExtDataControlSourceV1, ()> for Copied {
    fn event(
        copied: &mut Self,
        _: &ExtDataControlSourceV1,
        event: ext_data_control_source_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_data_control_source_v1::Event::Send { fd, .. } => {
                // Who asked may have gone.
                let _ = std::fs::File::from(fd).write_all(copied.text.as_bytes());
            },
            _ => copied.replaced = true,
        }
    }
}
delegate_noop!(Copied: ignore WlSeat);
delegate_noop!(Copied: ExtDataControlManagerV1);
impl Dispatch<ExtDataControlDeviceV1, ()> for Copied {
    fn event(
        _: &mut Self,
        _: &ExtDataControlDeviceV1,
        _: ext_data_control_device_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
    event_created_child!(Copied, ExtDataControlDeviceV1, [
        ext_data_control_device_v1::EVT_DATA_OFFER_OPCODE => (ExtDataControlOfferV1, ()),
    ]);
}
delegate_noop!(Copied: ignore ExtDataControlOfferV1);

pub fn show_tray_icon(on: bool) {
    let _: bool = shell_eval(&format!(
        "Main.extensionManager.lookup('{EXTENSION}').stateObj.getSettings()
        .set_boolean('enable-tray-icon', {on})"
    ));
}

pub fn switcher(desktop: Desktop) -> Option<Vec<String>> {
    (desktop == Desktop::Gnome).then(|| {
        shell_eval(
            "global.display.get_tab_list(Meta.TabList.NORMAL_ALL, null).filter(w => !w.skip_taskbar).map(w => w.title)",
        )
    })
}

pub fn stranger_can(desktop: Desktop) -> Vec<&'static str> {
    let mut calls = vec![];
    if std::env::var_os("E2E_DAEMON").is_some() {
        calls.push((DAEMON, "SetMouseGrab"));
    }
    if desktop == Desktop::Gnome {
        let methods =
            ["SetAbove", "PositionAtPointer", "SetBlockBackgroundPress", "PointerOnDesktop"];
        calls.extend(methods.map(|method| ("io.github.noppomario.uti.Shell", method)));
    }
    calls.retain(|(name, method)| {
        let path = format!("/{}", name.replace('.', "/"));
        let args = (*method != "PointerOnDesktop").then(|| (false,).to_variant());
        match call(name, &path, &format!("{name}1"), method, args) {
            Ok(_) => true,
            Err(e) if e.message().contains("AccessDenied") => false,
            Err(e) => panic!("{method}: {e}"),
        }
    });
    calls.into_iter().map(|(_, method)| method).collect()
}

pub fn screenshot(desktop: Desktop, path: &Path) -> Result<(), String> {
    let path = path.to_str().expect("a path in UTF-8");
    match desktop {
        Desktop::Gnome => {
            let iface = "org.gnome.Shell.Screenshot";
            let args = (true, false, path).to_variant();
            call(iface, "/org/gnome/Shell/Screenshot", iface, "Screenshot", Some(args))
                .map(drop)
                .map_err(|e| e.to_string())
        },
        // Its virtual output draws nothing without a GPU.
        Desktop::Kwin => Ok(()),
        _ => try_run("grim", &["-c", path]).map(drop),
    }
}

/// The command for `<name>.js` of tools/e2e.
pub fn script(name: &str) -> Command {
    let mut command = Command::new("gjs");
    command.args(["-m", &format!("{}/{name}.js", env("E2E_SCRIPTS"))]).envs([
        ("WAYLAND_DISPLAY", env("E2E_DISPLAY").as_str()),
        ("GDK_BACKEND", "wayland"),
        ("GTK_A11Y", "none"),
    ]);
    if name == "desktop-app" {
        command.env("LD_PRELOAD", "libgtk4-layer-shell.so.0");
    }
    command
}

pub fn stop(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

/// The desktop without windows on it. Plasma draws it itself; KWin alone has none.
pub struct Background(Option<Child>);

impl Background {
    pub fn show(uti: &Uti) -> Self {
        Self((uti.desktop == Desktop::Kwin).then(|| {
            let app = uti.spawn("desktop-app", &[]);
            let log = format!("{}/desktop-app.log", env("E2E_WORK"));
            wait_for(|| read(&log).contains("shown"));
            sleep(200);
            app
        }))
    }
}

impl Drop for Background {
    fn drop(&mut self) {
        self.0.iter_mut().for_each(stop);
    }
}

/// A keyboard and a mouse that uti-daemon watches, or its signals.
pub struct Devices(Option<RefCell<[VirtualDevice; 2]>>);

impl Devices {
    pub fn new() -> Self {
        if std::env::var_os("E2E_DAEMON").is_none() {
            let args = (DAEMON, 0u32).to_variant();
            let dbus = "org.freedesktop.DBus";
            call(dbus, "/org/freedesktop/DBus", dbus, "RequestName", Some(args))
                .expect("the daemon's name");
            sleep(300);
            return Self(None);
        }
        // The daemon takes devices with an A key for keyboards.
        let keyboard = Self::create(
            KEYBOARD,
            &[
                KeyCode::KEY_A,
                KeyCode::KEY_C,
                KeyCode::KEY_V,
                KeyCode::KEY_LEFTCTRL,
                KeyCode::KEY_RIGHTCTRL,
            ],
            &[],
        );
        let axes = [RelativeAxisCode::REL_X, RelativeAxisCode::REL_Y];
        let mouse = Self::create(MOUSE, &[KeyCode::BTN_LEFT, KeyCode::BTN_RIGHT], &axes);
        // The daemon opens new devices as they appear.
        let log = format!("{}/daemon.log", env("E2E_WORK"));
        let opened = |name| read(&log).contains(&format!("[{name}] monitoring"));
        assert!(wait_for(|| opened(KEYBOARD) && opened(MOUSE)), "uti-daemon opens the devices");
        Self(Some(RefCell::new([keyboard, mouse])))
    }

    /// A device whose node is in the daemon's /dev/input ($E2E_INPUT).
    fn create(name: &str, keys: &[KeyCode], axes: &[RelativeAxisCode]) -> VirtualDevice {
        let build = || {
            VirtualDevice::builder()?
                .name(name)
                .with_keys(&AttributeSet::from_iter(keys))?
                .with_relative_axes(&AttributeSet::from_iter(axes))?
                .build()
        };
        let mut device = build().expect("/dev/uinput");
        let nodes = device.enumerate_dev_nodes_blocking().expect("its nodes");
        for node in nodes.flatten() {
            let event = node.file_name().expect("a name").to_str().expect("a name in UTF-8");
            let numbers = std::fs::read_to_string(format!("/sys/class/input/{event}/dev"))
                .expect("its numbers");
            let (major, minor) = numbers.trim().split_once(':').expect("major:minor");
            run(
                "mknod",
                &["-m", "600", &format!("{}/{event}", env("E2E_INPUT")), "c", major, minor],
            );
        }
        device
    }

    pub fn are_there(&self) -> bool {
        self.0.is_some()
    }

    /// Sends the signal `name` of the daemon.
    pub fn signal(&self, name: &str) {
        let path = "/io/github/noppomario/uti/Daemon";
        bus()
            .emit_signal(None, path, &format!("{DAEMON}1"), name, None)
            .expect("a signal");
        bus().flush_sync(gio::Cancellable::NONE).expect("a signal");
    }

    pub fn emit(&self, code: u16, down: bool) {
        if let Some(devices) = &self.0 {
            let mouse = usize::from(code >= KeyCode::BTN_LEFT.0);
            let event = InputEvent::new(EventType::KEY.0, code, down.into());
            devices.borrow_mut()[mouse].emit(&[event]).expect("an event");
        }
    }
}

pub fn backend(desktop: Desktop, screen: Point) -> Box<dyn Backend> {
    match desktop {
        Desktop::Gnome => Box::new(Mutter::new()),
        _ => Box::new(Wayland::new(screen)),
    }
}

/// Input through Mutter's RemoteDesktop API.
struct Mutter {
    session: String,
}

impl Mutter {
    fn new() -> Self {
        let answer = call(REMOTE, "/org/gnome/Mutter/RemoteDesktop", REMOTE, "CreateSession", None)
            .expect("a session");
        let (session,) = answer.get::<(ObjectPath,)>().expect("(o)");
        let mutter = Self {
            session: session.as_str().into(),
        };
        mutter.send("Start", None);
        // The Shell has no keyboard until the first key, which is then lost: Shift.
        mutter.key(crate::keys::SHIFT, true);
        mutter.key(crate::keys::SHIFT, false);
        sleep(300);
        // Only relative motion works without a screencast: into the bottom right
        // corner (top left is GNOME's hot corner). Motion that would leave the
        // monitor is dropped, so the step halves down to one pixel, one axis at
        // a time.
        for step in (0..=10).rev().map(|n| f64::from(1 << n)) {
            for motion in [[step, 0.0], [0.0, step], [step, 0.0], [0.0, step]] {
                mutter.motion([0.0, 0.0], motion);
            }
        }
        mutter
    }

    fn send(&self, method: &str, params: Option<Variant>) {
        call(REMOTE, &self.session, &format!("{REMOTE}.Session"), method, params)
            .unwrap_or_else(|e| panic!("{method}: {e}"));
    }

    fn key(&self, code: u16, down: bool) {
        self.send("NotifyKeyboardKeycode", Some((u32::from(code), down).to_variant()));
    }
}

impl Backend for Mutter {
    fn motion(&self, from: Point, to: Point) {
        self.send(
            "NotifyPointerMotionRelative",
            Some((to[0] - from[0], to[1] - from[1]).to_variant()),
        );
    }

    fn button(&self, code: u16, down: bool) {
        self.send("NotifyPointerButton", Some((i32::from(code), down).to_variant()));
    }

    fn chord(&self, ctrl: bool, key: Key) {
        press(ctrl, key, |code, down| self.key(code, down));
    }
}

mod fake_input {
    pub mod interfaces {
        wayland_scanner::generate_interfaces!("protocols/fake-input.xml");
    }
    use interfaces::*;
    #[allow(clippy::single_component_path_imports)] // The code below wants it here.
    use wayland_client;
    wayland_scanner::generate_client_code!("protocols/fake-input.xml");
}
use fake_input::org_kde_kwin_fake_input::OrgKdeKwinFakeInput;

struct Nothing;
impl Dispatch<WlRegistry, GlobalListContents> for Nothing {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
delegate_noop!(Nothing: OrgKdeKwinFakeInput);
delegate_noop!(Nothing: ZwlrVirtualPointerManagerV1);
delegate_noop!(Nothing: ZwlrVirtualPointerV1);

/// KWin's fake input, or the virtual pointer of wlroots and Hyprland, whose
/// keyboard is wtype.
enum Device {
    KWin(OrgKdeKwinFakeInput),
    Wlroots(ZwlrVirtualPointerV1),
}

struct Wayland {
    device: Device,
    queue: RefCell<EventQueue<Nothing>>,
    screen: [u32; 2],
    started: Instant,
}

impl Wayland {
    fn new(screen: Point) -> Self {
        let connection = Connection::connect_to_env().expect("a compositor");
        let (globals, queue) = registry_queue_init::<Nothing>(&connection).expect("its globals");
        let handle = queue.handle();
        let device = if let Ok(fake) = globals.bind::<OrgKdeKwinFakeInput, _, _>(&handle, 4..=4, ())
        {
            fake.authenticate("uti e2e".into(), "tests".into());
            Device::KWin(fake)
        } else {
            let manager: ZwlrVirtualPointerManagerV1 =
                globals.bind(&handle, 1..=1, ()).expect("a virtual pointer");
            Device::Wlroots(manager.create_virtual_pointer(None, &handle, ()))
        };
        Self {
            device,
            queue: queue.into(),
            screen: screen.map(|n| n as u32),
            started: Instant::now(),
        }
    }

    fn sent(&self) {
        self.queue.borrow_mut().roundtrip(&mut Nothing).expect("the compositor answers");
    }

    fn now(&self) -> u32 {
        self.started.elapsed().as_millis() as u32
    }
}

impl Backend for Wayland {
    fn motion(&self, _: Point, [x, y]: Point) {
        match &self.device {
            Device::KWin(fake) => fake.pointer_motion_absolute(x, y),
            Device::Wlroots(pointer) => {
                pointer.motion_absolute(
                    self.now(),
                    x.round() as u32,
                    y.round() as u32,
                    self.screen[0],
                    self.screen[1],
                );
                pointer.frame();
            },
        }
        self.sent();
    }

    fn button(&self, code: u16, down: bool) {
        match &self.device {
            Device::KWin(fake) => fake.button(code.into(), down.into()),
            Device::Wlroots(pointer) => {
                let state = if down {
                    ButtonState::Pressed
                } else {
                    ButtonState::Released
                };
                pointer.button(self.now(), code.into(), state);
                pointer.frame();
            },
        }
        self.sent();
    }

    fn touch(&self, at: Option<Point>) -> bool {
        let Device::KWin(fake) = &self.device else {
            return false;
        };
        match at {
            Some([x, y]) => fake.touch_down(0, x, y),
            None => fake.touch_up(0),
        }
        fake.touch_frame();
        self.sent();
        true
    }

    fn chord(&self, ctrl: bool, key: Key) {
        if let Device::KWin(fake) = &self.device {
            return press(ctrl, key, |code, down| {
                fake.keyboard_key(code.into(), down.into());
                self.sent();
            });
        }
        // wtype's named keys ignore case: characters go as text.
        let name = match key {
            Key::Enter => "Return".into(),
            Key::Char(' ') => "space".into(),
            Key::Char(',') if ctrl => "comma".into(),
            Key::Char('?') => "question".into(),
            Key::Char(ch) => ch.to_string(),
            named => format!("{named:?}"),
        };
        match key {
            _ if ctrl => run("wtype", &["-M", "ctrl", "-k", &name, "-m", "ctrl"]),
            Key::Char(ch) if ch != ' ' => run("wtype", &[&name]),
            _ => run("wtype", &["-k", &name]),
        };
    }
}

const ITEM: &str = "org.kde.StatusNotifierItem";
const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const MENU: &str = "com.canonical.dbusmenu";

/// The icon of uti, used as a panel does: the button of uti for GNOME, else
/// a tray that this takes the place of.
pub struct Tray(Option<Rc<RefCell<Option<[String; 2]>>>>);

impl Tray {
    pub fn new(uti: &Uti) -> Self {
        if uti.desktop == Desktop::Gnome {
            return Self(None);
        }
        let xml = format!(
            "<node><interface name='{WATCHER}'>
            <method name='RegisterStatusNotifierItem'><arg type='s' direction='in'/></method>
            <property name='IsStatusNotifierHostRegistered' type='b' access='read'/>
            </interface></node>"
        );
        let node = gio::DBusNodeInfo::for_xml(&xml).expect("an interface");
        let item = Rc::new(RefCell::new(None));
        let registered = item.clone();
        bus()
            .register_object(
                "/StatusNotifierWatcher",
                &node.lookup_interface(WATCHER).expect("an interface"),
            )
            .method_call(move |_, sender, _, _, _, params, invocation| {
                let (service,) = params.get::<(String,)>().expect("(s)");
                let sender = sender.unwrap_or_default().to_string();
                registered.replace(Some(if service.starts_with('/') {
                    [sender, service]
                } else {
                    [service, "/StatusNotifierItem".into()]
                }));
                invocation.return_value(None);
            })
            .property(|_, _, _, _, _| true.to_variant())
            .build()
            .expect("the tray");
        let args = (WATCHER, 0u32).to_variant();
        let dbus = "org.freedesktop.DBus";
        call(dbus, "/org/freedesktop/DBus", dbus, "RequestName", Some(args))
            .expect("the name of the tray");
        // The main loop answers uti.
        wait_for(|| {
            while gio::glib::MainContext::default().iteration(false) {}
            item.borrow().is_some()
        });
        Self(Some(item))
    }

    /// Runs `js` with the `button` of uti for GNOME.
    fn button<T: serde::de::DeserializeOwned>(&self, js: &str) -> T {
        shell_eval(&format!(
            "(() => {{ const button = Main.panel.statusArea['{EXTENSION}']; {js} }})()"
        ))
    }

    fn call(&self, path: &str, iface: &str, method: &str, params: Variant) -> Variant {
        let item = self.0.as_ref().and_then(|item| item.borrow().clone());
        let [name, _] = item.expect("uti in the tray");
        call(&name, path, iface, method, Some(params)).unwrap_or_else(|e| panic!("{method}: {e}"))
    }

    /// Where the item of uti is on the bus.
    fn path(&self) -> String {
        let item = self.0.as_ref().and_then(|item| item.borrow().clone());
        item.map(|[_, path]| path).unwrap_or_default()
    }

    fn property<T: gio::glib::variant::FromVariant>(&self, name: &str) -> T {
        let properties = "org.freedesktop.DBus.Properties";
        let answer = self.call(&self.path(), properties, "Get", (ITEM, name).to_variant());
        answer.child_value(0).as_variant().and_then(|v| v.get()).expect(name)
    }

    /// Whether it is shown.
    pub fn icon(&self) -> bool {
        match &self.0 {
            None => self.button("return Boolean(button?.visible);"),
            Some(item) => {
                item.borrow().is_some()
                    && self.property::<String>("IconName") == APP
                    && self.property::<String>("Status") == "Active"
            },
        }
    }

    pub fn click(&self) {
        if self.0.is_none() {
            self.choose("Show/Hide");
        } else {
            self.call(&self.path(), ITEM, "Activate", (0i32, 0i32).to_variant());
        }
    }

    /// Opens the menu in the panel of GNOME.
    pub fn open(&self) {
        let _: bool = self.button("button.menu.open(); return true;");
    }

    /// Closes it.
    pub fn close(&self) {
        let _: bool = self.button("button.menu.close(); return true;");
    }

    /// The labels of the menu, with their numbers in it.
    fn entries(&self) -> Vec<(String, i32)> {
        let menu: ObjectPath = self.property("Menu");
        let args = (0i32, -1i32, Vec::<String>::new()).to_variant();
        let layout = self.call(menu.as_str(), MENU, "GetLayout", args);
        let children = layout.child_value(1).child_value(2);
        let entry = |child: Variant| {
            let child = child.as_variant()?;
            let (id, properties) = (child.child_value(0).get()?, child.child_value(1));
            let properties: HashMap<String, Variant> = properties.get()?;
            Some((properties.get("label")?.get()?, id))
        };
        children.iter().filter_map(entry).collect()
    }

    pub fn labels(&self) -> Vec<String> {
        if self.0.is_none() {
            return self.button(
                "return button.menu._getMenuItems().filter(i => i.label?.text).map(i => i.label.text);",
            );
        }
        self.entries().into_iter().map(|(label, _)| label).collect()
    }

    /// Chooses the entry `label` of the menu.
    pub fn choose(&self, label: &str) {
        if self.0.is_none() {
            self.open();
            let _: bool = self.button(&format!(
                "button.menu._getMenuItems().find(i => i.label?.text === '{label}').activate(null);
                return true;"
            ));
            return;
        }
        let entries = self.entries();
        let (_, id) = entries.iter().find(|(l, _)| l == label).expect(label);
        let menu: ObjectPath = self.property("Menu");
        let args = (*id, "clicked", 0i32.to_variant(), 0u32).to_variant();
        self.call(menu.as_str(), MENU, "Event", args);
    }
}
