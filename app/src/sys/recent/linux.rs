//! `recently-used.xbel`, which GTK apps and file managers share

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::prelude::*;

use crate::launcher::recent_files::{decode_file_uri, get_recent_files_from_xbel, RecentFile};

/// Recent files of every app, newest first.
pub fn files() -> Vec<RecentFile> {
    get_recent_files_from_xbel(None, None)
}

/// Whether the file or folder is there.
pub fn is_there(path: &str) -> bool {
    std::path::Path::new(path).exists()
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
