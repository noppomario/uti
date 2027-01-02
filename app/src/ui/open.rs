//! Opening files and links from a window, which says if that fails

use std::path::Path;

use adw::prelude::*;
use gtk::gio;

use crate::sys::open::spawn;
use crate::ui::notice;

const RELEASES_URL: &str = "https://github.com/noppomario/uti/releases";

/// Opens the Updates page of GNOME Software, which installs uti updates from
/// the COPR repository; falls back to the GitHub Releases page without it.
pub fn open_software_updates(parent: &adw::ApplicationWindow) {
    if !spawn("gnome-software", &["--mode=updates".to_string()], None) {
        open_uri(parent, RELEASES_URL);
    }
}

/// Opens `uri` in the default handler.
///
/// The parent is passed only while it is mapped: exporting a hidden surface
/// (xdg-foreign, used for the portal) is a Wayland protocol error that makes
/// Mutter disconnect the app.
pub fn open_uri(parent: &adw::ApplicationWindow, uri: &'static str) {
    if crate::sys::dry_open(uri) {
        return;
    }
    let window = parent.clone();
    let parent = parent.is_mapped().then_some(parent);
    gtk::UriLauncher::new(uri).launch(parent, None::<&gio::Cancellable>, move |r| {
        if let Err(e) = r {
            notice::not_opened(&window, uri, &e);
        }
    });
}

/// Opens the file at `path` in its default app.
pub fn open_path(window: &adw::ApplicationWindow, path: &Path) {
    let file = gio::File::for_path(path);
    let shown = path.display().to_string();
    if crate::sys::dry_open(&shown) {
        return;
    }
    let w = window.clone();
    gtk::FileLauncher::new(Some(&file)).launch(Some(window), None::<&gio::Cancellable>, move |r| {
        if let Err(e) = r {
            notice::not_opened(&w, &shown, &e);
        }
    });
}
