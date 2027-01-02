//! Starting programs

use gtk::gio;

use crate::sys::debug_keys;

/// Starts `command args.. [extra]` without a shell; `false` if it could not
/// start. GSubprocess reaps the child, so no zombies are left behind.
pub fn spawn(command: &str, args: &[String], extra: Option<&str>) -> bool {
    let mut argv: Vec<&std::ffi::OsStr> = vec![command.as_ref()];
    argv.extend(args.iter().map(std::ffi::OsStr::new));
    argv.extend(extra.map(std::ffi::OsStr::new));
    if debug_keys() {
        eprintln!("DEBUG spawn {argv:?}");
    }
    let launcher = gio::SubprocessLauncher::new(gio::SubprocessFlags::NONE);
    if dev_sandbox() {
        for var in SANDBOX_VARS {
            launcher.unsetenv(var);
        }
    }
    match launcher.spawn(&argv) {
        Ok(_) => true,
        Err(e) => {
            eprintln!("Failed to start {command}: {e}");
            false
        },
    }
}

/// XDG variables `app/run-dev.sh` points at its sandbox.
pub const SANDBOX_VARS: [&str; 2] = ["XDG_CONFIG_HOME", "XDG_DATA_HOME"];

/// Whether the app runs from `app/run-dev.sh`; launched apps then get the
/// session's XDG directories back instead of the sandbox.
pub fn dev_sandbox() -> bool {
    std::env::var_os("UTI_DEV_SANDBOX").is_some()
}
