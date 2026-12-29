//! Power actions through Win32 and `shutdown.exe`
//!
//! Unlike GNOME, Windows asks for no confirmation: apps with unsaved work
//! can still hold off a log out, restart or power off.

use std::io;
use std::os::windows::process::CommandExt;

use gtk::{gio, glib};
use windows_sys::Win32::System::Power::SetSuspendState;
use windows_sys::Win32::System::Shutdown::{
    ExitWindowsEx, LockWorkStation, EWX_LOGOFF, SHTDN_REASON_FLAG_PLANNED,
};
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

use crate::launcher::power::PowerAction;

/// Performs `action`, and calls `failed` if that was refused; with `dry_run`
/// only logs it.
pub fn run(action: PowerAction, dry_run: bool, failed: impl FnOnce() + 'static) {
    eprintln!("power: {action:?}");
    if dry_run {
        return;
    }
    glib::spawn_future_local(async move {
        // Suspending returns when the computer wakes up again: uti would seem
        // to hang.
        if let Ok(Err(e)) = gio::spawn_blocking(move || perform(action)).await {
            eprintln!("power: {action:?} failed: {e}");
            failed();
        }
    });
}

fn perform(action: PowerAction) -> io::Result<()> {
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
    if ok {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// Runs `shutdown.exe <mode> /t 0`, which also takes the privilege that
/// `ExitWindowsEx` would need for restart and power off.
fn shutdown(mode: &str) -> io::Result<()> {
    let status = std::process::Command::new("shutdown.exe")
        .args([mode, "/t", "0"])
        .creation_flags(CREATE_NO_WINDOW)
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!("shutdown.exe {mode}: {status}")))
    }
}
