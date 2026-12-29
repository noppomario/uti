//! Accent color taken from a desktop theme file (Omarchy's `colors.toml`).

/// The `accent = "#rrggbb"` value of an Omarchy `colors.toml`, lowercased.
///
/// # Returns
///
/// `None` when the key is missing or not a `#rgb` / `#rrggbb` color.
pub fn omarchy_accent(colors_toml: &str) -> Option<String> {
    colors_toml.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        if key.trim() != "accent" {
            return None;
        }
        let value = value.trim();
        let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        let value = &value[1..];
        let value = &value[..value.find(quote)?];
        parse_hex(value).map(|_| value.to_ascii_lowercase())
    })
}

/// The red, green and blue channels of `#rgb` or `#rrggbb`.
fn parse_hex(color: &str) -> Option<(u8, u8, u8)> {
    let hex = color.strip_prefix('#')?;
    if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let channel = |s: &str| u8::from_str_radix(s, 16).ok();
    match hex.len() {
        3 => {
            let d: Vec<u8> =
                hex.chars().filter_map(|c| c.to_digit(16)).map(|d| d as u8 * 17).collect();
            Some((d[0], d[1], d[2]))
        },
        6 => Some((channel(&hex[0..2])?, channel(&hex[2..4])?, channel(&hex[4..6])?)),
        _ => None,
    }
}

/// The relative luminance of a color (WCAG 2), 0 for black to 1 for white.
fn luminance((r, g, b): (u8, u8, u8)) -> f64 {
    let linear = |c: u8| {
        let c = f64::from(c) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
}

/// CSS that makes libadwaita use `color` as the accent, with black or white
/// text on it, whichever reads better.
///
/// # Returns
///
/// `None` when `color` is not a hex color.
pub fn accent_css(color: &str) -> Option<String> {
    let luminance = luminance(parse_hex(color)?);
    // White text as libadwaita has it, unless its contrast drops below 3:1.
    let fg = if 1.05 / (luminance + 0.05) >= 3.0 {
        "#ffffff"
    } else {
        "rgb(0 0 0 / 80%)"
    };
    Some(format!(":root {{ --accent-bg-color: {color}; --accent-fg-color: {fg}; }}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toml_has_two_quotes() {
        assert_eq!(omarchy_accent("accent = '#89B4FA' # blue").as_deref(), Some("#89b4fa"));
        assert_eq!(omarchy_accent("accent = '#89b4fa\""), None);
    }

    const CATPPUCCIN: &str = "mode = \"dark\"\n\naccent = \"#89B4FA\"\nselection = \"#45475a\"\n";

    #[test]
    fn reads_the_accent_line() {
        assert_eq!(omarchy_accent(CATPPUCCIN).as_deref(), Some("#89b4fa"));
    }

    #[test]
    fn ignores_similar_keys_and_spacing() {
        let toml = "accent_dim = \"#000000\"\n  accent=\"#abc\"  # comment\n";
        assert_eq!(omarchy_accent(toml).as_deref(), Some("#abc"));
    }

    #[test]
    fn rejects_missing_or_invalid_colors() {
        assert_eq!(omarchy_accent("background = \"#1e1e2e\""), None);
        assert_eq!(omarchy_accent("accent = \"blue\""), None);
        assert_eq!(omarchy_accent("accent = \"#12345\""), None);
    }

    #[test]
    fn light_accent_gets_dark_text() {
        let css = accent_css("#89b4fa").unwrap();
        assert!(css.contains("--accent-bg-color: #89b4fa;"), "{css}");
        assert!(css.contains("--accent-fg-color: rgb(0 0 0 / 80%);"), "{css}");
    }

    #[test]
    fn dark_accent_gets_white_text() {
        let css = accent_css("#3584e4").unwrap();
        assert!(css.contains("--accent-fg-color: #ffffff;"), "{css}");
    }

    #[test]
    fn text_turns_dark_below_a_contrast_of_three() {
        assert!(accent_css("#949494").unwrap().contains("#ffffff"));
        assert!(accent_css("#959595").unwrap().contains("rgb(0 0 0"));
    }

    #[test]
    fn luminance_of_known_colors() {
        for (color, expected) in [
            ((0, 0, 0), 0.0),
            ((255, 255, 255), 1.0),
            ((255, 0, 0), 0.2126),
            ((0, 255, 0), 0.7152),
            ((0, 0, 255), 0.0722),
            ((128, 128, 128), 0.215_86),
            ((10, 10, 10), 0.003_04),
        ] {
            assert!((luminance(color) - expected).abs() < 1e-5, "{color:?}: {}", luminance(color));
        }
    }

    #[test]
    fn short_hex_expands() {
        assert_eq!(parse_hex("#fa0"), Some((255, 170, 0)));
        assert_eq!(accent_css("nope"), None);
    }
}
