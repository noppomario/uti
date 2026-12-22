//! The UI font of Windows 11 at the size of its Settings app
//!
//! GDK takes the system message font (Segoe UI 9 pt, 12 px), a size below
//! both GNOME's 11 pt and the 14 px body text of Windows 11. GTK's automatic
//! rendering (grayscale antialiasing, no hinting) replaces the hinted look
//! that `Manual` takes from Windows' GDI settings.
//!
//! Pango on Windows uses only the first family of a list: Japanese text in a
//! Latin font goes to the system fallback (a different face, size and
//! baseline per run). So the face must cover Japanese itself.

use gtk::prelude::*;

use super::first_installed;

/// Faces in order of preference: Noto Sans JP (shipped with Windows 10 22H2
/// and 11 since the 2025 updates) is darker than Yu Gothic UI (Windows 10+).
const FAMILIES: [&str; 3] = ["Noto Sans JP", "Yu Gothic UI", "Segoe UI"];

/// 14 px at 100 %.
const SIZE: &str = "10.5";

/// Sets the UI font and text rendering.
pub fn apply(settings: &gtk::Settings) {
    let installed: Vec<String> = gtk::Label::new(None)
        .pango_context()
        .list_families()
        .iter()
        .map(|f| f.name().to_string())
        .collect();
    let family = first_installed(&FAMILIES, &installed).unwrap_or(FAMILIES[2]);
    settings.set_gtk_font_name(Some(&format!("{family} {SIZE}")));
    settings.set_gtk_font_rendering(gtk::FontRendering::Automatic);
}
