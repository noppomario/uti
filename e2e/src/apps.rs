//! Other apps to use uti with.

use crate::{os, poll, read, sleep, wait_for, write, Point, Uti, PATIENCE};
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;
use std::process::Child;
use std::time::Duration;

/// Another app to copy from and paste into, one maximized text area; ends when
/// it is dropped.
pub struct TextApp {
    app: Child,
    out: PathBuf,
}

impl TextApp {
    /// Starts it, and waits until it covers the screen, with the keyboard.
    pub fn start(uti: &Uti) -> Self {
        let out = uti.work.join("text-app.json");
        let _ = fs::remove_file(&out);
        let app = uti.spawn("text-app", &[out.to_str().expect("a path in UTF-8")]);
        let app = Self { app, out };
        // As long as uti may take: the first PowerShell of a machine is slow.
        let ready = poll(3 * PATIENCE, || app.active());
        assert!(ready, "the text app has the keyboard: {}", app.state());
        // Until GNOME has let it grow to its size.
        sleep(300);
        app
    }

    fn state(&self) -> Value {
        serde_json::from_str(&read(&self.out)).unwrap_or_default()
    }

    /// What its text area has.
    pub fn text(&self) -> String {
        self.state()["text"].as_str().unwrap_or_default().into()
    }

    /// Whether it has the keyboard.
    pub fn active(&self) -> bool {
        self.state()["active"] == true
    }

    /// Replaces what its text area has.
    pub fn put(&self, text: &str) {
        self.ask(json!({ "text": text }));
        wait_for(|| self.text() == text);
    }

    /// Lets it do what the head of `text-app.js` lists.
    pub fn ask(&self, what: Value) {
        let wish = PathBuf::from(format!("{}.do", self.out.display()));
        write(&wish, &what.to_string());
        assert!(wait_for(|| !wish.exists()), "the text app does {what}");
    }

    pub fn fullscreen(&self, on: bool) {
        self.ask(json!({ "fullscreen": on }));
        // Until the desktop has done it.
        sleep(700);
    }
}

impl Drop for TextApp {
    fn drop(&mut self) {
        os::stop(&mut self.app);
    }
}

/// Another app to drag from; ends when it is dropped.
pub struct DragSource {
    app: Child,
    log: PathBuf,
    origin: Point,
}

impl DragSource {
    /// Starts it with `items`, [{label, formats: {mime: text}}], and finds its
    /// window by moving the pointer over the screen.
    pub fn start(uti: &Uti, items: &Value) -> Self {
        let probe = uti.work.join("probe.json");
        let _ = fs::remove_file(&probe);
        let args = [&items.to_string(), probe.to_str().expect("a path in UTF-8")];
        let app = uti.spawn("drag-source", &args);
        let mut origin = None;
        let found = poll(Duration::from_secs(40), || {
            origin = Self::find(uti, &probe);
            origin.is_some()
        });
        assert!(found, "the window to drag from");
        Self {
            app,
            log: uti.work.join("drag-source.log"),
            origin: origin.unwrap_or_default(),
        }
    }

    /// Where its rows start, if they are anywhere now.
    fn find(uti: &Uti, probe: &PathBuf) -> Option<Point> {
        let [width, height] = uti.monitor;
        // They cover 260 x 48 pixels each.
        for y in (60..height as i32).step_by(100) {
            for x in (60..width as i32).step_by(120) {
                uti.input.move_to([x.into(), y.into()]);
                sleep(20);
                if !probe.exists() {
                    continue;
                }
                // A slow first answer is of a place that the pointer has left:
                // back until one is of where it is.
                sleep(200);
                for back in (0..=x).rev().step_by(60) {
                    wait_for(|| fs::remove_file(probe).is_ok() || !probe.exists());
                    let at = [f64::from(back + 1), y.into()];
                    uti.input.move_to(at);
                    if poll(Duration::from_millis(300), || !read(probe).is_empty()) {
                        let [x, y]: Point = serde_json::from_str(&read(probe)).ok()?;
                        return Some([at[0] - x, at[1] - y]);
                    }
                }
            }
        }
        None
    }

    pub fn origin(&self) -> Point {
        self.origin
    }

    /// The middle of row `row`.
    pub fn row(&self, row: u8) -> Point {
        let [x, y] = self.origin;
        [x + 130.0, y + 24.0 + 48.0 * f64::from(row)]
    }

    /// Drags its row `row` to a place, as [`Uti::drag`].
    pub fn drag(&self, uti: &Uti, row: u8, to: Point, during: impl FnOnce()) {
        let begun = || self.log().matches("drag-begin").count();
        let before = begun();
        uti.begin_drag(self.row(row));
        let begins = wait_for(|| {
            // Some desktops begin it only with the next motion.
            uti.input.nudge();
            begun() > before
        });
        assert!(begins, "the drag begins");
        uti.input.glide(to);
        during();
        let ends = || self.log().matches("drag-end").count();
        let ended = ends();
        uti.release();
        wait_for(|| ends() > ended);
        uti.dropped();
    }

    /// What it printed: `drag-begin` and `drag-end delete=<bool>`.
    pub fn log(&self) -> String {
        read(&self.log)
    }
}

impl Drop for DragSource {
    fn drop(&mut self) {
        os::stop(&mut self.app);
    }
}
