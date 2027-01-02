//! Folders and GNOME Settings panels to offer, and what is in a folder

use adw::prelude::*;
use gtk::{gio, glib};

use crate::launcher::palette::{Places, SettingsPanel};
use crate::launcher::places::{self, DirItem, UserDir};
use crate::sys::apps::app_argv;

/// GNOME Settings panels for the palette (hidden desktop files).
pub fn load_panels() -> Vec<SettingsPanel> {
    let all = gio::AppInfo::all();
    all.iter()
        .zip(app_argv(&all))
        .filter_map(|(a, argv)| {
            let icon = a.icon().and_then(|i| IconExt::to_string(&i));
            SettingsPanel::from_desktop(&a.id()?, &a.name(), icon.as_deref(), &argv)
        })
        .collect()
}

/// Home, XDG user directories and GTK bookmarks.
pub fn load_places() -> Places {
    use glib::UserDirectory as U;
    let home = glib::home_dir().to_string_lossy().into_owned();
    let dirs: Vec<(UserDir, Option<String>)> = [
        (UserDir::Desktop, U::Desktop),
        (UserDir::Documents, U::Documents),
        (UserDir::Downloads, U::Downloads),
        (UserDir::Music, U::Music),
        (UserDir::Pictures, U::Pictures),
        (UserDir::Videos, U::Videos),
        (UserDir::Public, U::PublicShare),
        (UserDir::Templates, U::Templates),
    ]
    .into_iter()
    .map(|(d, u)| (d, glib::user_special_dir(u).map(|p| p.to_string_lossy().into_owned())))
    .collect();
    let bookmarks = std::fs::read_to_string(glib::user_config_dir().join("gtk-3.0/bookmarks"))
        .map(|t| places::bookmarks(&t))
        .unwrap_or_default();
    Places {
        user: places::user_dirs(&dirs, &home),
        home,
        bookmarks,
    }
}

/// A file by path or URI.
pub fn gfile(path: &str) -> gio::File {
    if places::is_uri(path) {
        gio::File::for_uri(path)
    } else {
        gio::File::for_path(path)
    }
}

/// The entries of folder `dir` (path or URI); empty when unreadable.
pub fn read_dir(dir: &str) -> Vec<DirItem> {
    let file = gfile(dir);
    let attrs = "standard::name,standard::display-name,standard::type";
    let Ok(children) =
        file.enumerate_children(attrs, gio::FileQueryInfoFlags::NONE, None::<&gio::Cancellable>)
    else {
        return Vec::new();
    };
    children
        .filter_map(Result::ok)
        .map(|info| {
            let child = file.child(info.name());
            DirItem {
                name: info.display_name().to_string(),
                path: child
                    .path()
                    .map_or_else(|| child.uri().to_string(), |p| p.to_string_lossy().into_owned()),
                dir: info.file_type() == gio::FileType::Directory,
            }
        })
        .collect()
}
