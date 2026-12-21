//! Desktop file details

use gtk::{gio, prelude::*};

/// `Categories` of the app's desktop file.
pub fn categories(app: &gio::AppInfo) -> Vec<String> {
    app.downcast_ref::<gio_unix::DesktopAppInfo>()
        .and_then(|d| d.categories())
        .map(|c| c.split(';').filter(|c| !c.is_empty()).map(String::from).collect())
        .unwrap_or_default()
}
