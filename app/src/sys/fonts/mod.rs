//! UI font and text rendering

#[cfg(unix)]
mod linux;
#[cfg(unix)]
pub use linux::apply;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::apply;

/// The first of `candidates` that is in `installed` (case-insensitive).
#[cfg_attr(not(windows), allow(dead_code))]
fn first_installed<'a>(candidates: &[&'a str], installed: &[String]) -> Option<&'a str> {
    candidates
        .iter()
        .find(|c| installed.iter().any(|i| i.eq_ignore_ascii_case(c)))
        .copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn first_installed_follows_the_candidate_order() {
        let installed = names(&["Segoe UI", "Yu Gothic UI", "Noto Sans JP"]);
        assert_eq!(
            first_installed(&["Noto Sans JP", "Yu Gothic UI"], &installed),
            Some("Noto Sans JP")
        );
    }

    #[test]
    fn first_installed_skips_missing_fonts() {
        let installed = names(&["Segoe UI", "yu gothic ui"]);
        assert_eq!(
            first_installed(&["Noto Sans JP", "Yu Gothic UI"], &installed),
            Some("Yu Gothic UI")
        );
    }

    #[test]
    fn first_installed_none_when_nothing_matches() {
        assert_eq!(first_installed(&["Noto Sans JP"], &names(&["Arial"])), None);
    }
}
