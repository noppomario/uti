//! uti's own icons and Adwaita's from one resource file
//!
//! The portable zip carries them as `share\uti\icons.gresource`
//! (built by `packaging/windows/bundle.ps1`) instead of hundreds of small
//! files, which unpack slowly where security software scans each file.

use gtk::gio;

/// Resource path the bundle script stores the icons under.
const RESOURCE_PATH: &str = "/io/github/noppomario/uti/icons";

/// Registers the bundled icons with `display`'s icon theme, if present.
pub fn register(display: &gtk::gdk::Display) {
    let Some(file) = std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join(r"share\uti\icons.gresource")))
        .filter(|f| f.is_file())
    else {
        return;
    };
    match gio::Resource::load(&file) {
        Ok(resource) => {
            gio::resources_register(&resource);
            gtk::IconTheme::for_display(display).add_resource_path(RESOURCE_PATH);
        },
        Err(e) => eprintln!("Icons not loaded from {}: {e}", file.display()),
    }
}
