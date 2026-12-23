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

/// Logs that `target` (a file or link) is about to be opened.
///
/// # Returns
///
/// `true` if logging is all to do (`UTI_DRY_OPEN`, end-to-end checks).
pub fn dry_open(target: &str) -> bool {
    eprintln!("open: {target}");
    std::env::var_os("UTI_DRY_OPEN").is_some()
}

/// `text` as a NUL-terminated UTF-16 string for Win32 calls.
#[cfg(windows)]
pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}
