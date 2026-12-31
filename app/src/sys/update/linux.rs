//! The package manager named by `/etc/os-release`

/// The command for this distribution, if uti has packages for it.
pub fn command() -> Option<&'static str> {
    let os_release = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    update_command(&os_release, std::path::Path::new("/run/ostree-booted").exists())
}

/// GNOME Software has no page for others to open: [`crate::app`] starts it.
pub fn page() -> Option<&'static str> {
    None
}

/// The command for the distribution (or the first known one it is based on)
/// described by `os_release`; `atomic` systems are updated as a whole.
fn update_command(os_release: &str, atomic: bool) -> Option<&'static str> {
    if atomic {
        return Some("rpm-ostree upgrade");
    }
    let value = |key: &str| {
        os_release
            .lines()
            .find_map(|l| l.strip_prefix(key)?.strip_prefix('='))
            .unwrap_or_default()
            .trim_matches(['"', '\''])
    };
    value("ID")
        .split_whitespace()
        .chain(value("ID_LIKE").split_whitespace())
        .find_map(|id| match id {
            // The daemon and extension packages require the same version, so
            // dnf updates them with uti.
            "fedora" => Some("sudo dnf upgrade --refresh uti"),
            "ubuntu" => Some(
                "sudo apt update && sudo apt install --only-upgrade uti uti-daemon gnome-shell-extension-uti",
            ),
            // The .deb files have no repository.
            "debian" => Some(
                "curl -fsSL https://github.com/noppomario/uti/releases/latest/download/install.sh | bash",
            ),
            // Arch does not support updating single packages.
            "arch" => Some("sudo pacman -Syu"),
            _ => None,
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[track_caller]
    fn check(os_release: &str, start: &str) {
        let command = update_command(os_release, false).unwrap_or_default();
        assert!(command.starts_with(start), "{command}");
    }

    #[test]
    fn follows_the_distribution() {
        check("NAME=\"Fedora Linux\"\nID=fedora\n", "sudo dnf");
        check("ID=ubuntu\nID_LIKE=debian\n", "sudo apt");
        check("ID=debian\n", "curl");
        check("ID=arch\n", "sudo pacman");
    }

    #[test]
    fn follows_what_a_derivative_is_based_on() {
        check("ID=linuxmint\nID_LIKE=\"ubuntu debian\"\n", "sudo apt");
        check("ID=omarchy\nID_LIKE=arch\n", "sudo pacman");
    }

    #[test]
    fn atomic_systems_update_as_a_whole() {
        assert_eq!(update_command("ID=fedora\n", true), Some("rpm-ostree upgrade"));
    }

    #[test]
    fn unknown_distributions_have_no_command() {
        assert_eq!(update_command("ID=alpine\n", false), None);
        assert_eq!(update_command("", false), None);
    }
}
