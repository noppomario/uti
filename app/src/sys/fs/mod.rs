//! Crash-safe file writes, and reads that do not mistake a busy file for none

use std::io::{self, Write};
use std::path::{Path, PathBuf};

#[cfg(unix)]
mod linux;
#[cfg(unix)]
use linux::{create_private, sync_dir, when_free};
#[cfg(windows)]
mod windows;
#[cfg(all(test, windows))]
pub use windows::hold;
#[cfg(windows)]
use windows::{create_private, sync_dir, when_free};

/// Reads the text of `path` without a byte order mark, on Windows also if
/// another program (a virus scanner, a backup) has it open for a moment.
///
/// # Errors
///
/// Returns an error if the file does not exist or cannot be read.
pub fn read_to_string(path: &Path) -> io::Result<String> {
    let mut text = when_free(|| std::fs::read_to_string(path))?;
    if text.starts_with('\u{feff}') {
        text.remove(0);
    }
    Ok(text)
}

/// As [`read_to_string`], `None` if there is no file.
///
/// # Errors
///
/// Returns an error if there is one that cannot be read.
pub fn read_if_there(path: &Path) -> io::Result<Option<String>> {
    match read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// The text of a file of the user, `None` if there is none. One that cannot
/// be read (another encoding) is kept as [`keep_broken`] does.
pub fn read_or_keep(path: &Path) -> Option<String> {
    read_if_there(path).unwrap_or_else(|e| {
        eprintln!("Failed to read {}: {e}", path.display());
        keep_broken(path);
        None
    })
}

/// Whether [`read_or_keep`] and `serde_json` would read a `T` from `path`: also
/// if there is no file, but not one with an error in it.
pub fn holds<T: serde::de::DeserializeOwned>(path: &Path) -> bool {
    read_if_there(path)
        .is_ok_and(|text| text.is_none_or(|text| serde_json::from_str::<T>(&text).is_ok()))
}

/// The file that the symbolic link `path` leads to, also if it is not there.
fn link_target(path: &Path) -> io::Result<PathBuf> {
    match std::fs::canonicalize(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound && path.is_symlink() => {
            let next = std::fs::read_link(path)?;
            link_target(&path.parent().unwrap_or(Path::new("")).join(next))
        },
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(path.to_owned()),
        target => target,
    }
}

/// Writes `contents` to `path` atomically, readable by the user only
/// (mode 0600 on Linux).
///
/// Writes to a temporary file in the same directory, syncs it, then renames
/// it over `path`, so readers see either the old or the new file, never a
/// partial one. Parent directories are created as needed. A symbolic link
/// stays one: the file it leads to is replaced.
///
/// # Errors
///
/// Returns an error if the directory cannot be created or any write, sync or
/// rename fails. On error the existing file at `path` is left untouched.
pub fn write_atomic(path: &Path, contents: &[u8]) -> io::Result<()> {
    let target = if path.is_symlink() {
        link_target(path)?
    } else {
        path.to_owned()
    };
    let path = target.as_path();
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
        when_free(|| std::fs::rename(&tmp, path))?;
        sync_dir(dir)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// Copies `path`, which cannot be read as what it should hold, to
/// `<name>.broken`: the next save replaces the file itself.
pub fn keep_broken(path: &Path) {
    let mut kept = path.as_os_str().to_owned();
    kept.push(".broken");
    match std::fs::copy(path, &kept) {
        Ok(_) => eprintln!("Kept as {}", Path::new(&kept).display()),
        Err(e) => eprintln!("Failed to keep {}: {e}", path.display()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn a_file_holds_what_can_be_read_from_it() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("numbers.json");
        assert!(holds::<Vec<u8>>(&path), "no file is no error");
        for (text, valid) in [(&b"[1, 2]"[..], true), (b"[1, 2,]", false), (b"\xff", false)] {
            std::fs::write(&path, text).unwrap();
            assert_eq!(holds::<Vec<u8>>(&path), valid, "{text:?}");
        }
    }

    #[test]
    fn keep_broken_copies_beside_the_file() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("snippets.json");
        std::fs::write(&path, "{ oops").unwrap();
        keep_broken(&path);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ oops");
        let kept = dir.path().join("snippets.json.broken");
        assert_eq!(std::fs::read_to_string(kept).unwrap(), "{ oops");
    }

    #[test]
    fn a_byte_order_mark_is_not_part_of_the_text() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("snippets.json");
        std::fs::write(&path, "\u{feff}{}").unwrap();
        assert_eq!(read_or_keep(&path).as_deref(), Some("{}"));
    }

    #[test]
    fn a_file_in_another_encoding_is_kept() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("snippets.json");
        let kept = dir.path().join("snippets.json.broken");
        assert_eq!(read_or_keep(&path), None);
        assert!(!kept.exists(), "no file is not a broken one");
        std::fs::write(&path, b"{\0}\0\xff").unwrap();
        assert_eq!(read_or_keep(&path), None);
        assert_eq!(std::fs::read(kept).unwrap(), b"{\0}\0\xff");
    }

    #[cfg(unix)]
    #[test]
    fn a_link_to_the_file_stays_one() {
        let dir = TempDir::new().unwrap();
        let (real, link) = (dir.path().join("dotfiles.json"), dir.path().join("config.json"));
        std::fs::write(&real, "old").unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        write_atomic(&link, b"new").unwrap();
        assert!(link.is_symlink());
        assert_eq!(std::fs::read_to_string(&real).unwrap(), "new");
        // Nor does a missing file, or folder, at its end lose what is saved.
        let gone = dir.path().join("gone/dotfiles.json");
        let (first, second) = (dir.path().join("first.json"), dir.path().join("second.json"));
        std::os::unix::fs::symlink("gone/dotfiles.json", &second).unwrap();
        std::os::unix::fs::symlink(&second, &first).unwrap();
        write_atomic(&first, b"new").unwrap();
        assert!(first.is_symlink() && second.is_symlink());
        assert_eq!(std::fs::read_to_string(&gone).unwrap(), "new");
    }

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
