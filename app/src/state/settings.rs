//! Settings window pages

/// Settings window pages, in sidebar order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsPage {
    /// General, mouse, clipboard and advanced settings.
    #[default]
    General,
    Appearance,
    Snippets,
    Launcher,
    About,
}

impl SettingsPage {
    pub const ALL: [SettingsPage; 5] =
        [Self::General, Self::Appearance, Self::Snippets, Self::Launcher, Self::About];

    /// Stack page name; also the `sections.<id>` translation key.
    pub fn id(self) -> &'static str {
        match self {
            Self::General => "general",
            Self::Appearance => "appearance",
            Self::Snippets => "snippets",
            Self::Launcher => "launcher",
            Self::About => "about",
        }
    }

    /// Sidebar icon: GNOME Settings' own where it has such a page, else the
    /// one of the popup's tab.
    pub fn icon(self) -> &'static str {
        match self {
            Self::General => "uti-emblem-system-symbolic",
            Self::Appearance => "uti-preferences-desktop-appearance-symbolic",
            Self::Snippets => "uti-starred-symbolic",
            Self::Launcher => "uti-view-app-grid-symbolic",
            Self::About => "uti-help-about-symbolic",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.id() == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_has_an_icon_of_its_own_in_one_color() {
        let icons = SettingsPage::ALL.map(SettingsPage::icon);
        for (i, icon) in icons.iter().enumerate() {
            assert!(icon.ends_with("-symbolic"), "{icon}");
            assert!(!icons[..i].contains(icon), "{icon}");
        }
    }

    #[test]
    fn ids_round_trip_and_are_unique() {
        for page in SettingsPage::ALL {
            assert_eq!(SettingsPage::from_id(page.id()), Some(page));
        }
        assert_eq!(SettingsPage::from_id("nope"), None);
    }
}
