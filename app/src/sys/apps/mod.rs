//! Installed apps: GIO's list on Linux, the Start menu's on Windows

#[cfg(unix)]
mod linux;
#[cfg(unix)]
pub use linux::{categories, icon, icons_loaded, id, launch, load};
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{categories, icon, icons_loaded, id, launch, load};

/// Whether a Start menu entry is an app, not a document or uninstaller it
/// links to. `parsing` is its parsing name (an AppUserModelID or a path).
#[cfg_attr(not(windows), allow(dead_code))]
fn is_app(name: &str, parsing: &str) -> bool {
    const DOCUMENTS: [&str; 11] =
        ["url", "txt", "chm", "htm", "html", "pdf", "rtf", "ini", "log", "md", "website"];
    // The end of an AppUserModelID (`Vendor.Log`) is no extension.
    let file = parsing.rsplit_once('\\').map(|(_, file)| file);
    let extension = file.and_then(|f| f.rsplit_once('.')).map(|(_, e)| e.to_ascii_lowercase());
    let document = extension.is_some_and(|e| DOCUMENTS.contains(&e.as_str()));
    // As a word: "Revo Uninstaller" is an app.
    let uninstalls = name.split_whitespace().any(|w| w.eq_ignore_ascii_case("uninstall"));
    !document && !uninstalls && !name.contains("アンインストール")
}

use gtk::prelude::*;
use gtk::{gio, glib};

use crate::launcher::apps::AppMeta;

/// Each app's command line without `%` field codes.
pub fn app_argv(apps: &[gio::AppInfo]) -> Vec<Vec<String>> {
    apps.iter()
        .map(|a| {
            a.commandline()
                .and_then(|c| glib::shell_parse_argv(c).ok())
                .unwrap_or_default()
                .into_iter()
                .map(|s| s.to_string_lossy().into_owned())
                .filter(|s| !s.starts_with('%'))
                .collect()
        })
        .collect()
}

/// Launcher metadata of each app; `argv` from [`app_argv`].
pub fn app_meta(apps: &[gio::AppInfo], argv: &[Vec<String>]) -> Vec<AppMeta> {
    apps.iter()
        .zip(argv)
        .map(|(a, argv)| AppMeta {
            id: crate::sys::apps::id(a),
            name: a.name().to_string(),
            description: a.description().map(|d| d.to_string()).unwrap_or_default(),
            exec: argv.first().cloned(),
            categories: crate::sys::apps::categories(a),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_app_keeps_packaged_and_desktop_apps() {
        assert!(is_app("Calculator", "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"));
        assert!(is_app(
            "Notepad++",
            "{6D809377-6AF0-444B-8957-A3773F02200E}\\Notepad++\\notepad++.exe"
        ));
        assert!(is_app("Revo Uninstaller", "{GUID}\\VS Revo Group\\RevoUnin.exe"));
        assert!(is_app("Word", "Microsoft.Office.WINWORD.EXE.15"));
        assert!(is_app("Log Viewer", "Vendor.Log"));
    }

    #[test]
    fn is_app_skips_documents_and_uninstallers() {
        assert!(!is_app("Website", "{7C5A40EF-A0FB-4BFC-874A-C0F2E0B9FA8E}\\App\\site.url"));
        assert!(!is_app("Read me", "C:\\App\\README.txt"));
        assert!(!is_app("Uninstall App", "{GUID}\\App\\unins000.exe"));
        assert!(!is_app("Appをアンインストール", "{GUID}\\App\\unins000.exe"));
    }
}
