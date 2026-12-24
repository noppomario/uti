//! New files inherit the folder's ACL: private to the user inside the user
//! profile (`%APPDATA%`, a portable copy under Downloads or Documents), as
//! open as the folder elsewhere

use std::fs::File;
use std::io;
use std::path::Path;
use std::time::Duration;

use windows_sys::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_LOCK_VIOLATION, ERROR_SHARING_VIOLATION,
};

/// Creates a new file at `path`.
pub fn create_private(path: &Path) -> io::Result<File> {
    std::fs::OpenOptions::new().write(true).create_new(true).open(path)
}

/// Nothing to do: NTFS renames need no directory sync, and directories
/// cannot be opened as files.
pub fn sync_dir(_dir: &Path) -> io::Result<()> {
    Ok(())
}

/// Does `access`, again for up to a second while another program has the
/// file open.
pub fn when_free<T>(access: impl Fn() -> io::Result<T>) -> io::Result<T> {
    for tries in 0.. {
        match access() {
            Err(e) if tries < patience(&e) => std::thread::sleep(Duration::from_millis(10)),
            result => return result,
        }
    }
    unreachable!()
}

/// How often to try again after `error`. Replacing an open file is denied like
/// one without permission, which waiting does not change: fewer times.
fn patience(error: &io::Error) -> u32 {
    match error.raw_os_error().map(i32::cast_unsigned) {
        Some(ERROR_SHARING_VIOLATION | ERROR_LOCK_VIOLATION) => 100,
        Some(ERROR_ACCESS_DENIED) => 20,
        _ => 0,
    }
}

/// Has `path` open for a while, for itself alone.
#[cfg(test)]
pub fn hold(path: &Path) -> std::thread::JoinHandle<()> {
    use std::os::windows::fs::OpenOptionsExt;
    let file = std::fs::OpenOptions::new().read(true).share_mode(0).open(path).unwrap();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        drop(file);
    })
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use crate::sys::fs::{hold, read_to_string, write_atomic};

    #[test]
    fn waits_for_a_file_that_is_in_use() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("history.json");
        std::fs::write(&path, "old").unwrap();

        let holder = hold(&path);
        assert!(std::fs::read_to_string(&path).is_err());
        assert_eq!(read_to_string(&path).unwrap(), "old");
        holder.join().unwrap();

        let holder = hold(&path);
        write_atomic(&path, b"new").unwrap();
        holder.join().unwrap();
        assert_eq!(read_to_string(&path).unwrap(), "new");
    }

    #[test]
    fn a_missing_file_is_missing() {
        let dir = TempDir::new().unwrap();
        let error = read_to_string(&dir.path().join("none")).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
    }
}
