//! Crash-safe file writes

use std::io::{self, Write};
use std::path::Path;

#[cfg(unix)]
mod linux;
#[cfg(unix)]
use linux::{create_private, sync_dir};
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows::{create_private, sync_dir};

/// Writes `contents` to `path` atomically, readable by the user only
/// (mode 0600 on Linux).
///
/// Writes to a temporary file in the same directory, syncs it, then renames
/// it over `path`, so readers see either the old or the new file, never a
/// partial one. Parent directories are created as needed.
///
/// # Errors
///
/// Returns an error if the directory cannot be created or any write, sync or
/// rename fails. On error the existing file at `path` is left untouched.
pub fn write_atomic(path: &Path, contents: &[u8]) -> io::Result<()> {
    let dir = match path.parent() {
        Some(d) if !d.as_os_str().is_empty() => d,
        _ => Path::new("."),
    };
    std::fs::create_dir_all(dir)?;

    let file_name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no file name"))?;
    let tmp = dir.join(format!(
        ".{}.tmp-{}-{}",
        file_name.to_string_lossy(),
        std::process::id(),
        uuid::Uuid::new_v4().simple()
    ));

    let result = (|| {
        let mut file = create_private(&tmp)?;
        file.write_all(contents)?;
        file.sync_all()?;
        std::fs::rename(&tmp, path)?;
        sync_dir(dir)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn creates_file_and_parent_dirs() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("nested/dir/data.json");

        write_atomic(&path, b"hello").unwrap();

        assert_eq!(std::fs::read(&path).unwrap(), b"hello");
    }

    #[test]
    fn leaves_no_temp_files_behind() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("data.json");

        write_atomic(&path, b"a").unwrap();
        write_atomic(&path, b"b").unwrap();

        let names: Vec<_> =
            std::fs::read_dir(dir.path()).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names, vec!["data.json"]);
    }
}
