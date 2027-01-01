//! Power actions of the `power` node (performed by `crate::sys::power`)

use serde::{Deserialize, Serialize};

/// A session or power action of the `power` node; serialized in camelCase
/// (`logOut`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PowerAction {
    Lock,
    Suspend,
    LogOut,
    Restart,
    PowerOff,
}

impl PowerAction {
    pub const ALL: [PowerAction; 5] =
        [Self::Lock, Self::Suspend, Self::LogOut, Self::Restart, Self::PowerOff];

    /// Name in the main window's language.
    pub fn label(self) -> &'static str {
        crate::i18n::t(self.key())
    }

    /// Translation key of its name.
    pub fn key(self) -> &'static str {
        match self {
            Self::Lock => "main.power.lock",
            Self::Suspend => "main.power.suspend",
            Self::LogOut => "main.power.logOut",
            Self::Restart => "main.power.restart",
            Self::PowerOff => "main.power.powerOff",
        }
    }

    /// Name of its icon, one of uti's own.
    pub fn icon(self) -> &'static str {
        match self {
            Self::Lock => "uti-system-lock-screen-symbolic",
            Self::Suspend => "uti-media-playback-pause-symbolic",
            Self::LogOut => "uti-system-log-out-symbolic",
            Self::Restart => "uti-system-reboot-symbolic",
            Self::PowerOff => "uti-system-shutdown-symbolic",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_action_has_a_label_and_an_icon() {
        assert!(PowerAction::ALL.iter().all(|a| !a.label().is_empty() && !a.icon().is_empty()));
        crate::i18n::tests::assert_translated(PowerAction::ALL.map(PowerAction::key));
    }
}
