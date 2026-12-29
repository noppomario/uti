//! Explorer's Recent folder: a shortcut for each file opened last

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use windows::core::{Interface, HSTRING};
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, WIN32_FIND_DATAW};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, IPersistFile, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED, STGM_READ,
};
use windows::Win32::UI::Shell::{
    FOLDERID_Recent, IShellLinkW, SHGetKnownFolderPath, ShellLink, KF_FLAG_DEFAULT,
};

use crate::launcher::recent_files::RecentFile;

/// Recent files of every app, newest first.
pub fn files() -> Vec<RecentFile> {
    shortcuts()
        .map(|(_, path)| RecentFile {
            name: Path::new(&path)
                .file_name()
                .map_or_else(|| path.clone(), |name| name.to_string_lossy().into_owned()),
            path,
            timestamp: String::new(),
        })
        .collect()
}

/// Removes `path` from the history (deletes its shortcuts), then calls
/// `done`.
pub fn remove(path: &str, done: impl FnOnce() + 'static) -> Result<(), String> {
    for (shortcut, _) in shortcuts().filter(|(_, target)| target == path) {
        std::fs::remove_file(shortcut).map_err(|e| e.to_string())?;
    }
    // Not within the caller, which may hold what `done` needs.
    gtk::glib::idle_add_local_once(done);
    Ok(())
}

/// The shortcuts and what they point to, the one written last first.
fn shortcuts() -> impl Iterator<Item = (PathBuf, String)> {
    let mut found: Vec<(SystemTime, PathBuf)> = folder()
        .and_then(|folder| std::fs::read_dir(folder).ok())
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")))
        .filter_map(|path| Some((path.metadata().ok()?.modified().ok()?, path)))
        .collect();
    found.sort_by(|a, b| b.cmp(a));
    found.into_iter().filter_map(|(_, path)| {
        let target = target(&path)?;
        Some((path, target))
    })
}

/// The Recent folder.
fn folder() -> Option<PathBuf> {
    // SAFETY: COM for the GTK thread (accepted if GTK did it already); the
    // shell allocates the string, which is freed after copying.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let path = SHGetKnownFolderPath(&FOLDERID_Recent, KF_FLAG_DEFAULT, None).ok()?;
        let folder = path.to_string().ok();
        CoTaskMemFree(Some(path.0 as *const _));
        folder.map(PathBuf::from)
    }
}

/// The file `shortcut` points to; `None` for anything else, like a folder or
/// a page of the Settings app.
fn target(shortcut: &Path) -> Option<String> {
    let mut path = [0u16; 1024];
    // As it was when the shortcut was made.
    let mut found = WIN32_FIND_DATAW::default();
    // SAFETY: COM calls on the GTK thread; `path` takes at most its length.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let file: IPersistFile = link.cast().ok()?;
        file.Load(&HSTRING::from(shortcut.to_string_lossy().as_ref()), STGM_READ).ok()?;
        // Without flags: `%USERPROFILE%` and the like are filled in.
        link.GetPath(&mut path, &mut found, 0).ok()?;
    }
    if found.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0 {
        return None;
    }
    let end = path.iter().position(|&u| u == 0)?;
    (end > 0).then(|| String::from_utf16_lossy(&path[..end]))
}
