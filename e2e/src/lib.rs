//! uti used like a person would: a scenario moves the pointer and types on a
//! real desktop, looks at what uti shows, and checks it.

mod apps;
mod files;
mod input;
mod keys;
#[cfg_attr(target_os = "linux", path = "linux.rs")]
#[cfg_attr(windows, path = "windows.rs")]
mod os;
pub mod picture;
mod pointer;
mod state;
mod system;

use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::fmt::Debug;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

pub use apps::{DragSource, TextApp};
pub use input::{Input, Triggers};
pub use keys::{Key, LEFT_CTRL, RIGHT_CTRL};
#[cfg(windows)]
pub use os::set_screen;
pub use os::{Background, Tray};
pub use state::{Editor, List, Palette, Settings, Spot, State};

/// A place on the screen, or a size.
pub type Point = [f64; 2];
/// x, y, width and height; those that uti tells start at its popup.
pub type Rect = [f64; 4];

/// The desktop under test.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Desktop {
    Gnome,
    Kwin,
    Sway,
    Hyprland,
    Windows,
}

/// How long something may take, on a busy machine.
const PATIENCE: Duration = Duration::from_secs(8);
/// How long to look whether something does happen that should not.
pub const STAYS: Duration = Duration::from_millis(500);

fn sleep(ms: u64) {
    thread::sleep(Duration::from_millis(ms));
}

/// Waits until `done`; false when that takes too long.
pub fn wait_for(done: impl FnMut() -> bool) -> bool {
    poll(PATIENCE, done)
}

/// What uti must not log. GDK and GIO also warn of the desktop: a frame shown
/// late, a portal that is not there.
const COMPLAINTS: [&str; 4] =
    ["Gtk-WARNING **", "Adwaita-WARNING **", "-CRITICAL **", "Missing icon: "];

/// Whether `done` gets true in this `time`.
pub fn poll(time: Duration, mut done: impl FnMut() -> bool) -> bool {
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

/// `WxH` in the environment variable `name`.
fn size(name: &str) -> Point {
    let text = env(name);
    let (width, height) = text.split_once('x').expect("WxH");
    [width.parse().expect("a width"), height.parse().expect("a height")]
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

/// Runs a program, which must succeed; its output.
pub fn run(program: &str, args: &[&str]) -> String {
    try_run(program, args).unwrap_or_else(|e| panic!("{e}"))
}

/// Replaces the file `path` in one step.
fn write(path: impl AsRef<Path>, text: &str) {
    let path = path.as_ref();
    let new = path.with_extension("new");
    fs::create_dir_all(path.parent().expect("a folder")).expect("its folder");
    // On Windows the reader of the old one, or a virus scanner, may have it open.
    let replace = || fs::write(&new, text).and_then(|()| fs::rename(&new, path));
    assert!(wait_for(|| replace().is_ok()), "{path:?}: {:?}", replace());
}

/// The text of file `path`, empty without one.
fn read(path: impl AsRef<Path>) -> String {
    String::from_utf8_lossy(&fs::read(path).unwrap_or_default()).into_owned()
}

/// A running uti on a desktop, and what was found out about it.
pub struct Uti {
    pub desktop: Desktop,
    /// The pointer and the keyboard.
    pub input: Input,
    /// Size of a monitor, without a taskbar.
    pub monitor: Point,
    /// Folder with the files of `tools/e2e/fixtures`, written with /.
    pub data: String,
    /// Id of the app "E2E Editor".
    pub editor_app: String,
    /// Top-left of the shown popup.
    origin: Cell<Point>,
    scenario: String,
    /// The feature that the checks are about.
    feature: RefCell<String>,
    failed: Cell<usize>,
    asked: Cell<usize>,
    started: Instant,
    work: PathBuf,
}

impl Uti {
    /// The hidden uti that `run.sh` started for `scenario`, once it answers.
    pub fn start(scenario: &str) -> Self {
        let desktop = match env("E2E_DESKTOP").as_str() {
            "gnome" => Desktop::Gnome,
            "kwin" => Desktop::Kwin,
            "sway" => Desktop::Sway,
            "hyprland" => Desktop::Hyprland,
            "windows" => Desktop::Windows,
            other => panic!("unknown E2E_DESKTOP: {other}"),
        };
        let uti = Self {
            desktop,
            input: Input::new(desktop, size("E2E_SCREEN")),
            monitor: size("E2E_MONITOR"),
            data: format!("{}/data", env("E2E_WORK")),
            editor_app: env("E2E_EDITOR").replace('\\', "/"),
            origin: Cell::default(),
            scenario: scenario.into(),
            feature: RefCell::default(),
            failed: Cell::new(0),
            asked: Cell::new(0),
            started: Instant::now(),
            work: env("E2E_WORK").into(),
        };
        assert!(uti.answers(), "uti does not answer");
        uti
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
        // To see what takes long.
        eprint!("{:6.2} s {line}", self.started.elapsed().as_secs_f64());
        if !ok {
            self.failed.set(self.failed.get() + 1);
            // The first few tell enough.
            if self.failed.get() <= 3 {
                self.screenshot(&format!("fail-{}", self.failed.get()));
            }
        }
    }

    /// Ends the scenario, which fails if a check did or GTK complained.
    pub fn finish(self) {
        let log = self.log();
        let complaints: Vec<&str> =
            (log.lines()).filter(|l| COMPLAINTS.iter().any(|c| l.contains(c))).collect();
        assert!(complaints.is_empty(), "{complaints:#?}");
        assert_eq!(self.failed.get(), 0, "checks failed");
    }

    /// Activates an action of uti, with a parameter unless it is empty.
    pub fn action(&self, name: &str, param: &str) {
        os::try_action(name, param).unwrap_or_else(|| panic!("uti takes the action {name}"));
    }

    fn answers(&self) -> bool {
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
            // Where frames are slow, a tab fades longer than nothing else moves,
            // and a level is open before it can be pointed at.
            let busy = now.as_ref().is_some_and(|state| {
                [r#""fading":true"#, r#""drawing":true"#]
                    .iter()
                    .any(|what| state.contains(what))
            });
            same = if now == last && !busy { same + 1 } else { 0 };
            last = now;
            sleep(20);
            same == 4
        });
    }

    pub fn visible(&self) -> bool {
        self.state().visible
    }

    pub fn hidden(&self) -> bool {
        wait_for(|| !self.visible())
    }

    /// Waits until the popup is there with the keyboard: what is typed before
    /// goes to the other app. A pinned one leaves that the keyboard.
    pub fn shown(&self) -> bool {
        let ready = || {
            let state = self.state();
            state.visible && (state.focused || state.pinned)
        };
        // Without another window, Hyprland lets the hidden popup keep the
        // keyboard: it gets the keys when shown again, and is not told so.
        let shown = if self.desktop == Desktop::Hyprland {
            wait_for(|| self.visible()) && (poll(STAYS, ready) || self.visible())
        } else {
            wait_for(ready)
        };
        self.settle();
        shown
    }

    /// Hides the popup.
    pub fn hide(&self) {
        self.action("hide", "");
        self.hidden();
    }

    /// Does what opens the popup, with the pointer at `pointer`; whether it opens.
    pub fn open(&self, pointer: Point, how: impl FnOnce()) -> bool {
        self.input.move_to(pointer);
        how();
        let shown = self.shown();
        self.locate(pointer);
        shown
    }

    /// Shows the popup afresh for `pointer`.
    pub fn show(&self, pointer: Point) -> bool {
        self.hide();
        self.open(pointer, || self.action("show", ""))
    }

    /// Shows the popup afresh for `pointer`, on the Launcher tab.
    pub fn show_launcher(&self, pointer: Point) -> bool {
        self.show(pointer);
        self.input.key(Key::Right);
        self.input.key(Key::Right);
        self.on_tab("launcher")
    }

    /// What uti shows now, all that it tells: to compare.
    pub fn look(&self) -> Value {
        self.ask()
            .and_then(|answer| serde_json::from_str(&answer).ok())
            .expect("uti answers debug-state")
    }

    /// Waits until uti got the message `msg` while `how` makes it come.
    pub fn told(&self, msg: &str, how: impl FnOnce()) -> bool {
        let line = format!("DEBUG msg={msg} ");
        let count = || self.log().matches(&line).count();
        let before = count();
        how();
        wait_for(|| count() > before)
    }
}

/// The names of `items` of a file; the type of those without.
pub fn names(items: &[Value]) -> Vec<String> {
    let name = |i: &Value| i["name"].as_str().or(i["type"].as_str()).unwrap_or_default().into();
    items.iter().map(name).collect()
}

/// The children of the folder `name` in `items`.
pub fn children(items: &[Value], name: &str) -> Vec<Value> {
    let folder = items.iter().find(|i| i["name"] == json!(name));
    folder.and_then(|f| f["children"].as_array().cloned()).unwrap_or_default()
}
