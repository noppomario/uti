//! GIO's app list (desktop files)

use gtk::{gio, prelude::*};

/// Installed apps that should appear in launchers. Their icons need no
/// loading, so there is nothing to tell of later.
pub fn load(_icons_loaded: impl FnOnce() + 'static) -> Vec<gio::AppInfo> {
    gio::AppInfo::all().into_iter().filter(|a| a.should_show()).collect()
}

/// Whether the icons of the last [`load`] are there.
pub fn icons_loaded() -> bool {
    true
}

/// Desktop file id: `org.gnome.Nautilus.desktop`.
pub fn id(app: &gio::AppInfo) -> String {
    app.id().map(|i| i.to_string()).unwrap_or_default()
}

/// The app's icon.
pub fn icon(app: &gio::AppInfo) -> Option<gio::Icon> {
    app.icon()
}

/// Starts `app` with `files`.
pub fn launch(
    app: &gio::AppInfo,
    files: &[gio::File],
    context: &gio::AppLaunchContext,
) -> Result<(), gtk::glib::Error> {
    app.launch(files, Some(context))
}

/// `Categories` of the app's desktop file.
pub fn categories(app: &gio::AppInfo) -> Vec<String> {
    app.downcast_ref::<gio_unix::DesktopAppInfo>()
        .and_then(|d| d.categories())
        .map(|c| c.split(';').filter(|c| !c.is_empty()).map(String::from).collect())
        .unwrap_or_default()
}
