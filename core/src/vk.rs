//! Win32 virtual-key handling: hook events for the double Ctrl detector and
//! shortcut strings for `RegisterHotKey`
//!
//! Plain numbers rather than `windows-sys` types, so the rules are tested on
//! every platform.

use crate::detector::KeyEvent;

const VK_CONTROL: u32 = 0x11;
const VK_LCONTROL: u32 = 0xA2;
const VK_RCONTROL: u32 = 0xA3;

/// `RegisterHotKey` modifier flags.
pub const MOD_ALT: u32 = 0x1;
pub const MOD_CONTROL: u32 = 0x2;
pub const MOD_SHIFT: u32 = 0x4;
pub const MOD_WIN: u32 = 0x8;

/// Whether virtual-key `vk` is one that is held to use it: not a mouse button,
/// Ctrl, or a key that switches something (Caps Lock, input methods), of which
/// Windows may not tell that it was released.
pub fn is_holdable(vk: u32) -> bool {
    const RANGES: [std::ops::RangeInclusive<u32>; 8] = [
        0x08..=0x10, // Backspace to Shift
        0x12..=0x12, // Alt
        0x1B..=0x1B, // Esc
        0x20..=0x5D, // Space, arrows, digits, letters, Windows and menu keys
        0x60..=0x87, // number pad, F1 to F24
        0xA0..=0xA1, // left and right Shift
        0xA4..=0xA5, // left and right Alt
        0xBA..=0xE2, // punctuation
    ];
    RANGES.iter().any(|keys| keys.contains(&vk))
}

/// Turns low-level keyboard hook events into detector events, dropping Ctrl
/// auto-repeat (which the hook reports as more key-downs).
#[derive(Debug, Default)]
pub struct TapFilter {
    /// Left and right are separate: one released while the other is held is
    /// no tap.
    held: [bool; 2],
}

impl TapFilter {
    /// Classifies one key-down or key-up of virtual-key `vk`; `None` for
    /// events the detector ignores.
    pub fn classify(&mut self, vk: u32, down: bool) -> Option<KeyEvent> {
        let side = match vk {
            VK_CONTROL | VK_LCONTROL => 0,
            VK_RCONTROL => 1,
            _ => return down.then_some(KeyEvent::OtherDown),
        };
        match (std::mem::replace(&mut self.held[side], down), down) {
            (true, true) => None,
            (false, true) => Some(KeyEvent::CtrlDown),
            (_, false) => Some(KeyEvent::CtrlUp),
        }
    }
}

/// A shortcut for `RegisterHotKey`: modifier flags and a virtual-key code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hotkey {
    pub modifiers: u32,
    pub vk: u32,
}

impl Hotkey {
    /// Parses a shortcut such as `Ctrl+Shift+V` or `Alt+Space`
    /// (case-insensitive). At least one modifier is required, and more than
    /// Shift for a key that types, so none is taken from other apps.
    pub fn parse(text: &str) -> Option<Self> {
        let mut modifiers = 0;
        let mut vk = None;
        for part in text.split('+').map(str::trim) {
            let flag = match part.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => MOD_CONTROL,
                "alt" => MOD_ALT,
                "shift" => MOD_SHIFT,
                "win" | "super" | "meta" => MOD_WIN,
                _ => 0,
            };
            if flag != 0 {
                modifiers |= flag;
            } else if vk.is_none() {
                vk = Some(key_code(part)?);
            } else {
                return None;
            }
        }
        let vk = vk?;
        let types = vk == 0x20 || matches!(vk, 0x30..=0x39 | 0x41..=0x5A);
        (modifiers != 0 && !(modifiers == MOD_SHIFT && types)).then_some(Self { modifiers, vk })
    }
}

/// Virtual-key code of a key name: a letter, a digit, `F1`..`F24` or a few
/// named keys.
fn key_code(name: &str) -> Option<u32> {
    let upper = name.to_ascii_uppercase();
    let mut chars = upper.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        return c.is_ascii_alphanumeric().then_some(c as u32);
    }
    if let Some(n) = upper.strip_prefix('F').and_then(|n| n.parse::<u32>().ok()) {
        return (1..=24).contains(&n).then_some(0x70 + n - 1);
    }
    Some(match upper.as_str() {
        "SPACE" => 0x20,
        "ENTER" | "RETURN" => 0x0D,
        "TAB" => 0x09,
        "ESC" | "ESCAPE" => 0x1B,
        "INSERT" => 0x2D,
        "DELETE" => 0x2E,
        "HOME" => 0x24,
        "END" => 0x23,
        "PAGEUP" => 0x21,
        "PAGEDOWN" => 0x22,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use KeyEvent::{CtrlDown, CtrlUp, OtherDown};

    const VK_A: u32 = 0x41;

    #[test]
    fn ctrl_press_and_release() {
        let mut f = TapFilter::default();
        assert_eq!(f.classify(VK_LCONTROL, true), Some(CtrlDown));
        assert_eq!(f.classify(VK_LCONTROL, false), Some(CtrlUp));
        assert_eq!(f.classify(VK_RCONTROL, true), Some(CtrlDown));
        assert_eq!(f.classify(VK_RCONTROL, false), Some(CtrlUp));
        assert_eq!(f.classify(VK_CONTROL, true), Some(CtrlDown));
    }

    #[test]
    fn shift_alone_leaves_the_keys_that_type() {
        for text in ["Shift+A", "Shift+1", "shift+space"] {
            assert_eq!(Hotkey::parse(text), None, "{text}");
        }
        for text in ["Shift+F1", "Shift+Insert", "Ctrl+Shift+A"] {
            assert!(Hotkey::parse(text).is_some(), "{text}");
        }
    }

    #[test]
    fn keys_that_can_be_held() {
        for vk in [VK_A, 0x20, 0x10, 0x5B, 0x87, 0xE2] {
            assert!(is_holdable(vk), "{vk:#x}");
        }
        // Mouse, Ctrl, Caps Lock, Kana, Kanji, Convert, and what a Japanese
        // keyboard sends for Hankaku/Zenkaku and Hiragana.
        for vk in [0x01, VK_CONTROL, VK_LCONTROL, VK_RCONTROL, 0x14, 0x15, 0x19, 0x1C, 0xF2, 0xF3] {
            assert!(!is_holdable(vk), "{vk:#x}");
        }
    }

    #[test]
    fn named_keys() {
        for (name, vk) in [
            ("Space", 0x20),
            ("Enter", 0x0D),
            ("Tab", 0x09),
            ("Esc", 0x1B),
            ("Insert", 0x2D),
            ("Delete", 0x2E),
            ("Home", 0x24),
            ("End", 0x23),
            ("PageUp", 0x21),
            ("PageDown", 0x22),
        ] {
            assert_eq!(key_code(name), Some(vk), "{name}");
        }
        assert_eq!(key_code("Nothing"), None);
    }

    #[test]
    fn auto_repeat_is_dropped() {
        let mut f = TapFilter::default();
        assert_eq!(f.classify(VK_LCONTROL, true), Some(CtrlDown));
        assert_eq!(f.classify(VK_LCONTROL, true), None);
        assert_eq!(f.classify(VK_LCONTROL, false), Some(CtrlUp));
        assert_eq!(f.classify(VK_LCONTROL, true), Some(CtrlDown));
    }

    #[test]
    fn the_second_ctrl_is_a_press_of_its_own() {
        let mut f = TapFilter::default();
        assert_eq!(f.classify(VK_LCONTROL, true), Some(CtrlDown));
        assert_eq!(f.classify(VK_RCONTROL, true), Some(CtrlDown));
        assert_eq!(f.classify(VK_LCONTROL, true), None);
        assert_eq!(f.classify(VK_RCONTROL, false), Some(CtrlUp));
        assert_eq!(f.classify(VK_LCONTROL, true), None);
    }

    #[test]
    fn other_keys_only_count_on_press() {
        let mut f = TapFilter::default();
        assert_eq!(f.classify(VK_A, true), Some(OtherDown));
        assert_eq!(f.classify(VK_A, false), None);
    }

    #[test]
    fn parses_modifiers_and_key() {
        assert_eq!(
            Hotkey::parse("Ctrl+Shift+V"),
            Some(Hotkey {
                modifiers: MOD_CONTROL | MOD_SHIFT,
                vk: 0x56,
            })
        );
        assert_eq!(
            Hotkey::parse(" alt + space "),
            Some(Hotkey {
                modifiers: MOD_ALT,
                vk: 0x20,
            })
        );
        assert_eq!(
            Hotkey::parse("Win+F12"),
            Some(Hotkey {
                modifiers: MOD_WIN,
                vk: 0x7B,
            })
        );
        assert_eq!(Hotkey::parse("Ctrl+1").map(|h| h.vk), Some(0x31));
    }

    #[test]
    fn rejects_plain_keys_and_unknown_names() {
        assert_eq!(Hotkey::parse("V"), None);
        assert_eq!(Hotkey::parse("Ctrl"), None);
        assert_eq!(Hotkey::parse("Ctrl+Banana"), None);
        assert_eq!(Hotkey::parse("Ctrl+A+B"), None);
        assert_eq!(Hotkey::parse("Ctrl+F25"), None);
        assert_eq!(Hotkey::parse(""), None);
    }
}
