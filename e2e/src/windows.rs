//! Windows, input and pictures through Win32.

use crate::input::{press, Backend, BTN_LEFT, BTN_RIGHT};
use crate::{env, run, sleep, try_run, wait_for, Desktop, Key, Point, Uti};
use std::fs;
use std::io::Write;
use std::mem::size_of;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::ptr::{null, null_mut};
use windows_sys::core::GUID;
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    BitBlt, ChangeDisplaySettingsW, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC,
    DeleteObject, EnumDisplaySettingsW, GetDC, ReleaseDC, SelectObject, DEVMODEW,
    DISP_CHANGE_SUCCESSFUL, DM_PELSHEIGHT, DM_PELSWIDTH, ENUM_CURRENT_SETTINGS, SRCCOPY,
};
use windows_sys::Win32::Graphics::GdiPlus::{
    GdipCreateBitmapFromHBITMAP, GdipDisposeImage, GdipSaveImageToFile, GdiplusShutdown,
    GdiplusStartup, GdiplusStartupInput,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, MOUSEEVENTF_LEFTDOWN,
    MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEINPUT,
    VK_LBUTTON, VK_RBUTTON,
};
use windows_sys::Win32::UI::Shell::{Shell_NotifyIconGetRect, NOTIFYICONIDENTIFIER};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, FindWindowW, GetMenuItemCount, GetMenuStringW, GetSystemMetrics, GetWindowRect,
    IsWindowVisible, PostMessageW, SendMessageTimeoutW, SendMessageW, SetCursorPos,
    SetProcessDPIAware, SystemParametersInfoW, HWND_BROADCAST, MF_BYPOSITION, MN_GETHMENU,
    SMTO_ABORTIFHUNG, SM_CXSCREEN, SM_CYSCREEN, SPI_GETWORKAREA, WM_APP, WM_COMMAND, WM_LBUTTONUP,
    WM_RBUTTONUP, WM_SETTINGCHANGE,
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

/// Runs uti once more with `args`; its output.
pub fn run_uti(args: &str) -> String {
    run(&env("E2E_UTI"), &args.split_whitespace().collect::<Vec<_>>())
}

/// Sets the size of the screen; that of its part without the taskbar.
pub fn set_screen(width: u32, height: u32) -> String {
    let mut mode = DEVMODEW {
        dmSize: size_of::<DEVMODEW>() as u16,
        ..Default::default()
    };
    let mut area = RECT::default();
    // SAFETY: both outlive the calls, which write what their size tells.
    unsafe {
        SetProcessDPIAware();
        EnumDisplaySettingsW(null(), ENUM_CURRENT_SETTINGS, &mut mode);
        if (mode.dmPelsWidth, mode.dmPelsHeight) != (width, height) {
            (mode.dmPelsWidth, mode.dmPelsHeight) = (width, height);
            mode.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT;
            let answer = ChangeDisplaySettingsW(&mode, 0);
            assert_eq!(answer, DISP_CHANGE_SUCCESSFUL, "no screen of {width}x{height}");
            // The taskbar follows.
            sleep(2000);
        }
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut area).cast(), 0);
    }
    format!("{}x{}", area.right - area.left, area.bottom - area.top)
}

pub fn running(pid: &str) -> bool {
    run("tasklist", &["/nh", "/fi", &format!("PID eq {pid}")]).contains("uti.exe")
}

pub fn kill(pid: &str) {
    run("taskkill", &["/f", "/pid", pid]);
}

pub fn in_path(_: &str) -> bool {
    false
}

/// Changes the setting, and tells the windows.
pub fn set_dark(dark: bool) {
    let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
    let light = if dark { "0" } else { "1" };
    let value = ["/v", "AppsUseLightTheme", "/t", "REG_DWORD", "/d", light, "/f"];
    run("reg", &[&["add", key], &value[..]].concat());
    let name = wide("ImmersiveColorSet");
    // SAFETY: `name` ends with 0 and outlives the call, which waits for the answers.
    unsafe {
        let flags = SMTO_ABORTIFHUNG;
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            0,
            name.as_ptr() as isize,
            flags,
            500,
            null_mut(),
        )
    };
}

/// What starts uti with the session.
pub fn autostart(_: &Path) -> Option<String> {
    let package = env("E2E_PACKAGE");
    if !package.is_empty() {
        // Where Windows notes that the startup task `uti` is on.
        let key = format!(
            r"HKCU\Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\SystemAppData\{package}\uti"
        );
        let state = try_run("reg", &["query", &key, "/v", "State"]).ok()?;
        let manifest = include_str!("../../packaging/msix/AppxManifest.xml");
        let args = manifest.split_once("uap10:Parameters=\"")?.1.split('"').next()?;
        return state.trim_end().ends_with("0x2").then(|| format!("uti {args}"));
    }
    let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    try_run("reg", &["query", key, "/v", "uti"]).ok()
}

/// Sets the clipboard, by a program without a window.
pub fn copy(_: Desktop, text: &str) {
    let mut clip = Command::new("clip").stdin(Stdio::piped()).spawn().expect("clip");
    clip.stdin
        .take()
        .expect("its input")
        .write_all(text.as_bytes())
        .expect("a text");
    assert!(clip.wait().expect("clip").success(), "clip");
}

/// uti itself does what the daemon does elsewhere.
pub fn restart_daemon(_: &Path) {}

/// Only GNOME has extensions.
pub fn enable_extension(_: bool) {}
pub fn show_tray_icon(_: bool) {}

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

    pub fn are_there(&self) -> bool {
        true
    }

    pub fn signal(&self, _: &str) {}

    pub fn emit(&self, code: u16, down: bool) {
        send(code, down);
    }
}

pub fn backend(_: Desktop, _: Point) -> Box<dyn Backend> {
    // SAFETY: no arguments; before the first window or picture.
    unsafe { SetProcessDPIAware() };
    // A scenario that failed while it dragged still holds the button: the next
    // one would drag whatever the pointer comes over.
    for (button, up) in [(VK_LBUTTON, MOUSEEVENTF_LEFTUP), (VK_RBUTTON, MOUSEEVENTF_RIGHTUP)] {
        // SAFETY: a plain query. Negative means held.
        if unsafe { GetAsyncKeyState(i32::from(button)) } < 0 {
            mouse(up);
        }
    }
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
        (BTN_LEFT, true) => return mouse(MOUSEEVENTF_LEFTDOWN),
        (BTN_LEFT, false) => return mouse(MOUSEEVENTF_LEFTUP),
        (BTN_RIGHT, true) => return mouse(MOUSEEVENTF_RIGHTDOWN),
        (BTN_RIGHT, false) => return mouse(MOUSEEVENTF_RIGHTUP),
        _ => (),
    }
    // Scan codes are evdev's up to 88; the others have the extended flag.
    let (scan, extended) = match code {
        97 => (0x1D, KEYEVENTF_EXTENDEDKEY),
        103 => (0x48, KEYEVENTF_EXTENDEDKEY),
        105 => (0x4B, KEYEVENTF_EXTENDEDKEY),
        106 => (0x4D, KEYEVENTF_EXTENDEDKEY),
        108 => (0x50, KEYEVENTF_EXTENDEDKEY),
        111 => (0x53, KEYEVENTF_EXTENDEDKEY),
        127 => (0x5D, KEYEVENTF_EXTENDEDKEY),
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

/// What uti's icon sends for a click.
const TRAY_MESSAGE: u32 = WM_APP + 3;

/// The icon of uti in the taskbar.
pub struct Tray<'a>(&'a Uti);

impl<'a> Tray<'a> {
    pub fn new(uti: &'a Uti) -> Self {
        Self(uti)
    }

    /// The window that has the icon.
    fn window() -> HWND {
        // SAFETY: the class name ends with 0.
        unsafe { FindWindowW(wide("io.github.noppomario.uti.Desktop").as_ptr(), null()) }
    }

    /// Whether it is there.
    pub fn icon(&self) -> bool {
        let id = NOTIFYICONIDENTIFIER {
            cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32,
            hWnd: Self::window(),
            uID: 1,
            ..Default::default()
        };
        // SAFETY: both structures outlive the call.
        unsafe { Shell_NotifyIconGetRect(&id, &mut RECT::default()) == 0 }
    }

    /// Sends what Explorer does for a button released on the icon.
    fn send(button: u32) {
        // SAFETY: plain numbers.
        unsafe { PostMessageW(Self::window(), TRAY_MESSAGE, 1, button as isize) };
    }

    pub fn click(&self) {
        Self::send(WM_LBUTTONUP);
    }

    pub fn open(&self) {
        Self::send(WM_RBUTTONUP);
        wait_for(|| !Self::shown().is_empty());
        // Until it takes keys.
        sleep(300);
    }

    pub fn close(&self) {
        self.0.input.key(Key::Escape);
        wait_for(|| Self::shown().is_empty());
    }

    /// The labels of the open menu.
    fn shown() -> Vec<String> {
        // SAFETY: the class name ends with 0; Windows answers what is no menu with nothing.
        unsafe {
            let window = FindWindowW(wide("#32768").as_ptr(), null());
            if window.is_null() || IsWindowVisible(window) == 0 {
                return vec![];
            }
            let menu = SendMessageW(window, MN_GETHMENU, 0, 0) as _;
            let label = |i| {
                let mut text = [0; 200];
                let length = GetMenuStringW(menu, i, text.as_mut_ptr(), 200, MF_BYPOSITION);
                String::from_utf16_lossy(&text[..length as usize])
            };
            let labels = (0..GetMenuItemCount(menu).max(0) as u32).map(label);
            labels.filter(|l| !l.is_empty()).collect()
        }
    }

    pub fn labels(&self) -> Vec<String> {
        self.open();
        let labels = Self::shown();
        self.close();
        labels
    }

    /// Chooses the entry `label` of the menu.
    pub fn choose(&self, label: &str) {
        self.open();
        let index = Self::shown().iter().position(|l| l == label).expect(label);
        (0..=index).for_each(|_| self.0.input.key(Key::Down));
        self.0.input.key(Key::Enter);
    }
}
