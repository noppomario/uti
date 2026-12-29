//! Power actions through Win32 and `shutdown.exe`
//!
//! Unlike GNOME, Windows asks for no confirmation: apps with unsaved work
//! can still hold off a log out, restart or power off.

use std::os::windows::process::CommandExt;

use windows_sys::Win32::System::Power::SetSuspendState;
use windows_sys::Win32::System::Shutdown::{
    ExitWindowsEx, LockWorkStation, EWX_LOGOFF, SHTDN_REASON_FLAG_PLANNED,
};
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

use crate::launcher::power::PowerAction;

/// Performs `action`; with `dry_run` only logs it.
pub fn run(action: PowerAction, dry_run: bool) {
    eprintln!("power: {action:?}");
    if dry_run {
        return;
    }
    // It returns when the computer wakes up again: uti would seem to hang.
    if action == PowerAction::Suspend {
        std::thread::spawn(|| perform(PowerAction::Suspend));
    } else {
        perform(action);
    }
}

fn perform(action: PowerAction) {
    // SAFETY: plain Win32 calls without pointers.
    let ok = unsafe {
        match action {
            PowerAction::Lock => LockWorkStation() != 0,
            PowerAction::Suspend => SetSuspendState(0, 0, 0) != 0,
            PowerAction::LogOut => ExitWindowsEx(EWX_LOGOFF, SHTDN_REASON_FLAG_PLANNED) != 0,
            PowerAction::Restart => return shutdown("/r"),
            PowerAction::PowerOff => return shutdown("/s"),
        }
    };
    if !ok {
        eprintln!("power: {action:?} failed: {}", std::io::Error::last_os_error());
    }
}

/// Runs `shutdown.exe <mode> /t 0`, which also takes the privilege that
/// `ExitWindowsEx` would need for restart and power off.
fn shutdown(mode: &str) {
    let result = std::process::Command::new("shutdown.exe")
        .args([mode, "/t", "0"])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
    if let Err(e) = result {
        eprintln!("power: shutdown.exe {mode} failed: {e}");
    }
}
