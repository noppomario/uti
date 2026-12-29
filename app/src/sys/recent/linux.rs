//! `recently-used.xbel`, which GTK apps and file managers share

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use gtk::prelude::*;

use crate::launcher::recent_files::{decode_file_uri, get_recent_files_from_xbel, RecentFile};

/// Recent files of every app, newest first.
pub fn files() -> Vec<RecentFile> {
    get_recent_files_from_xbel(None, None)
}

/// How long to wait for the file system: a server that does not answer would
/// hold uti, maybe for good.
const PATIENCE: Duration = Duration::from_millis(200);

/// The first of `files` that are still there, at most `max`; those of which the
/// file system does not tell in time count as there.
pub fn first_there(files: Vec<RecentFile>, max: usize) -> Vec<RecentFile> {
    /// A check still waits for a server: another one would, too.
    static WAITS: AtomicBool = AtomicBool::new(false);
    if WAITS.swap(true, Ordering::AcqRel) {
        return files.into_iter().take(max).collect();
    }
    let is_there = |path: &str| Path::new(path).exists();
    first_answered(files, max, PATIENCE, is_there, || WAITS.store(false, Ordering::Release))
}

/// Asks `is_there` on a thread of its own, which calls `done` at its end.
fn first_answered(
    files: Vec<RecentFile>,
    max: usize,
    patience: Duration,
    is_there: impl Fn(&str) -> bool + Send + 'static,
    done: impl FnOnce() + Send + 'static,
) -> Vec<RecentFile> {
    let end = Instant::now() + patience;
    let (tx, rx) = std::sync::mpsc::sync_channel(max);
    let paths: Vec<String> = files.iter().map(|f| f.path.clone()).collect();
    std::thread::spawn(move || {
        // Ends once nobody wants to know more.
        let _ = paths.iter().try_for_each(|path| tx.send(is_there(path)));
        done();
    });
    files
        .into_iter()
        .filter(|_| rx.recv_timeout(end.saturating_duration_since(Instant::now())).unwrap_or(true))
        .take(max)
        .collect()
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

    fn files(paths: &[&str]) -> Vec<RecentFile> {
        let file = |path: &&str| RecentFile {
            path: path.to_string(),
            name: String::new(),
            timestamp: String::new(),
        };
        paths.iter().map(file).collect()
    }

    #[test]
    fn deleted_files_leave_their_place_to_others() {
        let there = |path: &str| path != "b";
        let limit = Duration::from_secs(10);
        let found = first_answered(files(&["a", "b", "c", "d"]), 2, limit, there, || ());
        assert_eq!(found, files(&["a", "c"]));
    }

    #[test]
    fn a_server_that_does_not_answer_does_not_hold_uti() {
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        let hangs = move |path: &str| path != "gone" && (path == "a" || rx.recv().is_ok());
        let start = Instant::now();
        let limit = Duration::from_millis(50);
        let found = first_answered(files(&["gone", "a", "server", "b"]), 9, limit, hangs, || ());
        assert_eq!(found, files(&["a", "server", "b"]));
        assert!(start.elapsed() < Duration::from_secs(5));
        drop(tx);
    }
}
