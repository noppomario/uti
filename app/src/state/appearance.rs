//! Color scheme and frosted glass (`theme.colorScheme`, `theme.glass`; no GTK types)

/// Light or dark (`theme.colorScheme`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorScheme {
    /// What the system says, also when it changes.
    System,
    Light,
    Dark,
}

impl ColorScheme {
    /// Every scheme, in the order the settings window lists them.
    pub const ALL: [ColorScheme; 3] = [ColorScheme::System, ColorScheme::Light, ColorScheme::Dark];

    /// Parses a `theme.colorScheme` value; unknown values fall back to `System`.
    pub fn parse(value: &str) -> ColorScheme {
        Self::ALL.into_iter().find(|s| s.id() == value).unwrap_or(ColorScheme::System)
    }

    /// `theme.colorScheme` value; also the translation key suffix.
    pub fn id(self) -> &'static str {
        match self {
            ColorScheme::System => "system",
            ColorScheme::Light => "light",
            ColorScheme::Dark => "dark",
        }
    }
}

/// Whether the popup is see-through: only when `wanted`, where the desktop
/// `blurs` what is behind it, and never for someone who asked the system for
/// high contrast.
pub fn glass(wanted: bool, blurs: bool, high_contrast: bool) -> bool {
    wanted && blurs && !high_contrast
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_round_trips_and_falls_back_to_the_system() {
        for s in ColorScheme::ALL {
            assert_eq!(ColorScheme::parse(s.id()), s);
        }
        assert_eq!(ColorScheme::parse("midnight"), ColorScheme::System);
    }

    #[test]
    fn glass_needs_the_wish_and_the_blur_and_no_high_contrast() {
        assert!(glass(true, true, false));
        assert!(!glass(false, true, false));
        assert!(!glass(true, false, false));
        assert!(!glass(true, true, true));
    }
}
