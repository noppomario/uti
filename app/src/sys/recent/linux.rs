//! `recently-used.xbel`, which GTK apps and file managers share

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::{gio, prelude::*};

use crate::launcher::recent_files::{get_recent_files_from_xbel, RecentFile};

/// Recent files of every app, newest first.
pub fn files() -> Vec<RecentFile> {
    get_recent_files_from_xbel(None, None)
}

/// Removes `path` from the history and calls `done` once it is written.
pub fn remove(path: &str, done: impl FnOnce() + 'static) -> Result<(), String> {
    let manager = gtk::RecentManager::default();
    manager
        .remove_item(&gio::File::for_path(path).uri())
        .map_err(|e| e.to_string())?;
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
