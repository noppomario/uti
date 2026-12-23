//! New files inherit the folder's ACL: private to the user inside the user
//! profile (`%APPDATA%`, a portable copy under Downloads or Documents), as
//! open as the folder elsewhere

use std::fs::File;
use std::io;
use std::path::Path;

/// Creates a new file at `path`.
pub fn create_private(path: &Path) -> io::Result<File> {
    std::fs::OpenOptions::new().write(true).create_new(true).open(path)
}

/// Nothing to do: NTFS renames need no directory sync, and directories
/// cannot be opened as files.
pub fn sync_dir(_dir: &Path) -> io::Result<()> {
    Ok(())
}
