//! Command line arguments.

/// What the command line asks for. Unknown arguments are ignored.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Args {
    /// Print the version and exit (`--version`, `-V`, `-v`).
    pub version: bool,
    /// Start without showing the popup (`--minimized`).
    pub minimized: bool,
    /// Toggle the popup of the running uti, or start shown (`--toggle`).
    pub toggle: bool,
    /// Open the settings window, of the running uti if any (`--settings`).
    pub settings: bool,
    /// Set uti up for the current user after installing it, and exit
    /// (`--setup`).
    pub setup: bool,
}

/// Parses the arguments after the program name.
pub fn parse<I, S>(args: I) -> Args
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut parsed = Args::default();
    for arg in args {
        match arg.as_ref() {
            "--version" | "-V" | "-v" => parsed.version = true,
            "--minimized" => parsed.minimized = true,
            "--toggle" => parsed.toggle = true,
            "--settings" => parsed.settings = true,
            "--setup" => parsed.setup = true,
            _ => {},
        }
    }
    // A toggle asks for the popup, so it never starts hidden.
    if parsed.toggle {
        parsed.minimized = false;
    }
    parsed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_arguments_start_shown() {
        assert_eq!(parse::<_, &str>([]), Args::default());
    }

    #[test]
    fn version_flags() {
        for flag in ["--version", "-V", "-v"] {
            assert!(parse([flag]).version, "{flag}");
        }
    }

    #[test]
    fn minimized_and_toggle() {
        assert!(parse(["--minimized"]).minimized);
        let args = parse(["--toggle"]);
        assert!(args.toggle);
        assert!(!args.minimized);
    }

    #[test]
    fn toggle_wins_over_minimized() {
        let args = parse(["--minimized", "--toggle"]);
        assert!(args.toggle);
        assert!(!args.minimized);
    }

    #[test]
    fn settings() {
        assert!(parse(["--settings"]).settings);
    }

    #[test]
    fn setup() {
        assert!(parse(["--setup"]).setup);
        assert!(!parse(["--settings"]).setup);
    }

    #[test]
    fn unknown_arguments_are_ignored() {
        assert_eq!(parse(["--foo", "bar"]), Args::default());
    }
}
