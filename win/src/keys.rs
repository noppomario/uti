//! Maps Slint key events to the list keys of [`crate::shared::list`]

use crate::shared::list::Key;
use slint::platform::Key as SKey;

/// Modifier state of a key press.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Mods {
    pub ctrl: bool,
    pub alt: bool,
    pub meta: bool,
    pub shift: bool,
}

/// Maps a key press (Slint `KeyEvent.text`) to a list key; `None` for keys
/// the lists ignore.
pub fn map_key(text: &str, mods: Mods) -> Option<Key> {
    if mods.ctrl || mods.alt || mods.meta {
        return None;
    }
    let mut chars = text.chars();
    let (c, None) = (chars.next()?, chars.next()) else {
        return None;
    };
    Some(match c {
        c if c == char::from(SKey::F10) => return mods.shift.then_some(Key::Menu),
        c if c == char::from(SKey::UpArrow) => Key::Up,
        c if c == char::from(SKey::DownArrow) => Key::Down,
        c if c == char::from(SKey::LeftArrow) => Key::Left,
        c if c == char::from(SKey::RightArrow) => Key::Right,
        c if c == char::from(SKey::Return) => Key::Enter,
        c if c == char::from(SKey::Escape) => Key::Escape,
        c if c == char::from(SKey::Menu) => Key::Menu,
        c if c == char::from(SKey::Delete) => Key::Delete,
        c if c == char::from(SKey::F2) => Key::Rename,
        's' | 'S' => Key::AddSnippet,
        '1'..='9' => Key::Digit(c as u8 - b'0'),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use slint::platform::Key as K;

    fn k(key: K) -> String {
        char::from(key).to_string()
    }

    const PLAIN: Mods = Mods {
        ctrl: false,
        alt: false,
        meta: false,
        shift: false,
    };

    #[test]
    fn maps_navigation_keys() {
        assert_eq!(map_key(&k(K::UpArrow), PLAIN), Some(Key::Up));
        assert_eq!(map_key(&k(K::DownArrow), PLAIN), Some(Key::Down));
        assert_eq!(map_key(&k(K::LeftArrow), PLAIN), Some(Key::Left));
        assert_eq!(map_key(&k(K::RightArrow), PLAIN), Some(Key::Right));
        assert_eq!(map_key(&k(K::Return), PLAIN), Some(Key::Enter));
        assert_eq!(map_key(&k(K::Escape), PLAIN), Some(Key::Escape));
    }

    #[test]
    fn maps_item_keys() {
        assert_eq!(map_key("s", PLAIN), Some(Key::AddSnippet));
        assert_eq!(
            map_key(
                "S",
                Mods {
                    shift: true,
                    ..PLAIN
                }
            ),
            Some(Key::AddSnippet)
        );
        assert_eq!(map_key(&k(K::Delete), PLAIN), Some(Key::Delete));
        assert_eq!(map_key(&k(K::F2), PLAIN), Some(Key::Rename));
        assert_eq!(map_key(&k(K::Menu), PLAIN), Some(Key::Menu));
    }

    #[test]
    fn shift_f10_opens_the_menu_but_plain_f10_does_not() {
        assert_eq!(
            map_key(
                &k(K::F10),
                Mods {
                    shift: true,
                    ..PLAIN
                }
            ),
            Some(Key::Menu)
        );
        assert_eq!(map_key(&k(K::F10), PLAIN), None);
    }

    #[test]
    fn digits_one_to_nine() {
        assert_eq!(map_key("1", PLAIN), Some(Key::Digit(1)));
        assert_eq!(map_key("9", PLAIN), Some(Key::Digit(9)));
        assert_eq!(map_key("0", PLAIN), None);
    }

    #[test]
    fn modified_and_unknown_keys_are_ignored() {
        assert_eq!(
            map_key(
                &k(K::DownArrow),
                Mods {
                    ctrl: true,
                    ..PLAIN
                }
            ),
            None
        );
        assert_eq!(map_key("1", Mods { alt: true, ..PLAIN }), None);
        assert_eq!(
            map_key(
                &k(K::UpArrow),
                Mods {
                    meta: true,
                    ..PLAIN
                }
            ),
            None
        );
        assert_eq!(map_key("a", PLAIN), None);
        assert_eq!(map_key("", PLAIN), None);
    }
}
