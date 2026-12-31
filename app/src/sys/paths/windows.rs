//! Portable (next to the exe) or per-user locations
//!
//! The portable zip ships a `data` folder beside `uti.exe`; while it exists,
//! settings and history stay there and nothing is written to the profile.
//! Without it, both live in `%APPDATA%\uti`, or in the folder of the package
//! from the Microsoft Store.

use std::path::{Path, PathBuf};

use crate::sys::msix;

/// Name of the folder next to the exe that makes uti portable.
const PORTABLE_DIR: &str = "data";

/// `<exe folder>\data` if it exists, else the folder of the package, else
/// `%APPDATA%\uti`.
pub fn config_dir() -> PathBuf {
    let exe = std::env::current_exe().ok();
    exe.as_deref()
        .and_then(portable_dir)
        .or_else(msix::data_dir)
        .unwrap_or_else(|| dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("uti"))
}

/// Same as [`config_dir`]: Windows has no separate data location to follow.
pub fn data_dir() -> PathBuf {
    config_dir()
}

/// The portable data folder beside `exe`, if there is one.
fn portable_dir(exe: &Path) -> Option<PathBuf> {
    let dir = exe.parent()?.join(PORTABLE_DIR);
    dir.is_dir().then_some(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_data_folder_beside_the_exe() {
        let dir = tempfile::TempDir::new().unwrap();
        let exe = dir.path().join("uti.exe");
        assert_eq!(portable_dir(&exe), None);
        std::fs::create_dir(dir.path().join("data")).unwrap();
        assert_eq!(portable_dir(&exe), Some(dir.path().join("data")));
    }
}
