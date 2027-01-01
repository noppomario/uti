//! uti's own icons, which its package puts in the folders of the system

/// Lets a debug build, which has no package, find them in the sources.
pub fn register(display: &gtk::gdk::Display) {
    if cfg!(debug_assertions) {
        gtk::IconTheme::for_display(display)
            .add_search_path(concat!(env!("CARGO_MANIFEST_DIR"), "/packaging/icons"));
    }
}
