//! `recently-used.xbel`, which GTK apps and file managers share

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;

use gtk::prelude::*;

use crate::launcher::recent_files::{decode_file_uri, get_recent_files_from_xbel, RecentFile};

/// Recent files of every app, newest first.
pub fn files() -> Vec<RecentFile> {
    get_recent_files_from_xbel(None, None)
}

/// Whether the file or folder is there. Not asked of a server: one that does
/// not answer would hold uti, maybe for good.
pub fn is_there(path: &str) -> bool {
    let mounts = std::fs::read_to_string("/proc/self/mounts").unwrap_or_default();
    is_remote(path, &mounts) || Path::new(path).exists()
}

/// Whether `path` is below a mount of `mounts` (as in `/proc/self/mounts`)
/// that a server, or a program of the user, may answer for.
fn is_remote(path: &str, mounts: &str) -> bool {
    const REMOTE: [&str; 9] =
        ["nfs", "nfs4", "cifs", "smb3", "smbfs", "9p", "afs", "ceph", "autofs"];
    mounts.lines().any(|mount| {
        let mut fields = mount.split(' ').skip(1);
        let (Some(folder), Some(kind)) = (fields.next(), fields.next()) else {
            return false;
        };
        (REMOTE.contains(&kind) || kind.starts_with("fuse."))
            && Path::new(path).starts_with(folder.replace("\\040", " "))
    })
}

/// Removes `path` from the history and calls `done` once it is written.
pub fn remove(path: &str, done: impl FnOnce() + 'static) -> Result<(), String> {
    let manager = gtk::RecentManager::default();
    // By the URI in the history: programs escape characters differently.
    let uris = manager.items().into_iter().map(|item| item.uri());
    let found: Vec<_> = uris.filter(|uri| decode_file_uri(uri).as_deref() == Some(path)).collect();
    if found.is_empty() {
        return Err("it is not in the history".to_owned());
    }
    for uri in found {
        manager.remove_item(&uri).map_err(|e| e.to_string())?;
    }
    // The manager collects changes for a while, writes them, then says so.
    let done = Cell::new(Some(done));
    let handler = Rc::new(RefCell::new(None));
    let h = handler.clone();
    let id = manager.connect_changed(move |manager| {
        if let Some(done) = done.take() {
            done();
        }
        if let Some(id) = h.take() {
            manager.disconnect(id);
        }
    });
    handler.replace(Some(id));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn servers_are_not_asked() {
        let mounts = "/dev/sda1 / ext4 rw 0 0\n/dev/sdb1 /media/usb fuseblk rw 0 0\n\
            nas:/x /mnt/my\\040nas nfs4 rw 0 0\nme@host: /home/me/host fuse.sshfs rw 0 0\n";
        assert!(is_remote("/mnt/my nas/a.txt", mounts));
        assert!(is_remote("/home/me/host/a.txt", mounts));
        for local in ["/home/me/a.txt", "/home/me/hosts", "/media/usb/a.txt"] {
            assert!(!is_remote(local, mounts), "{local}");
        }
    }
}
