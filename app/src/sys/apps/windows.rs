//! Registered apps carry no desktop file

use gtk::gio;

/// None: Windows apps have no categories.
pub fn categories(_app: &gio::AppInfo) -> Vec<String> {
    Vec::new()
}
