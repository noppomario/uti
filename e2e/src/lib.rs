//! uti used like a person would: a scenario moves the pointer and types on a
//! real desktop, looks at what uti shows, and checks it.

mod keys;
#[cfg_attr(target_os = "linux", path = "linux.rs")]
#[cfg_attr(windows, path = "windows.rs")]
mod os;

use serde::Deserialize;
use std::cell::{Cell, RefCell};
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Child, Command};
use std::thread;
use std::time::{Duration, Instant};

pub use keys::Key;

/// A place on the screen, or a size.
pub type Point = [f64; 2];

const BTN_LEFT: u16 = 0x110;
const BTN_RIGHT: u16 = 0x111;

/// The desktop under test.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Desktop {
    Gnome,
    Kwin,
    Sway,
    Hyprland,
    Windows,
}

/// What uti shows (its action `debug-state`).
#[derive(Deserialize)]
pub struct State {
    pub visible: bool,
    /// Has the keyboard.
    pub focused: bool,
    pub size: Point,
    /// Where the window starts in its surface, inside the shadow.
    pub offset: Point,
    pub tab: String,
    pub levels: Vec<Level>,
    pub snippets: Rows,
    pub settings: Option<Settings>,
}

/// A list of the Launcher.
#[derive(Deserialize)]
pub struct Level {
    pub texts: Vec<String>,
    pub rows: Vec<[f64; 4]>,
}

/// Where the rows of a list are in the window: x, y, width, height.
#[derive(Deserialize)]
pub struct Rows {
    pub rows: Vec<[f64; 4]>,
}

/// The Settings window.
#[derive(Deserialize)]
pub struct Settings {
    pub active: bool,
}

/// Waits `ms` milliseconds.
pub fn sleep(ms: u64) {
    thread::sleep(Duration::from_millis(ms));
}

/// Waits up to `ms` until `done`.
pub fn wait_for(ms: u64, done: impl FnMut() -> bool) -> bool {
    poll(ms, 100, done)
}

fn poll(ms: u64, every: u64, mut done: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + Duration::from_millis(ms);
    loop {
        if done() {
            return true;
        }
        if Instant::now() >= end {
            return false;
        }
        sleep(every);
    }
}

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("{name} is not set: run `just e2e`"))
}

/// Runs a command to its end and returns what it printed.
fn run(program: &str, args: &[&str]) -> String {
    let out = Command::new(program)
        .args(args)
        .output()
        .unwrap_or_else(|e| panic!("{program}: {e}"));
    assert!(
        out.status.success(),
        "{program} {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// A running uti on a desktop, and what was found out about it.
pub struct Uti {
    pub desktop: Desktop,
    /// The pointer and the keyboard.
    pub input: Input,
    scenario: String,
    /// The feature that the checks are about.
    feature: RefCell<String>,
    failed: Cell<usize>,
    work: PathBuf,
}

impl Uti {
    /// The uti that `run.sh` started for `scenario`.
    pub fn start(scenario: &str) -> Self {
        let desktop = match env("E2E_DESKTOP").as_str() {
            "gnome" => Desktop::Gnome,
            "kwin" => Desktop::Kwin,
            "sway" => Desktop::Sway,
            "hyprland" => Desktop::Hyprland,
            "windows" => Desktop::Windows,
            other => panic!("unknown E2E_DESKTOP: {other}"),
        };
        Self {
            desktop,
            input: Input::new(desktop, size("E2E_SCREEN")),
            scenario: scenario.into(),
            feature: RefCell::default(),
            failed: Cell::new(0),
            work: env("E2E_WORK").into(),
        }
    }

    /// Starts the checks of feature `id`, `<scenario>.<id>` in spec.toml: it
    /// works when each of them passes.
    pub fn feature(&self, id: &str) {
        self.feature.replace(format!("{}.{id}", self.scenario));
    }

    /// Writes down whether `ok`; the scenario goes on.
    pub fn check(&self, ok: bool, what: &str) {
        let line =
            format!("{} [{}] {what}\n", if ok { "ok  " } else { "FAIL" }, self.feature.borrow());
        let results = fs::OpenOptions::new().create(true).append(true).open(env("E2E_RESULTS"));
        results
            .and_then(|mut file| file.write_all(line.as_bytes()))
            .expect("E2E_RESULTS");
        if !ok {
            self.failed.set(self.failed.get() + 1);
            // The first few tell enough.
            if self.failed.get() <= 3 {
                self.screenshot(&format!("fail-{}", self.failed.get()));
            }
        }
    }

    /// Ends the scenario, which fails if a check did.
    pub fn finish(self) {
        assert_eq!(self.failed.get(), 0, "checks failed");
    }

    /// Whether the popup opens at the pointer here, or centered.
    pub fn at_pointer(&self) -> bool {
        self.desktop != Desktop::Sway
    }

    /// Activates an action of uti, with a parameter unless it is empty.
    pub fn action(&self, name: &str, param: &str) {
        os::action(name, param);
    }

    /// Waits until uti answers.
    pub fn answers(&self) -> bool {
        wait_for(15000, || self.ask().is_some())
    }

    fn ask(&self) -> Option<State> {
        let path = self.work.join("state.json");
        let _ = fs::remove_file(&path);
        os::try_action("debug-state", path.to_str()?)?;
        let mut state = None;
        poll(2000, 5, || {
            state =
                fs::read_to_string(&path).ok().and_then(|text| serde_json::from_str(&text).ok());
            state.is_some()
        });
        state
    }

    /// What uti shows now.
    pub fn state(&self) -> State {
        self.ask().expect("uti answers debug-state")
    }

    pub fn visible(&self) -> bool {
        self.state().visible
    }

    /// Waits until the popup is there with the keyboard: what is typed before
    /// goes to the other app.
    pub fn shown(&self) -> bool {
        wait_for(5000, || {
            let state = self.state();
            state.visible && state.focused
        })
    }

    pub fn hidden(&self) -> bool {
        wait_for(3000, || !self.visible())
    }

    /// Waits for `tab`, and until its page has slid in.
    pub fn on_tab(&self, tab: &str) -> bool {
        let there = wait_for(5000, || self.state().tab == tab);
        sleep(500);
        there
    }

    /// Top-left of the shown popup: asked where the desktop tells, else where
    /// uti should have put it for `pointer`. Clicks then tell whether it is there.
    pub fn origin(&self, pointer: Point) -> Point {
        if let Some(origin) = os::window_origin(self) {
            return origin;
        }
        if self.at_pointer() {
            return pointer;
        }
        let (monitor, popup) = (size("E2E_MONITOR"), self.state().size);
        let left = (pointer[0] / monitor[0]).floor() * monitor[0];
        [
            left + ((monitor[0] - popup[0]) / 2.0).round(),
            ((monitor[1] - popup[1]) / 2.0).round(),
        ]
    }

    /// Clicks in the middle of `row` of the popup shown for `pointer`.
    pub fn click_row(&self, pointer: Point, row: [f64; 4]) {
        let origin = self.origin(pointer);
        let [x, y, width, height] = row;
        self.input.glide([origin[0] + x + width / 2.0, origin[1] + y + height / 2.0]);
        self.input.click();
    }

    /// Clicks the entry `text` in list `level` of the Launcher; false when it
    /// is not there.
    pub fn click_entry(&self, pointer: Point, level: usize, text: &str) -> bool {
        let state = self.state();
        let Some(level) = state.levels.get(level) else {
            return false;
        };
        let Some(index) = level.texts.iter().position(|t| t == text) else {
            return false;
        };
        self.click_row(pointer, level.rows[index]);
        true
    }

    /// Texts in list `level` of the Launcher.
    pub fn entries(&self, level: usize) -> Vec<String> {
        self.state().levels.into_iter().nth(level).map(|l| l.texts).unwrap_or_default()
    }

    /// Texts of the saved clipboard history, newest first.
    pub fn history(&self) -> Vec<String> {
        #[derive(Deserialize)]
        struct History {
            items: Vec<Item>,
        }
        #[derive(Deserialize)]
        struct Item {
            text: String,
        }
        let saved = fs::read_to_string(env("E2E_HISTORY")).unwrap_or_default();
        let history = serde_json::from_str(&saved).unwrap_or(History { items: vec![] });
        history.items.into_iter().map(|i| i.text.replace("\r\n", "\n")).collect()
    }

    /// Changes the settings row titled `title` as if used, with Settings open
    /// only meanwhile.
    pub fn set(&self, title: &str, value: &str) -> bool {
        self.action("settings", "");
        wait_for(5000, || self.state().settings.is_some_and(|s| s.active));
        self.action("debug-setting", &format!("{title}={value}"));
        sleep(300);
        let log = fs::read(env("E2E_LOG")).unwrap_or_default();
        let done =
            String::from_utf8_lossy(&log).contains(&format!("DEBUG setting {title}={value}: true"));
        self.action("debug-key", "close-settings");
        wait_for(5000, || self.state().settings.is_none());
        sleep(1500);
        done
    }

    /// Titles of the windows that Alt+Tab offers, where the desktop tells.
    pub fn switcher(&self) -> Option<Vec<String>> {
        os::switcher(self.desktop)
    }

    /// What other programs than uti may do through its helpers.
    pub fn stranger_can(&self) -> Vec<&'static str> {
        os::stranger_can(self.desktop)
    }

    /// Saves the whole screen to `<name>.png`, where the desktop can.
    pub fn screenshot(&self, name: &str) {
        os::screenshot(self.desktop, &self.work.join(format!("{name}.png")));
    }

    /// Bares the desktop's background until it is dropped.
    pub fn show_background(&self) -> os::Background {
        let background = os::Background::show(self);
        sleep(2000);
        background
    }

    /// Starts another app, with one text area that has the keyboard.
    pub fn start_text_app(&self) -> TextApp {
        let out = self.work.join("text-app.json");
        let _ = fs::remove_file(&out);
        let app = self.spawn("text-app", &[out.to_str().expect("a path in UTF-8")]);
        TextApp { app, out }
    }

    /// Starts the program `name` of tools/e2e, its output in `<name>.log`.
    fn spawn(&self, name: &str, args: &[&str]) -> Child {
        let log = fs::File::create(self.work.join(format!("{name}.log"))).expect("a log");
        let mut command = os::script(name);
        command.args(args).stdout(log.try_clone().expect("a log")).stderr(log);
        command.spawn().unwrap_or_else(|e| panic!("{name}: {e}"))
    }
}

/// `WxH` in the environment variable `name`.
fn size(name: &str) -> Point {
    let text = env(name);
    let (width, height) = text.split_once('x').expect("WxH");
    [width.parse().expect("a width"), height.parse().expect("a height")]
}

/// Another app to copy from and paste into; ends when it is dropped.
pub struct TextApp {
    app: Child,
    out: PathBuf,
}

impl TextApp {
    /// What its text area has.
    pub fn text(&self) -> Option<String> {
        serde_json::from_str(&fs::read_to_string(&self.out).ok()?).ok()
    }

    /// Waits until its text area has `text`.
    pub fn has(&self, text: &str) -> bool {
        wait_for(5000, || self.text().as_deref() == Some(text))
    }
}

impl Drop for TextApp {
    fn drop(&mut self) {
        os::stop(&mut self.app);
    }
}

/// The pointer and the keyboard.
pub struct Input {
    backend: Box<dyn Backend>,
    at: Cell<Point>,
}

/// How a desktop takes input.
trait Backend {
    fn motion(&self, from: Point, to: Point);
    fn button(&self, code: u16, down: bool);
    fn chord(&self, ctrl: bool, key: Key);
}

/// Presses the keys of `key` one after the other and releases them.
fn press(ctrl: bool, key: Key, send: impl Fn(u16, bool)) {
    let mut codes = key.codes();
    if ctrl {
        codes.insert(0, keys::CTRL);
    }
    codes.iter().for_each(|&code| send(code, true));
    codes.iter().rev().for_each(|&code| send(code, false));
}

impl Input {
    fn new(desktop: Desktop, screen: Point) -> Self {
        let corner = [screen[0] - 1.0, screen[1] - 1.0];
        let backend = os::backend(desktop, screen);
        backend.motion(corner, corner);
        Self {
            backend,
            at: Cell::new(corner),
        }
    }

    fn motion(&self, to: Point) {
        self.backend.motion(self.at.replace(to), to);
    }

    /// Jumps to a place in one motion.
    pub fn move_to(&self, to: Point) {
        self.motion(to);
        sleep(30);
    }

    /// Moves to a place in a straight line.
    pub fn glide(&self, to: Point) {
        let from = self.at.get();
        for step in 1..=10 {
            let part = f64::from(step) / 10.0;
            self.motion([0, 1].map(|i| from[i] + (to[i] - from[i]) * part));
            sleep(15);
        }
        sleep(30);
    }

    pub fn click(&self) {
        self.backend.button(BTN_LEFT, true);
        self.backend.button(BTN_LEFT, false);
        sleep(100);
    }

    pub fn key(&self, key: Key) {
        self.backend.chord(false, key);
        sleep(120);
    }

    /// Presses the key of `letter` with Ctrl.
    pub fn ctrl(&self, letter: char) {
        self.backend.chord(true, Key::Char(letter));
        sleep(120);
    }

    pub fn type_text(&self, text: &str) {
        text.chars().for_each(|ch| self.key(Key::Char(ch)));
    }
}

/// Double Ctrl and the mouse triggers, on devices that uti or uti-daemon
/// watches; without the daemon (no E2E_DAEMON), its signals.
pub struct Triggers(os::Devices);

impl Triggers {
    pub fn new() -> Self {
        Self(os::Devices::new())
    }

    pub fn double_ctrl(&self) {
        let tap = [(keys::CTRL, true), (keys::CTRL, false)];
        self.play("Triggered", &[tap, tap].concat());
    }

    /// Left double click where the pointer is.
    pub fn double_click(&self) {
        let tap = [(BTN_LEFT, true), (BTN_LEFT, false)];
        self.play("DoubleClicked", &[tap, tap].concat());
    }

    /// Right click while the left button is held.
    pub fn left_right_click(&self) {
        let right = [(BTN_LEFT, true), (BTN_RIGHT, true), (BTN_RIGHT, false), (BTN_LEFT, false)];
        self.play("LeftRightClicked", &right);
    }

    /// Presses (true) and releases keys and buttons, 50 ms apart.
    fn play(&self, signal: &str, steps: &[(u16, bool)]) {
        if !self.0.signal(signal) {
            for &(code, down) in steps {
                self.0.emit(code, down);
                sleep(50);
            }
        }
        sleep(100);
    }
}

impl Default for Triggers {
    fn default() -> Self {
        Self::new()
    }
}
