//! uti used like a person would: a scenario moves the pointer and types on a
//! real desktop, looks at what uti shows, and checks it.

mod keys;
#[cfg_attr(target_os = "linux", path = "linux.rs")]
#[cfg_attr(windows, path = "windows.rs")]
mod os;

use serde::Deserialize;
use std::cell::{Cell, RefCell};
use std::fmt::Debug;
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

/// How long something may take, on a busy machine.
const PATIENCE: Duration = Duration::from_secs(5);
/// How long to look whether something does happen that should not.
const STAYS: Duration = Duration::from_millis(500);

fn sleep(ms: u64) {
    thread::sleep(Duration::from_millis(ms));
}

/// Waits until `done`; false when that takes too long.
pub fn wait_for(done: impl FnMut() -> bool) -> bool {
    poll(PATIENCE, done)
}

fn poll(time: Duration, mut done: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + time;
    loop {
        if done() {
            return true;
        }
        if Instant::now() >= end {
            return false;
        }
        sleep(10);
    }
}

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("{name} is not set: run `just e2e`"))
}

/// Runs a command to its end and returns what it printed.
fn try_run(program: &str, args: &[&str]) -> Result<String, String> {
    let out = Command::new(program)
        .args(args)
        .output()
        .map_err(|e| format!("{program}: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(format!("{program} {args:?}: {}", String::from_utf8_lossy(&out.stderr)))
    }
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
    asked: Cell<usize>,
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
            asked: Cell::new(0),
            work: env("E2E_WORK").into(),
        }
    }

    /// Starts the checks of feature `id`, `<scenario>.<id>` in spec.toml: it
    /// works when each of them passes.
    pub fn feature(&self, id: &str) {
        self.feature.replace(format!("{}.{id}", self.scenario));
    }

    /// Waits until `done`, and writes down whether that came; the scenario goes on.
    pub fn check(&self, what: &str, done: impl FnMut() -> bool) {
        self.result(wait_for(done), what);
    }

    /// Waits until `actual` gives `expected`, else writes down what it gives.
    pub fn expect<A: Debug + PartialEq<E>, E: Debug>(
        &self,
        what: &str,
        expected: E,
        mut actual: impl FnMut() -> A,
    ) {
        let ok = wait_for(|| actual() == expected);
        let but = if ok {
            String::new()
        } else {
            format!(": {:?}, not {expected:?}", actual())
        };
        self.result(ok, &format!("{what}{but}"));
    }

    /// Checks that `fine` stays true for a while: what should not happen does not.
    pub fn stays(&self, what: &str, mut fine: impl FnMut() -> bool) {
        self.result(!poll(STAYS, || !fine()), what);
    }

    fn result(&self, ok: bool, what: &str) {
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
        poll(3 * PATIENCE, || self.ask().is_some())
    }

    /// What uti answers to `debug-state`.
    fn ask(&self) -> Option<String> {
        // A file of its own for each answer: Windows may still hold the last one.
        self.asked.set(self.asked.get() + 1);
        let path = self.work.join(format!("state-{}.json", self.asked.get()));
        os::try_action("debug-state", path.to_str()?)?;
        let mut state = String::new();
        // It may be there and not yet written.
        let answered = poll(PATIENCE, || {
            fs::read_to_string(&path).is_ok_and(|text| {
                state = text;
                state.ends_with('}')
            })
        });
        let _ = fs::remove_file(&path);
        answered.then_some(state)
    }

    /// What uti shows now.
    pub fn state(&self) -> State {
        let answer = self.ask().expect("uti answers debug-state");
        serde_json::from_str(&answer).unwrap_or_else(|e| panic!("{e}: {answer}"))
    }

    /// Waits until nothing moves in uti: rows are where they stay.
    pub fn settle(&self) {
        let mut last = None;
        let mut same = 0;
        wait_for(|| {
            let now = self.ask();
            same = if now == last { same + 1 } else { 0 };
            last = now;
            sleep(20);
            same == 4
        });
    }

    pub fn visible(&self) -> bool {
        self.state().visible
    }

    /// Waits until the popup is there with the keyboard: what is typed before
    /// goes to the other app.
    pub fn shown(&self) -> bool {
        let shown = wait_for(|| {
            let state = self.state();
            state.visible && state.focused
        });
        self.settle();
        shown
    }

    pub fn hidden(&self) -> bool {
        wait_for(|| !self.visible())
    }

    /// Hides the popup.
    pub fn hide(&self) {
        self.action("hide", "");
        self.hidden();
    }

    /// Waits for `tab`, and until its page has slid in.
    pub fn on_tab(&self, tab: &str) -> bool {
        let there = wait_for(|| self.state().tab == tab);
        self.settle();
        there
    }

    /// Top-left of the shown popup: asked where the desktop tells, else where
    /// uti should have put it for `pointer`. Clicks then tell whether it is there.
    pub fn origin(&self, pointer: Point) -> Point {
        if matches!(self.desktop, Desktop::Gnome | Desktop::Windows) {
            let mut origin = None;
            wait_for(|| {
                origin = os::window_origin(self);
                origin.is_some()
            });
            return origin.expect("the window of uti");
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

    /// Clicks the entry `text` in list `level` of the Launcher, once it is
    /// there; false when it does not come.
    pub fn click_entry(&self, pointer: Point, level: usize, text: &str) -> bool {
        let place = || {
            let state = self.state();
            let level = state.levels.get(level)?;
            let index = level.texts.iter().position(|t| t == text)?;
            // A rebuilt list first has rows without a place.
            level.rows.get(index).copied().filter(|row| row[2] > 0.0)
        };
        if !wait_for(|| place().is_some()) {
            return false;
        }
        self.settle();
        place().map(|row| self.click_row(pointer, row)).is_some()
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
        wait_for(|| self.state().settings.is_some_and(|s| s.active));
        self.action("debug-setting", &format!("{title}={value}"));
        let done =
            wait_for(|| self.log().contains(&format!("DEBUG setting {title}={value}: true")));
        self.action("debug-key", "close-settings");
        wait_for(|| self.state().settings.is_none());
        // Until it has faded out.
        sleep(400);
        done
    }

    /// What uti printed so far.
    pub fn log(&self) -> String {
        String::from_utf8_lossy(&fs::read(env("E2E_LOG")).unwrap_or_default()).into_owned()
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
        let path = self.work.join(format!("{name}.png"));
        if let Err(e) = os::screenshot(self.desktop, &path) {
            eprintln!("no screenshot {name}: {e}");
        }
    }

    /// Bares the desktop's background until it is dropped.
    pub fn show_background(&self) -> os::Background {
        os::Background::show(self)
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
    fn read(&self) -> Option<TextAppState> {
        serde_json::from_str(&fs::read_to_string(&self.out).ok()?).ok()
    }

    /// What its text area has.
    pub fn text(&self) -> String {
        self.read().map(|s| s.text).unwrap_or_default()
    }

    /// Waits until it covers the screen, with the keyboard.
    pub fn shown(&self) -> bool {
        let shown = wait_for(|| self.active());
        // Until GNOME has let it grow to its size.
        sleep(300);
        shown
    }

    /// Whether it has the keyboard.
    pub fn active(&self) -> bool {
        self.read().is_some_and(|s| s.active)
    }
}

#[derive(Deserialize)]
struct TextAppState {
    text: String,
    active: bool,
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
    }

    /// Moves to a place in a straight line.
    pub fn glide(&self, to: Point) {
        let from = self.at.get();
        for step in 1..=10 {
            let part = f64::from(step) / 10.0;
            self.motion([0, 1].map(|i| from[i] + (to[i] - from[i]) * part));
            sleep(10);
        }
    }

    pub fn click(&self) {
        self.backend.button(BTN_LEFT, true);
        self.backend.button(BTN_LEFT, false);
    }

    pub fn key(&self, key: Key) {
        self.backend.chord(false, key);
        sleep(10);
    }

    /// Presses the key of `letter` with Ctrl.
    pub fn ctrl(&self, letter: char) {
        self.backend.chord(true, Key::Char(letter));
        sleep(10);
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
    }
}

impl Default for Triggers {
    fn default() -> Self {
        Self::new()
    }
}
