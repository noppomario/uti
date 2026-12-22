//! The desktop's font and its hinting

/// GTK's automatic font rendering (no hinting, subpixel positioning) makes
/// digit and capital tops look cut off at scale 1: use the desktop's own
/// hinting / antialiasing settings instead.
pub fn apply(settings: &gtk::Settings) {
    settings.set_gtk_font_rendering(gtk::FontRendering::Manual);
}
