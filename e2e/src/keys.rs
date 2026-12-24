//! Keys that the scenarios press, and where they are on a US keyboard.

/// A key, or the character that one types.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    Enter,
    Escape,
    Tab,
    BackSpace,
    Delete,
    F2,
    /// Opens the menu of what is selected.
    Menu,
    Char(char),
}

impl From<char> for Key {
    fn from(ch: char) -> Self {
        Self::Char(ch)
    }
}

/// Evdev code of the left Ctrl key.
pub const LEFT_CTRL: u16 = 29;
pub const RIGHT_CTRL: u16 = 97;
/// Evdev code of the left Shift key.
pub const SHIFT: u16 = 42;

/// The keys that type characters: the code of the first, then them without
/// and with Shift.
const ROWS: [(u16, &str, &str); 6] = [
    (2, "1234567890-=", "!@#$%^&*()_+"),
    (16, "qwertyuiop[]", "QWERTYUIOP{}"),
    (30, "asdfghjkl;'`", "ASDFGHJKL:\"~"),
    (43, "\\", "|"),
    (44, "zxcvbnm,./", "ZXCVBNM<>?"),
    (57, " ", " "),
];

impl Key {
    /// The evdev codes to press together.
    pub fn codes(self) -> Vec<u16> {
        match self {
            Key::Up => vec![103],
            Key::Down => vec![108],
            Key::Left => vec![105],
            Key::Right => vec![106],
            Key::Enter => vec![28],
            Key::Escape => vec![1],
            Key::Tab => vec![15],
            Key::BackSpace => vec![14],
            Key::Delete => vec![111],
            Key::F2 => vec![60],
            Key::Menu => vec![127],
            Key::Char(ch) => ROWS
                .iter()
                .find_map(|&(first, plain, shifted)| {
                    let at =
                        |row: &str| row.chars().position(|c| c == ch).map(|i| first + i as u16);
                    at(plain)
                        .map(|code| vec![code])
                        .or_else(|| at(shifted).map(|code| vec![SHIFT, code]))
                })
                .unwrap_or_else(|| panic!("no key types {ch}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn characters_are_where_a_us_keyboard_has_them() {
        assert_eq!(Key::Char('a').codes(), [30]);
        assert_eq!(Key::Char('/').codes(), [53]);
        assert_eq!(Key::Char('?').codes(), [SHIFT, 53]);
    }
}
