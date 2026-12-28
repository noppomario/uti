//! OS services: each module picks `linux.rs` or `windows.rs` at compile time,
//! so `#[cfg]` stays at file level

pub mod apps;
pub mod autostart;
pub mod fonts;
pub mod fs;
pub mod icons;
pub mod paths;
pub mod power;
pub mod recent;
pub mod setup;
pub mod update;

/// With `UTI_DRY_OPEN` (end-to-end checks), logs that `target` (a file or
/// link) would be opened. Never without it: names of files are private.
/// A link `uti-e2e:..` is opened all the same: the checks have an app for it.
///
/// # Returns
///
/// `true` if logging is all to do.
pub fn dry_open(target: &str) -> bool {
    let dry = std::env::var_os("UTI_DRY_OPEN").is_some() && !target.starts_with("uti-e2e:");
    if dry {
        eprintln!("open: {target}");
    }
    dry
}

/// `text` as a NUL-terminated UTF-16 string for Win32 calls.
#[cfg(windows)]
pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}
