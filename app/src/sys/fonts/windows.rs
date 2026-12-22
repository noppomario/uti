//! The Windows 11 UI font at the size of its Settings app
//!
//! GDK takes the system message font (Segoe UI 9 pt, 12 px), a size below
//! both GNOME's 11 pt and the 14 px body text of Windows 11. GTK's automatic
//! rendering (grayscale antialiasing, no hinting) replaces the hinted look
//! that `Manual` takes from Windows' GDI settings.

/// Segoe UI Variable (Windows 11; Segoe UI on 10) with Yu Gothic UI for
/// Japanese, at 10.5 pt (14 px at 100 %).
const FONT: &str = "Segoe UI Variable Text,Segoe UI,Yu Gothic UI 10.5";

/// Sets the UI font and text rendering.
pub fn apply(settings: &gtk::Settings) {
    let font = std::env::var("UTI_FONT").unwrap_or_else(|_| FONT.to_string());
    settings.set_gtk_font_name(Some(&font));
    settings.set_gtk_font_rendering(gtk::FontRendering::Automatic);
}
