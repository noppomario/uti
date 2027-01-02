//! What the user sees, in GTK: a folder for each window, and what both use

pub mod main_window;
pub mod notice;
pub mod open;
pub mod settings;

use adw::prelude::*;

/// A provider of `css`, which knows whether uti is light or dark.
pub fn stylesheet(css: &str) -> gtk::CssProvider {
    let provider = gtk::CssProvider::new();
    provider.load_from_string(css);
    if let Some(settings) = gtk::Settings::default() {
        // GTK tells only its own stylesheets: without this, `@media (prefers-color-scheme)`
        // in ours is always light.
        settings
            .bind_property("gtk-interface-color-scheme", &provider, "prefers-color-scheme")
            .sync_create()
            .build();
    }
    provider
}
