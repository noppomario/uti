//! Windows, input and pictures through Win32.

use crate::{env, press, sleep, try_run, Backend, Desktop, Key, Point, Uti};
use std::fs;
use std::mem::size_of;
use std::path::Path;
use std::process::{Child, Command};
use std::ptr::{null, null_mut};
use windows_sys::core::GUID;
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, ReleaseDC,
    SelectObject, SRCCOPY,
};
use windows_sys::Win32::Graphics::GdiPlus::{
    GdipCreateBitmapFromHBITMAP, GdipDisposeImage, GdipSaveImageToFile, GdiplusShutdown,
    GdiplusStartup, GdiplusStartupInput,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
    KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
    MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEINPUT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, FindWindowW, GetSystemMetrics, GetWindowRect, IsWindowVisible, PostMessageW,
    SetCursorPos, SetProcessDPIAware, SM_CXSCREEN, SM_CYSCREEN, WM_COMMAND,
};

/// GDI+'s encoder of PNG files.
const PNG: GUID = GUID::from_u128(0x557cf406_1a04_11d3_9a73_0000f81ef32e);
/// What the taskbar does for Win+M and Win+Shift+M.
const MINIMIZE_ALL: usize = 419;
const RESTORE_ALL: usize = 416;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Leaves an action for uti (`UTI_DEBUG_COMMANDS`), once it has taken the last one.
pub fn try_action(name: &str, param: &str) -> Option<()> {
    let path = env("E2E_COMMANDS");
    crate::poll(crate::PATIENCE, || !Path::new(&path).exists()).then_some(())?;
    let line = if param.is_empty() {
        name.into()
    } else {
        format!("{name}\t{param}")
    };
    // The reader of the last one, or a virus scanner, may have it open.
    let leave = || {
        fs::write(format!("{path}.new"), &line)?;
        fs::rename(format!("{path}.new"), &path)
    };
    crate::poll(crate::PATIENCE, || leave().is_ok()).then_some(())
}

pub fn action(name: &str, param: &str) {
    try_action(name, param).unwrap_or_else(|| panic!("uti takes the action {name}"));
}

pub fn window_origin(uti: &Uti) -> Option<Point> {
    let title = wide("uti");
    let mut window: HWND = null_mut();
    let mut rect = RECT::default();
    // SAFETY: the title ends with 0 and `rect` outlives the call.
    unsafe {
        loop {
            window = FindWindowExW(null_mut(), window, null(), title.as_ptr());
            if window.is_null() {
                return None;
            }
            if IsWindowVisible(window) != 0 {
                break;
            }
        }
        GetWindowRect(window, &mut rect);
    }
    let [dx, dy] = uti.state().offset;
    Some([(f64::from(rect.left) + dx).round(), (f64::from(rect.top) + dy).round()])
}

/// Not told here.
pub fn switcher(_: Desktop) -> Option<Vec<String>> {
    None
}

/// No service works for uti here.
pub fn stranger_can(_: Desktop) -> Vec<&'static str> {
    vec![]
}

pub fn screenshot(_: Desktop, path: &Path) -> Result<(), String> {
    let path = wide(path.to_str().expect("a path in UTF-8"));
    let startup = GdiplusStartupInput {
        GdiplusVersion: 1,
        ..Default::default()
    };
    // SAFETY: every handle is one that the call before it returned, and is
    // released once.
    let status = unsafe {
        let (width, height) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        let screen = GetDC(null_mut());
        let copy = CreateCompatibleDC(screen);
        let bitmap = CreateCompatibleBitmap(screen, width, height);
        let before = SelectObject(copy, bitmap);
        BitBlt(copy, 0, 0, width, height, screen, 0, 0, SRCCOPY);
        SelectObject(copy, before);
        let mut token = 0;
        GdiplusStartup(&mut token, &startup, null_mut());
        let mut image = null_mut();
        GdipCreateBitmapFromHBITMAP(bitmap, null_mut(), &mut image);
        let status = GdipSaveImageToFile(image.cast(), path.as_ptr(), &PNG, null());
        GdipDisposeImage(image.cast());
        GdiplusShutdown(token);
        DeleteObject(bitmap);
        DeleteDC(copy);
        ReleaseDC(null_mut(), screen);
        status
    };
    (status == 0).then_some(()).ok_or_else(|| format!("GDI+ status {status}"))
}

/// The command for `<name>.ps1` of tools/e2e.
pub fn script(name: &str) -> Command {
    let mut command = Command::new("powershell.exe");
    let file = format!("{}/{name}.ps1", env("E2E_SCRIPTS"));
    command.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", &file]);
    command
}

pub fn stop(child: &mut Child) {
    if let Err(e) = try_run("taskkill", &["/f", "/t", "/pid", &child.id().to_string()]) {
        eprintln!("{e}");
        let _ = child.kill();
    }
    let _ = child.wait();
}

/// The desktop with every window minimized, until it is dropped.
pub struct Background;

impl Background {
    pub fn show(_: &Uti) -> Self {
        Self::taskbar(MINIMIZE_ALL);
        // Until the windows are down.
        sleep(1000);
        Self
    }

    fn taskbar(command: usize) {
        // SAFETY: the class name ends with 0.
        unsafe {
            PostMessageW(
                FindWindowW(wide("Shell_TrayWnd").as_ptr(), null()),
                WM_COMMAND,
                command,
                0,
            )
        };
    }
}

impl Drop for Background {
    fn drop(&mut self) {
        Self::taskbar(RESTORE_ALL);
    }
}

/// uti's own hooks see the input of the desktop.
pub struct Devices;

impl Devices {
    pub fn new() -> Self {
        Self
    }

    pub fn signal(&self, _: &str) -> bool {
        false
    }

    pub fn emit(&self, code: u16, down: bool) {
        send(code, down);
    }
}

pub fn backend(_: Desktop, _: Point) -> Box<dyn Backend> {
    // SAFETY: no arguments; before the first window or picture.
    unsafe { SetProcessDPIAware() };
    Box::new(Win32)
}

struct Win32;

impl Backend for Win32 {
    fn motion(&self, _: Point, [x, y]: Point) {
        // SAFETY: plain numbers.
        unsafe { SetCursorPos(x.round() as i32, y.round() as i32) };
        mouse(MOUSEEVENTF_MOVE);
    }

    fn button(&self, code: u16, down: bool) {
        send(code, down);
    }

    fn chord(&self, ctrl: bool, key: Key) {
        press(ctrl, key, send);
    }
}

/// Presses or releases the key or button of an evdev code.
fn send(code: u16, down: bool) {
    match (code, down) {
        (crate::BTN_LEFT, true) => return mouse(MOUSEEVENTF_LEFTDOWN),
        (crate::BTN_LEFT, false) => return mouse(MOUSEEVENTF_LEFTUP),
        (crate::BTN_RIGHT, true) => return mouse(MOUSEEVENTF_RIGHTDOWN),
        (crate::BTN_RIGHT, false) => return mouse(MOUSEEVENTF_RIGHTUP),
        _ => (),
    }
    // Scan codes are evdev's up to 88; the arrows have the extended flag.
    let (scan, extended) = match code {
        103 => (0x48, KEYEVENTF_EXTENDEDKEY),
        105 => (0x4B, KEYEVENTF_EXTENDEDKEY),
        106 => (0x4D, KEYEVENTF_EXTENDEDKEY),
        108 => (0x50, KEYEVENTF_EXTENDEDKEY),
        code => (code, 0),
    };
    let up = if down { 0 } else { KEYEVENTF_KEYUP };
    let ki = KEYBDINPUT {
        wScan: scan,
        dwFlags: KEYEVENTF_SCANCODE | extended | up,
        ..Default::default()
    };
    input(INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki },
    });
}

fn mouse(flags: u32) {
    let mi = MOUSEINPUT {
        dwFlags: flags,
        ..Default::default()
    };
    input(INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 { mi },
    });
}

fn input(input: INPUT) {
    // SAFETY: one INPUT of the size given.
    let sent = unsafe { SendInput(1, &input, size_of::<INPUT>() as i32) };
    assert_eq!(sent, 1, "SendInput: {}", std::io::Error::last_os_error());
}
