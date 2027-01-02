//! Keys: which GTK key means what, and the hints under the lists

use adw::prelude::*;
use gtk::gdk;

use crate::app::App;
use crate::i18n::t;
use crate::state::list::Key;
use crate::state::window::WindowCommand;
use crate::sys::debug_keys;

/// Key hints under the list, the same on every tab: that rows have a menu, and
/// where the other keys are listed.
pub struct KeyHints {
    pub bar: gtk::Box,
    /// The first one to go in a narrow popup: the rows show their numbers, too.
    pub number: gtk::Label,
    pub menu: gtk::Label,
    /// What Ctrl+? shows, the next to go.
    pub list: gtk::Label,
    pub key: gtk::Label,
}

impl KeyHints {
    pub fn new() -> Self {
        let hint = || gtk::Label::builder().use_markup(true).build();
        let (number, menu, key, list) = (hint(), hint(), hint(), hint());
        // Should it still not fit: never wider than the popup.
        menu.set_ellipsize(gtk::pango::EllipsizeMode::End);
        let keys = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        keys.append(&key);
        keys.append(&list);
        let keys = gtk::Button::builder()
            .child(&keys)
            .action_name("app.shortcuts")
            .css_classes(["flat"])
            .focusable(false)
            .hexpand(true)
            .halign(gtk::Align::End)
            .build();
        let bar = gtk::Box::builder().css_classes(["dim-label", "caption", "uti-footer"]).build();
        bar.append(&number);
        bar.append(&menu);
        bar.append(&keys);
        let hints = Self {
            bar,
            number,
            menu,
            list,
            key,
        };
        hints.translate();
        hints
    }

    /// Sets the texts in the current language.
    pub fn translate(&self) {
        self.number.set_markup(t("main.hints.number"));
        self.menu.set_markup(t("main.hints.menu"));
        self.key.set_markup("<b>Ctrl+?</b>");
        self.list.set_markup(t("main.hints.keys"));
    }

    /// The hints that are shown in full and where in `root`, for e2e tests.
    pub fn debug_state(&self, root: &impl IsA<gtk::Widget>) -> serde_json::Value {
        [&self.number, &self.menu, &self.key, &self.list]
            .into_iter()
            .filter(|hint| hint.is_mapped() && !hint.layout().is_ellipsized())
            .filter_map(|hint| {
                let b = hint.compute_bounds(root)?;
                let rect = [b.x(), b.y(), b.width(), b.height()];
                Some(serde_json::json!({"text": hint.text().as_str(), "rect": rect}))
            })
            .collect()
    }
}

/// Without Ctrl, Alt or Super.
fn is_plain(state: gdk::ModifierType) -> bool {
    !state.intersects(
        gdk::ModifierType::CONTROL_MASK
            | gdk::ModifierType::ALT_MASK
            | gdk::ModifierType::SUPER_MASK,
    )
}

/// With Ctrl, and neither Shift, Alt nor Super.
pub fn is_ctrl(state: gdk::ModifierType) -> bool {
    state.contains(gdk::ModifierType::CONTROL_MASK)
        && is_plain(state - gdk::ModifierType::CONTROL_MASK)
        && !state.contains(gdk::ModifierType::SHIFT_MASK)
}

/// Whether a key press types something to search for: a character, or an
/// accent for the next one (also with Compose). A space presses the button with the focus.
pub fn starts_search(key: gdk::Key, state: gdk::ModifierType) -> bool {
    let types = key.to_unicode().is_some_and(|c| !c.is_control() && c != ' ')
        || key == gdk::Key::Multi_key
        || key.name().is_some_and(|name| name.starts_with("dead_"));
    types && is_plain(state)
}

/// Maps a key press to a list key; `None` for keys the lists ignore.
pub fn map_key(key: gdk::Key, state: gdk::ModifierType) -> Option<Key> {
    if is_ctrl(state) && matches!(key, gdk::Key::d | gdk::Key::D) {
        return Some(Key::AddSnippet);
    }
    if !is_plain(state) {
        return None;
    }
    if key == gdk::Key::F10 {
        return state.contains(gdk::ModifierType::SHIFT_MASK).then_some(Key::Menu);
    }
    Some(match key {
        gdk::Key::Up | gdk::Key::KP_Up => Key::Up,
        gdk::Key::Down | gdk::Key::KP_Down => Key::Down,
        gdk::Key::Left | gdk::Key::KP_Left => Key::Left,
        gdk::Key::Right | gdk::Key::KP_Right => Key::Right,
        gdk::Key::Return | gdk::Key::KP_Enter => Key::Enter,
        gdk::Key::Escape => Key::Escape,
        gdk::Key::Menu => Key::Menu,
        gdk::Key::Delete | gdk::Key::KP_Delete => Key::Delete,
        gdk::Key::F2 => Key::Rename,
        k => {
            let digit = k.to_unicode()?.to_digit(10)?;
            if digit == 0 {
                return None;
            }
            Key::Digit(digit as u8)
        },
    })
}

/// Space, with which GTK's list activates a row.
pub fn is_space(key: gdk::Key, state: gdk::ModifierType) -> bool {
    matches!(key, gdk::Key::space | gdk::Key::KP_Space) && is_plain(state)
}

/// Keys with which GTK's list would select a row that [`map_key`] does not
/// tell of.
pub fn moves_selection(key: gdk::Key) -> bool {
    use gdk::Key as K;
    [
        K::Page_Up,
        K::Page_Down,
        K::Home,
        K::End,
        K::KP_Page_Up,
        K::KP_Page_Down,
        K::KP_Home,
        K::KP_End,
    ]
    .contains(&key)
}

impl App {
    /// Does what `key` is for, on what is shown now.
    pub fn key_pressed(&mut self, key: Key) -> Option<WindowCommand> {
        self.search_now();
        let effect = self.nav.on_key(key);
        let command = self.navigate(effect);
        if debug_keys() {
            let focused = gtk::prelude::GtkWindowExt::focus(&self.ui.root)
                .map(|w| w.type_().name().to_string());
            eprintln!(
                "DEBUG key={key:?} tab={:?} nav_focus={:?} gtk_focus={focused:?} pinned={}",
                self.nav.tab(),
                self.nav.focus(),
                self.ui.pin.is_active()
            );
        }
        command
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_types_starts_a_search() {
        let none = gdk::ModifierType::empty();
        for key in [gdk::Key::g, gdk::Key::G, gdk::Key::dead_acute, gdk::Key::Multi_key] {
            assert!(starts_search(key, none), "{key:?}");
            assert!(!starts_search(key, gdk::ModifierType::CONTROL_MASK), "{key:?}");
        }
        for key in [gdk::Key::Home, gdk::Key::BackSpace, gdk::Key::Tab, gdk::Key::space] {
            assert!(!starts_search(key, none), "{key:?}");
        }
        assert!(!starts_search(gdk::Key::Shift_L, gdk::ModifierType::SHIFT_MASK));
    }

    #[test]
    fn letters_search_and_ctrl_d_adds_to_the_snippets() {
        use gdk::ModifierType as M;
        for key in [gdk::Key::s, gdk::Key::S, gdk::Key::d, gdk::Key::D] {
            assert_eq!(map_key(key, M::empty()), None, "{key:?}");
            assert!(starts_search(key, M::empty()), "{key:?}");
        }
        assert_eq!(map_key(gdk::Key::d, M::CONTROL_MASK), Some(Key::AddSnippet));
        // With Caps Lock.
        assert_eq!(map_key(gdk::Key::D, M::CONTROL_MASK | M::LOCK_MASK), Some(Key::AddSnippet));
        for more in [M::SHIFT_MASK, M::ALT_MASK, M::SUPER_MASK] {
            assert_eq!(map_key(gdk::Key::d, M::CONTROL_MASK | more), None, "{more:?}");
        }
    }
}
