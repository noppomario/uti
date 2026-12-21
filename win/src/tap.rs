//! Turns raw key-down / key-up events from the keyboard hook into
//! [`KeyEvent`]s for the double Ctrl detector

use crate::shared::detector::KeyEvent;

/// Virtual-key codes of Ctrl (generic, left, right).
const VK_CONTROL: u32 = 0x11;
const VK_LCONTROL: u32 = 0xA2;
const VK_RCONTROL: u32 = 0xA3;

/// Drops Ctrl auto-repeat, which the low-level hook reports as more key-downs.
#[derive(Debug, Default)]
pub struct TapFilter {
    ctrl_down: bool,
}

impl TapFilter {
    /// Classifies one hook event; `None` for events the detector ignores.
    pub fn classify(&mut self, vk: u32, down: bool) -> Option<KeyEvent> {
        let is_ctrl = matches!(vk, VK_CONTROL | VK_LCONTROL | VK_RCONTROL);
        match (is_ctrl, down) {
            (true, true) if self.ctrl_down => None,
            (true, true) => {
                self.ctrl_down = true;
                Some(KeyEvent::CtrlDown)
            },
            (true, false) => {
                self.ctrl_down = false;
                Some(KeyEvent::CtrlUp)
            },
            (false, true) => Some(KeyEvent::OtherDown),
            (false, false) => None,
        }
    }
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
    fn auto_repeat_is_dropped() {
        let mut f = TapFilter::default();
        assert_eq!(f.classify(VK_LCONTROL, true), Some(CtrlDown));
        assert_eq!(f.classify(VK_LCONTROL, true), None);
        assert_eq!(f.classify(VK_LCONTROL, false), Some(CtrlUp));
        assert_eq!(f.classify(VK_LCONTROL, true), Some(CtrlDown));
    }

    #[test]
    fn other_keys_only_count_on_press() {
        let mut f = TapFilter::default();
        assert_eq!(f.classify(VK_A, true), Some(OtherDown));
        assert_eq!(f.classify(VK_A, false), None);
    }
}
