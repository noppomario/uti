//! What a window tells: toasts at its bottom, and the focus of its questions

use adw::prelude::*;
use gtk::{gio, glib};

/// Says `text` at the bottom of `window`, whose content is a toast overlay,
/// for some seconds.
pub fn tell(window: &adw::ApplicationWindow, text: &str) {
    let Some(overlay) = window.content().and_downcast::<adw::ToastOverlay>() else {
        return;
    };
    // One at a time: the last failure is the one to read.
    overlay.dismiss_all();
    overlay.add_toast(adw::Toast::builder().title(text).use_markup(false).build());
}

/// Ends what [`tell`] and the offer to undo show in `window`.
pub fn tell_nothing(window: &adw::ApplicationWindow) {
    if let Some(overlay) = window.content().and_downcast::<adw::ToastOverlay>() {
        overlay.dismiss_all();
    }
}

/// As [`tell`], that something with `name` failed: text `key`.
pub fn tell_failed(window: &adw::ApplicationWindow, key: &'static str, name: &str) {
    tell(window, &crate::i18n::t(key).replace("{name}", name));
}

/// Says that `name` was not opened, unless the user closed the question which
/// app to use.
pub fn not_opened(window: &adw::ApplicationWindow, name: &str, error: &glib::Error) {
    let closed = error.matches(gtk::DialogError::Dismissed)
        || error.matches(gtk::DialogError::Cancelled)
        || error.matches(gio::IOErrorEnum::Cancelled);
    if !closed {
        eprintln!("Failed to open {name}: {error}");
        tell_failed(window, "main.failed.open", name);
    }
}

/// The content of a window that [`tell`] is for.
pub fn toast_overlay(child: &impl IsA<gtk::Widget>) -> adw::ToastOverlay {
    let overlay = adw::ToastOverlay::new();
    overlay.set_child(Some(child));
    overlay
}

/// The button in `widget` that says `label`.
pub fn button(widget: &gtk::Widget, label: &str) -> Option<gtk::Button> {
    if let Some(button) = widget.downcast_ref::<gtk::Button>() {
        if button.label().as_deref() == Some(label) {
            return Some(button.clone());
        }
    }
    std::iter::successors(widget.first_child(), gtk::Widget::next_sibling)
        .find_map(|child| button(&child, label))
}

/// What [`tell`] shows in `window` (for e2e tests).
pub fn told(window: &adw::ApplicationWindow) -> Option<String> {
    pub fn label(widget: &gtk::Widget) -> Option<String> {
        if let Some(label) = widget.downcast_ref::<gtk::Label>() {
            return Some(label.text().to_string());
        }
        std::iter::successors(widget.first_child(), gtk::Widget::next_sibling)
            .find_map(|child| label(&child))
    }
    let overlay = window.content().and_downcast::<adw::ToastOverlay>()?;
    // Its other child is the page.
    std::iter::successors(overlay.first_child(), gtk::Widget::next_sibling)
        .filter(|child| Some(child) != overlay.child().as_ref())
        .find_map(|toast| label(&toast))
}

/// Gives the button `cancel` of `dialog` the focus when it opens, so that Enter
/// alone loses nothing. GTK 4.24 focuses the last button instead of the first.
pub fn focus_cancel(dialog: &adw::AlertDialog, cancel: &str) {
    let label = cancel.to_owned();
    dialog.connect_map(move |dialog| {
        if let Some(cancel) = button(dialog.upcast_ref(), &label) {
            cancel.grab_focus();
        }
    });
}

/// Gives the focus back to the button `cancel` of the open `dialog`, if what is
/// behind it got the focus.
pub fn keep_focus(dialog: &adw::AlertDialog, cancel: &str) {
    let inside = |root: gtk::Root| root.focus().is_some_and(|w| w.is_ancestor(dialog));
    if dialog.is_mapped() && !dialog.root().is_some_and(inside) {
        if let Some(cancel) = button(dialog.upcast_ref(), cancel) {
            cancel.grab_focus();
        }
    }
}
