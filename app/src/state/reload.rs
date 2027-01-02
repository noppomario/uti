//! What to read again when the user reloads the settings files (no GTK types)

/// The files that can be read: no error is in them.
#[derive(Debug, Clone, Copy)]
pub struct Readable {
    pub config: bool,
    pub snippets: bool,
    pub launcher: bool,
}

/// What a reload does.
#[derive(Debug, PartialEq, Eq)]
pub struct Reload {
    /// Take the settings from `config.json`.
    pub config: bool,
    /// Take the snippets from `snippets.json`.
    pub snippets: bool,
    /// Names of the files to say that they are broken, if some are.
    pub broken: Option<String>,
}

impl Readable {
    /// A file with an error changes nothing: the next save would write the
    /// defaults over it. The others are read all the same.
    pub fn reload(self) -> Reload {
        let files = [
            (self.config, "config.json"),
            (self.snippets, "snippets.json"),
            (self.launcher, "launcher.json"),
        ];
        let broken: Vec<&str> = files.iter().filter(|(ok, _)| !ok).map(|(_, name)| *name).collect();
        Reload {
            config: self.config,
            snippets: self.snippets,
            broken: (!broken.is_empty()).then(|| broken.join(", ")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reload(config: bool, snippets: bool, launcher: bool) -> Reload {
        let files = Readable {
            config,
            snippets,
            launcher,
        };
        files.reload()
    }

    #[test]
    fn everything_is_read_again_without_an_error() {
        let all = Reload {
            config: true,
            snippets: true,
            broken: None,
        };
        assert_eq!(reload(true, true, true), all);
    }

    #[test]
    fn a_broken_file_is_named_and_the_others_are_read() {
        let config = reload(false, true, true);
        assert!(!config.config && config.snippets);
        assert_eq!(config.broken.as_deref(), Some("config.json"));
        let snippets = reload(true, false, true);
        assert!(snippets.config && !snippets.snippets);
        assert_eq!(snippets.broken.as_deref(), Some("snippets.json"));
        let launcher = reload(true, true, false);
        assert!(launcher.config && launcher.snippets);
        assert_eq!(launcher.broken.as_deref(), Some("launcher.json"));
    }

    #[test]
    fn all_broken_files_are_named() {
        let named = reload(false, false, false).broken;
        assert_eq!(named.as_deref(), Some("config.json, snippets.json, launcher.json"));
    }
}
