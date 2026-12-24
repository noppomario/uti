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
    for _ in 0..100 {
        match access() {
            Err(e) if is_busy(&e) => std::thread::sleep(Duration::from_millis(10)),
            result => return result,
        }
    }
    access()
}

/// Replacing an open file is denied, reading one is a sharing violation.
fn is_busy(error: &io::Error) -> bool {
    error.raw_os_error().is_some_and(|code| {
        [ERROR_SHARING_VIOLATION, ERROR_LOCK_VIOLATION, ERROR_ACCESS_DENIED]
            .contains(&code.cast_unsigned())
    })
}

#[cfg(test)]
mod tests {
    use std::os::windows::fs::OpenOptionsExt;
    use std::path::Path;
    use std::thread::JoinHandle;
    use std::time::Duration;

    use tempfile::TempDir;

    use crate::sys::fs::{read_to_string, write_atomic};

    /// Has `path` open for a while, for itself alone.
    fn hold(path: &Path) -> JoinHandle<()> {
        let file = std::fs::OpenOptions::new().read(true).share_mode(0).open(path).unwrap();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            drop(file);
        })
    }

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
