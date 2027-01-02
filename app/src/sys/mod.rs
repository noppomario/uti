//! OS services: where systems differ, a module picks `linux.rs` or `windows.rs`
//! at compile time, so `#[cfg]` stays at file level

pub mod apps;
pub mod autostart;
pub mod fonts;
pub mod fs;
pub mod icons;
pub mod open;
pub mod paths;
pub mod places;
pub mod power;
pub mod recent;
pub mod setup;
pub mod update;

/// With `UTI_DRY_OPEN` (end-to-end checks), logs that `target` (a file or
/// link) would be opened. Never without it: names of files are private.
/// A link `utitest..` is opened all the same: the checks have an app for
/// `utitest:`, and none for others.
///
/// # Returns
///
/// `true` if logging is all to do.
pub fn dry_open(target: &str) -> bool {
    let dry = std::env::var_os("UTI_DRY_OPEN").is_some() && !target.starts_with("utitest");
    if dry {
        eprintln!("open: {target}");
    }
    dry
}

/// Whether `what`, such as saving the file of that name, has to fail: it is a
/// line of the file that `UTI_DEBUG_FAIL` names (end-to-end checks).
pub fn has_to_fail(what: &str) -> bool {
    std::env::var_os("UTI_DEBUG_FAIL")
        .and_then(|path| std::fs::read_to_string(path).ok())
        .is_some_and(|text| text.lines().any(|line| line == what))
}

/// `text` as a NUL-terminated UTF-16 string for Win32 calls.
#[cfg(windows)]
pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Development aid: `UTI_DEBUG_KEYS` logs keys, messages and window commands.
pub fn debug_keys() -> bool {
    std::env::var_os("UTI_DEBUG_KEYS").is_some()
}
