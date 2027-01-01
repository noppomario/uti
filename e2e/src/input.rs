//! The pointer, the keyboard, and what uti watches for its triggers.

use crate::{keys, os, sleep, Desktop, Key, Point};
use std::cell::Cell;

pub const BTN_LEFT: u16 = 0x110;
pub const BTN_RIGHT: u16 = 0x111;

/// The pointer and the keyboard.
pub struct Input {
    backend: Box<dyn Backend>,
    at: Cell<Point>,
}

/// How a desktop takes input.
pub trait Backend {
    fn motion(&self, from: Point, to: Point);
    fn button(&self, code: u16, down: bool);
    fn chord(&self, ctrl: bool, key: Key);
    /// Puts a finger on the screen, or takes it away; `false` if no program can.
    fn touch(&self, _: Option<Point>) -> bool {
        false
    }
}

/// Presses the keys of `key` one after the other and releases them.
pub fn press(ctrl: bool, key: Key, send: impl Fn(u16, bool)) {
    let mut codes = key.codes();
    if ctrl {
        codes.insert(0, keys::LEFT_CTRL);
    }
    codes.iter().for_each(|&code| send(code, true));
    codes.iter().rev().for_each(|&code| send(code, false));
}

impl Input {
    pub(crate) fn new(desktop: Desktop, screen: Point) -> Self {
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

    /// Where the pointer is.
    pub fn at(&self) -> Point {
        self.at.get()
    }

    /// Jumps to a place in one motion.
    pub fn move_to(&self, to: Point) {
        self.motion(to);
    }

    /// Moves a pixel away and back.
    pub fn nudge(&self) {
        let at = self.at();
        self.motion([at[0] + 1.0, at[1]]);
        // Windows makes one motion of two at once: none, as they end here.
        sleep(10);
        self.motion(at);
    }

    /// Moves to a place in a straight line.
    pub fn glide(&self, to: Point) {
        self.line(to, 10);
    }

    /// Moves to a place sideways first and then up or down: into an open folder
    /// not across other rows, which close it if they are told of first.
    pub fn glide_around(&self, to: Point) {
        self.line([to[0], self.at.get()[1]], 5);
        self.line(to, 5);
    }

    fn line(&self, to: Point, steps: u32) {
        let from = self.at.get();
        for step in 1..=steps {
            let part = f64::from(step) / f64::from(steps);
            self.motion([0, 1].map(|i| from[i] + (to[i] - from[i]) * part));
            sleep(10);
        }
    }

    pub fn click(&self) {
        self.button(true);
        self.button(false);
    }

    /// Presses or releases the left button.
    pub fn button(&self, down: bool) {
        self.backend.button(BTN_LEFT, down);
    }

    pub fn right_click(&self) {
        self.backend.button(BTN_RIGHT, true);
        self.backend.button(BTN_RIGHT, false);
    }

    /// Holds a finger on `at` for `ms`; `false` if no program can here.
    pub fn touch(&self, at: Point, ms: u64) -> bool {
        let can = self.backend.touch(Some(at));
        if can {
            sleep(ms);
            self.backend.touch(None);
        }
        can
    }

    /// Presses a key, or the one that types a character.
    pub fn key(&self, key: impl Into<Key>) {
        self.backend.chord(false, key.into());
        sleep(10);
    }

    /// Presses a key with Ctrl.
    pub fn ctrl(&self, key: impl Into<Key>) {
        self.backend.chord(true, key.into());
        sleep(10);
    }

    pub fn type_text(&self, text: &str) {
        text.chars().for_each(|ch| self.key(ch));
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
        self.ctrls(keys::LEFT_CTRL, keys::LEFT_CTRL);
    }

    /// Double Ctrl with these two keys.
    pub fn ctrls(&self, first: u16, second: u16) {
        self.send("Triggered", &[(first, true), (first, false), (second, true), (second, false)]);
    }

    /// Left double click where the pointer is.
    pub fn double_click(&self) {
        let tap = [(BTN_LEFT, true), (BTN_LEFT, false)];
        self.send("DoubleClicked", &[tap, tap].concat());
    }

    /// Right click while the left button is held.
    pub fn left_right_click(&self) {
        let right = [(BTN_LEFT, true), (BTN_RIGHT, true), (BTN_RIGHT, false), (BTN_LEFT, false)];
        self.send("LeftRightClicked", &right);
    }

    /// Presses (true) and releases keys and buttons, 50 ms apart.
    fn send(&self, signal: &str, steps: &[(u16, bool)]) {
        if self.are_devices() {
            self.play(&steps.iter().map(|&(code, down)| (code, down, 50)).collect::<Vec<_>>());
        } else {
            self.0.signal(signal);
        }
    }

    /// Whether these are devices, not only signals.
    pub fn are_devices(&self) -> bool {
        self.0.are_there()
    }

    /// Presses (true) and releases keys by their evdev codes, each with the
    /// milliseconds until the next.
    pub fn play(&self, steps: &[(u16, bool, u64)]) {
        for &(code, down, wait) in steps {
            self.0.emit(code, down);
            sleep(wait);
        }
    }
}

impl Default for Triggers {
    fn default() -> Self {
        Self::new()
    }
}
