//! uti used like a person would: a scenario moves the pointer and types on a
//! real desktop, looks at what uti shows, and checks it.

mod apps;
mod input;
mod keys;
#[cfg_attr(target_os = "linux", path = "linux.rs")]
#[cfg_attr(windows, path = "windows.rs")]
mod os;
pub mod picture;
mod state;

use picture::Picture;
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::fmt::Debug;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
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

/// What each finished line of `log` that starts with `start` answers. uti prints a
/// line in parts: without its end, the answer may still be missing.
fn answers(log: &str, start: &str) -> Vec<bool> {
    let lines = log.split_inclusive('\n').filter_map(|line| line.strip_suffix('\n'));
    lines
        .filter_map(|line| line.strip_prefix(start))
        .map(|rest| rest == "true")
        .collect()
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

    /// Whether the popup opens at the pointer here, or centered.
    pub fn at_pointer(&self) -> bool {
        self.desktop != Desktop::Sway
    }

    /// Where the popup should open for `pointer`: all of it on its monitor.
    pub fn expected_origin(&self, pointer: Point) -> Point {
        let popup = self.state().size;
        let left = (pointer[0] / self.monitor[0]).floor() * self.monitor[0];
        let free = [self.monitor[0] - popup[0], self.monitor[1] - popup[1]];
        if self.at_pointer() {
            [left + (pointer[0] - left).min(free[0]), pointer[1].min(free[1])]
        } else {
            [left + (free[0] / 2.0).round(), (free[1] / 2.0).round()]
        }
    }

    /// Finds the shown popup: asked where the desktop tells, else where it
    /// should be. Clicks then tell whether it is there.
    fn locate(&self, pointer: Point) {
        let mut origin = None;
        if matches!(self.desktop, Desktop::Gnome | Desktop::Windows) {
            wait_for(|| {
                origin = os::window_origin(self);
                origin.is_some()
            });
        }
        self.origin.set(origin.unwrap_or_else(|| self.expected_origin(pointer)));
    }

    /// Whether the popup is really there, by where it has the pointer: just
    /// inside its corners and not outside. For desktops that do not tell.
    pub fn is_there(&self) -> bool {
        let ([left, top], [width, height]) = (self.origin(), self.state().size);
        let (right, bottom) = (left + width, top + height);
        let on_screen =
            |[x, y]: Point| x > 0.0 && y > 0.0 && x < 2.0 * self.monitor[0] && y < self.monitor[1];
        // Past its shadow and the edges to resize it.
        let (inside, outside) = (12.0, 40.0);
        [
            ([left + inside, top + inside], true),
            ([right - inside, bottom - inside], true),
            ([left - outside, top + inside], false),
            ([right + outside, bottom - inside], false),
            ([left + inside, top - outside], false),
            ([right - inside, bottom + outside], false),
        ]
        .into_iter()
        .filter(|(at, _)| on_screen(*at))
        .all(|(at, hovered)| {
            self.input.glide(at);
            wait_for(|| self.state().hovered == hovered)
        })
    }

    /// What a paste gives now: into the search entry of the popup, which is
    /// opened at `pointer` for it.
    pub fn copied(&self, pointer: Point) -> String {
        self.show(pointer);
        self.input.ctrl('f');
        wait_for(|| self.state().focus == "Search" && self.state().search_shown);
        self.settle();
        self.input.ctrl('v');
        wait_for(|| !self.state().query.is_empty());
        let text = self.state().query;
        self.hide();
        text
    }

    /// Top-left of the popup, as it was opened.
    pub fn origin(&self) -> Point {
        self.origin.get()
    }

    /// The place on the screen in the middle of `rect`, `down` of its height down.
    pub fn place(&self, rect: Rect, down: f64) -> Point {
        let ([left, top], [x, y, width, height]) = (self.origin(), rect);
        [left + x + width / 2.0, top + y + height * down]
    }

    /// Moves the pointer to the middle of `rect`.
    pub fn hover(&self, rect: Rect) {
        self.input.glide_around(self.place(rect, 0.5));
    }

    /// Points at row `text` of level `level`, and waits until it is selected.
    pub fn select(&self, level: usize, text: &str) {
        self.hover(self.entry(level, text));
        let index = self.texts(level).iter().position(|t| t == text);
        wait_for(|| self.state().levels[level].selected == index);
    }

    /// Clicks in the middle of `rect`.
    pub fn click(&self, rect: Rect) {
        self.hover(rect);
        self.input.click();
    }

    /// Clicks the button of tab `index`.
    pub fn click_tab(&self, index: u8) {
        let [x, y, width, height] = self.state().tabs;
        let button = width / 3.0;
        self.click([x + button * f64::from(index), y, button, height]);
    }

    /// Right-clicks in the middle of `rect`; the actions of the menu there.
    pub fn menu(&self, rect: Rect) -> Vec<String> {
        self.hover(rect);
        self.input.right_click();
        self.menu_actions()
    }

    /// The actions of the menu, once it is open.
    pub fn menu_actions(&self) -> Vec<String> {
        wait_for(|| self.state().menu);
        self.settle();
        self.state().menu_items.into_iter().map(|i| i.action).collect()
    }

    /// Clicks the entry of the open menu with `action`, a name that does not
    /// depend on the language.
    pub fn pick(&self, action: &str) {
        let items = self.state().menu_items;
        let item = items.iter().find(|i| i.action == action);
        self.click(item.unwrap_or_else(|| panic!("no {action} in {items:?}")).rect);
        // The click closes the menu and acts at once, but can arrive late.
        wait_for(|| !self.state().menu);
        self.settle();
    }

    /// Waits for `tab`, and until its page has slid in.
    pub fn on_tab(&self, tab: &str) -> bool {
        let there = wait_for(|| self.state().tab == tab);
        self.settle();
        there
    }

    /// Texts in list `level` of the Launcher, none when it is not open.
    pub fn texts(&self, level: usize) -> Vec<String> {
        self.state().levels.into_iter().nth(level).unwrap_or_default().texts
    }

    /// Row `index` of list `level`, once it is where it stays.
    pub fn row(&self, level: usize, index: usize) -> Rect {
        self.row_of(level, |_| Some(index))
            .unwrap_or_else(|| panic!("no row {index} in {:?}", self.state().levels.get(level)))
    }

    /// Row `text` of list `level`, once it is where it stays.
    pub fn entry(&self, level: usize, text: &str) -> Rect {
        self.row_of(level, |list| list.find(text))
            .unwrap_or_else(|| panic!("no {text} in {:?}", self.texts(level)))
    }

    fn row_of(&self, level: usize, index: impl Fn(&List) -> Option<usize>) -> Option<Rect> {
        let row = || {
            let state = self.state();
            let list = state.levels.get(level)?;
            // A rebuilt list first has rows without a place.
            list.rows.get(index(list)?).copied().filter(|row| row[2] > 0.0)
        };
        wait_for(|| row().is_some());
        self.settle();
        row()
    }

    /// Goes to the pin with the keyboard, turns it on or off, and comes back.
    pub fn toggle_pin(&self) {
        let pinned = self.state().pinned;
        wait_for(|| {
            self.input.key(Key::Up);
            self.state().focus == "Search"
        });
        for key in [Key::Right, Key::Enter, Key::Left] {
            self.input.key(key);
        }
        wait_for(|| self.state().pinned != pinned);
        self.settle();
    }

    /// Drags from one place to another, looks with `during` before it lets go,
    /// and waits for the end of the drag.
    pub fn drag(&self, from: Point, to: Point, during: impl FnOnce()) {
        self.begin_drag(from);
        self.input.glide_around(to);
        during();
        self.end_drag();
    }

    /// Presses at `from` and moves past the distance where a drag begins.
    pub fn begin_drag(&self, from: Point) {
        self.input.glide_around(from);
        self.input.button(true);
        self.input.glide([from[0] + 20.0, from[1] + 12.0]);
        // Not for long: some rows cannot be dragged.
        poll(STAYS, || {
            self.input.nudge();
            self.state().drag
        });
    }

    pub fn end_drag(&self) {
        self.release();
        self.dropped();
    }

    /// Waits until uti is done with a drop.
    pub(crate) fn dropped(&self) {
        wait_for(|| !self.state().drag);
        self.settle();
    }

    /// Lets go of what is dragged. Windows drops it only if uti took it at the
    /// motion before, and uti answers a motion too late for that very one.
    pub(crate) fn release(&self) {
        let motions = || self.log().matches("msg=DragMotion").count();
        let before = motions();
        poll(STAYS, || {
            self.input.nudge();
            motions() > before + 1
        });
        self.input.button(false);
    }

    /// Whether the dragged row would go to such a spot now. The pointer moves a
    /// little, as Windows tells of a drag that began late only then.
    pub fn over(&self, spot: impl Fn(&Spot) -> bool) -> bool {
        self.input.nudge();
        self.state().drop.as_ref().is_some_and(spot)
    }

    /// The path of file `name` in uti's folder.
    pub fn config_path(&self, name: &str) -> String {
        format!("{}/{name}", env("E2E_CONFIG"))
    }

    /// uti's file `name`, with / in paths; null while it cannot be read.
    pub fn config(&self, name: &str) -> Value {
        let mut text = read(self.config_path(name));
        if self.desktop == Desktop::Windows {
            text = text.replace(r"\\", "/");
        }
        serde_json::from_str(&text).unwrap_or_default()
    }

    pub fn write_config(&self, name: &str, text: &str) {
        write(self.config_path(name), text);
    }

    /// The items saved in `launcher.json` or `snippets.json`.
    pub fn items(&self, file: &str) -> Vec<Value> {
        self.config(file)["items"].as_array().cloned().unwrap_or_default()
    }

    /// The file with uti's history.
    pub fn history_path(&self) -> String {
        env("E2E_HISTORY")
    }

    /// Texts of the saved clipboard history, newest first.
    pub fn history(&self) -> Vec<String> {
        let saved: Value = serde_json::from_str(&read(self.history_path())).unwrap_or_default();
        let items = saved["items"].as_array().cloned().unwrap_or_default();
        let text = |i: &Value| i["text"].as_str().unwrap_or_default().replace("\r\n", "\n");
        items.iter().map(text).collect()
    }

    pub fn write_history(&self, text: &str) {
        write(self.history_path(), text);
    }

    pub fn open_settings(&self) -> bool {
        self.action("settings", "");
        wait_for(|| self.state().settings.is_some_and(|s| s.active))
    }

    pub fn close_settings(&self) {
        self.action("debug-key", "close-settings");
        wait_for(|| self.state().settings.is_none());
        // Until it has faded out.
        sleep(400);
    }

    /// Changes the row titled `title` of the open Settings as if used, or
    /// presses one without a value.
    pub fn set(&self, title: &str, value: &str) -> bool {
        let line = format!("DEBUG setting {title}={value}: ");
        let before = answers(&self.log(), &line).len();
        self.action("debug-setting", &format!("{title}={value}"));
        let mut done = None;
        wait_for(|| {
            done = answers(&self.log(), &line).get(before).copied();
            done.is_some()
        });
        done == Some(true)
    }

    /// The same, with Settings open only meanwhile.
    pub fn set_once(&self, title: &str, value: &str) -> bool {
        let done = self.open_settings() && self.set(title, value);
        self.close_settings();
        done
    }

    /// What uti printed so far, with / in paths.
    pub fn log(&self) -> String {
        let text = read(env("E2E_LOG"));
        if self.desktop != Desktop::Windows {
            return text;
        }
        let quote = '\u{1}';
        text.replace("\r\n", "\n")
            .replace(r"\\", "/")
            .replace("\\\"", &quote.to_string())
            .replace('\\', "/")
            .replace(quote, "\\\"")
    }

    /// Waits until uti has printed `text`.
    pub fn logged(&self, text: &str) -> bool {
        wait_for(|| self.log().contains(text))
    }

    /// Whether a program that the fixtures start has run: it makes the file
    /// `name` in the data folder. uti's log only says what it tried.
    pub fn started(&self, name: &str) -> bool {
        let file = format!("{}/{name}", self.data);
        wait_for(|| Path::new(&file).exists())
    }

    /// The link to file `path`.
    pub fn uri(&self, path: &str) -> String {
        let root = if self.desktop == Desktop::Windows {
            "/"
        } else {
            ""
        };
        format!("file://{root}{path}")
    }

    /// Ends uti and starts it again with `args`.
    pub fn restart(&self, args: &str) {
        self.restart_after(args, |_| self.action("quit", ""));
    }

    /// Starts uti again, hidden, after it was killed, as by a crash.
    pub fn kill(&self) {
        self.restart_after("--minimized", os::kill);
    }

    /// Replaces the program with the uti of the last releases (`E2E_OLD`), or
    /// with the one under test again, and starts that.
    #[cfg(unix)]
    pub fn replace(&self, old: bool) {
        let link = self.work.join("uti");
        let kept = self.work.join("uti-new");
        if old {
            fs::rename(&link, &kept).expect("the new uti is kept");
            std::os::unix::fs::symlink(env("E2E_OLD"), &link).expect("a link to the old uti");
        } else {
            fs::rename(&kept, &link).expect("the new uti is back");
        }
        self.restart("--minimized");
    }

    fn restart_after(&self, args: &str, end: impl FnOnce(&str)) {
        let pid = || read(self.work.join("uti.pid"));
        let old = pid();
        write(self.work.join("restart-uti"), &format!("{args}\n"));
        end(old.trim());
        assert!(wait_for(|| ![old.as_str(), ""].contains(&pid().as_str())), "uti ends");
        assert!(self.answers(), "uti starts again");
    }

    /// Whether uti ended as it should: not with an error, not by a crash.
    pub fn ended_well(&self) -> bool {
        wait_for(|| !read(self.work.join("uti.status")).is_empty())
            && read(self.work.join("uti.status")).trim() == "0"
    }

    /// Whether uti runs.
    pub fn running(&self) -> bool {
        os::running(read(self.work.join("uti.pid")).trim())
    }

    /// Runs uti once more with `args`, as a key binding would; its output.
    pub fn run(&self, args: &str) -> String {
        os::run_uti(args)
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

    /// Lets uti fail to do `what`, such as "power" or saving the file of that
    /// name, until it is empty.
    pub fn fail(&self, what: &str) {
        write(self.work.join("fail"), what);
    }

    /// Copies `text` as another app does that has no window in front.
    pub fn copy_elsewhere(&self, text: &str) {
        os::copy(self.desktop, text);
    }

    /// Ends uti-daemon and starts it again.
    pub fn restart_daemon(&self) {
        os::restart_daemon(&self.work);
    }

    /// Titles of the windows that Alt+Tab offers, where the desktop tells.
    pub fn switcher(&self) -> Option<Vec<String>> {
        os::switcher(self.desktop)
    }

    /// What other programs than uti may do through its helpers.
    pub fn stranger_can(&self) -> Vec<&'static str> {
        os::stranger_can(self.desktop)
    }

    /// Makes the style of the system dark or light.
    pub fn set_dark(&self, dark: bool) {
        os::set_dark(dark);
    }

    /// What starts uti with the session, if something does.
    pub fn autostart(&self) -> Option<String> {
        os::autostart(&self.work)
    }

    /// Whether GNOME Settings is installed.
    pub fn has_gnome_settings(&self) -> bool {
        self.desktop == Desktop::Gnome || os::in_path("gnome-control-center")
    }

    /// Turns uti for GNOME on or off.
    pub fn enable_extension(&self, on: bool) {
        os::enable_extension(on);
    }

    /// Sets its setting for the icon in the panel.
    pub fn show_tray_icon(&self, on: bool) {
        os::show_tray_icon(on);
    }

    /// Saves the whole screen to `<name>.png`; where the desktop cannot, uti alone.
    pub fn screenshot(&self, name: &str) {
        if self.desktop == Desktop::Kwin {
            // Its virtual output draws nothing without a GPU.
            if self.visible() {
                self.snapshot(name);
            }
        } else if let Err(e) = os::screenshot(self.desktop, &self.work.join(format!("{name}.png")))
        {
            eprintln!("no screenshot {name}: {e}");
        }
    }

    /// Saves uti alone, the popup with what is open beside it, to
    /// `<name>.look.png` once nothing moves in it.
    pub fn snapshot(&self, name: &str) {
        self.take("snap", name);
    }

    /// The same for the Settings window.
    pub fn snapshot_settings(&self, name: &str) {
        self.take("snap-settings", name);
    }

    fn take(&self, key: &str, name: &str) {
        let last = self.work.join("last.png");
        assert!(wait_for(|| fs::remove_file(&last).is_ok() || !last.exists()), "{last:?}");
        self.action("debug-key", key);
        let copy = self.work.join(format!("{name}.look.png"));
        // Up to twenty pictures, until two are the same.
        if !poll(2 * PATIENCE, || last.exists() && fs::copy(&last, &copy).is_ok()) {
            panic!("no picture for {name}");
        }
    }

    /// The picture that [`Uti::snapshot`] saved as `name`.
    pub fn snapshot_picture(&self, name: &str) -> Picture {
        self.picture(&format!("{name}.look.png"))
    }

    /// The one that [`Uti::screenshot`] saved.
    pub fn screen_picture(&self, name: &str) -> Picture {
        self.picture(&format!("{name}.png"))
    }

    /// uti decodes it: nothing else here can on every desktop.
    fn picture(&self, file: &str) -> Picture {
        let path = self.work.join(file);
        let path = path.to_str().expect("a path in UTF-8");
        let decoded = format!("{path}.rgba");
        self.action("debug-key", &format!("decode:{path}"));
        assert!(wait_for(|| Path::new(&decoded).exists()), "{file} is not decoded");
        let picture = Picture::new(&fs::read(&decoded).expect("the decoded picture"));
        let _ = fs::remove_file(decoded);
        picture
    }

    /// Whether this desktop blurs what is behind a see-through window, by what
    /// it is and not by what uti finds.
    pub fn desktop_blurs(&self) -> bool {
        os::blurs(self.desktop)
    }

    /// Turns high contrast on or off.
    pub fn set_high_contrast(&self, on: bool) {
        os::set_high_contrast(on);
    }

    /// Bares the desktop's background until it is dropped.
    pub fn show_background(&self) -> Background {
        Background::show(self)
    }

    /// Starts the program `name` of tools/e2e, its output in `<name>.log`.
    fn spawn(&self, name: &str, args: &[&str]) -> Child {
        let log = fs::File::create(self.work.join(format!("{name}.log"))).expect("a log");
        let mut command = os::script(name);
        command.args(args).stdout(log.try_clone().expect("a log")).stderr(log);
        command.spawn().unwrap_or_else(|e| panic!("{name}: {e}"))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_in_a_log_that_is_being_written() {
        let log = "DEBUG a: false\nother\nDEBUG a: true\nDEBUG b: true\nDEBUG a: ";
        assert_eq!(answers(log, "DEBUG a: "), [false, true]);
    }
}
