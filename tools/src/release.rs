//! Checks the files of a release before it is published. `ci.yml` rehearses
//! with the files of each pull request what `release.yml` does with the real
//! ones.

use crate::images::sha256;
use crate::{read, results};
use serde_json::Value;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

const DOWNLOAD: &str = "https://github.com/noppomario/uti/releases/download";

/// The version in Cargo.toml.
pub fn cargo_version() -> String {
    let cargo: toml::Table = read("Cargo.toml").parse().expect("Cargo.toml");
    cargo["workspace"]["package"]["version"]
        .as_str()
        .expect("a version")
        .to_string()
}

/// The name of each Windows zip, and whether it has the folder `data`.
fn zips(version: &str) -> [(String, bool); 2] {
    [
        (format!("uti-{version}-windows-x64-portable.zip"), true),
        (format!("uti-{version}-windows-x64.zip"), false),
    ]
}

/// Names of the files that a release has.
fn expected(version: &str) -> BTreeSet<String> {
    let mut names = BTreeSet::from([
        "install.sh".to_string(),
        "uti.json".to_string(),
        format!("uti_{version}_amd64.deb"),
        format!("uti-daemon_{version}_amd64.deb"),
        format!("gnome-shell-extension-uti_{version}_all.deb"),
    ]);
    for (zip, _) in zips(version) {
        names.insert(format!("{zip}.sha256"));
        names.insert(zip);
    }
    names
}

/// The first section of the changelog, which has to be about `version`.
fn notes(changelog: &str, version: &str) -> Option<String> {
    let start = if changelog.starts_with("## ") {
        3
    } else {
        changelog.find("\n## ")? + 4
    };
    let (title, text) = changelog[start..].split_once('\n')?;
    let text = format!("\n{text}");
    let text = text.split("\n## ").next()?.trim();
    (title == version && !text.is_empty()).then(|| format!("{text}\n"))
}

/// The names in a zip, from the directory at its end.
fn zip_names(zip: &[u8]) -> Option<Vec<String>> {
    let number = |at: usize, size: usize| {
        let bytes = zip.get(at..at + size)?;
        Some(bytes.iter().rev().fold(0, |n, byte| n << 8 | usize::from(*byte)))
    };
    let end = zip.windows(4).rposition(|w| w == b"PK\x05\x06")?;
    let mut at = number(end + 16, 4)?;
    let mut names = Vec::new();
    for _ in 0..number(end + 10, 2)? {
        zip.get(at..)?.starts_with(b"PK\x01\x02").then_some(())?;
        let [name, extra, comment] = [28, 30, 32].map(|field| number(at + field, 2));
        let start = at + 46;
        let text = zip.get(start..start + name?)?;
        names.push(String::from_utf8_lossy(text).replace('\\', "/"));
        at = start + name? + extra? + comment?;
    }
    Some(names)
}

/// What is wrong with the files in `folder`.
fn problems(folder: &Path, version: &str) -> Vec<String> {
    let paths = results::entries(folder);
    let names: BTreeSet<String> =
        paths.iter().map(|path| results::name(path).to_string()).collect();
    let expected = expected(version);
    let data = |name: &str| fs::read(folder.join(name)).unwrap_or_default();
    let text = |name: &str| String::from_utf8_lossy(&data(name)).into_owned();
    let missing = expected.difference(&names).map(|name| format!("{name} is missing"));
    let unknown = names
        .difference(&expected)
        .map(|name| format!("{name} does not belong to the release"));
    let empty = names.iter().filter(|name| data(name).is_empty());
    let mut found: Vec<String> = missing
        .chain(unknown)
        .chain(empty.map(|name| format!("{name} is empty")))
        .collect();
    if !found.is_empty() {
        return found;
    }
    for (name, portable) in zips(version) {
        let zip = data(&name);
        if text(&format!("{name}.sha256")).trim() != sha256(&zip) {
            found.push(format!("{name}.sha256 is not the hash of the zip"));
        }
        let files = zip_names(&zip).unwrap_or_default();
        if !files.iter().any(|file| file == "uti/uti.exe") {
            found.push(format!("{name} has no uti/uti.exe"));
        }
        if files.iter().any(|file| file.starts_with("uti/data/")) != portable {
            let has = if portable { "has no" } else { "has a" };
            found.push(format!("{name} {has} folder uti/data"));
        }
    }
    let [_, (name, _)] = zips(version);
    let scoop: Value = serde_json::from_str(&text("uti.json")).unwrap_or_default();
    let package = &scoop["architecture"]["64bit"];
    let url = format!("{DOWNLOAD}/v{version}/{name}");
    if scoop["version"] != version
        || package["url"] != url
        || package["hash"] != sha256(&data(&name))
    {
        found.push(format!("uti.json is not about {name}"));
    }
    found
}

/// What is wrong with the files of a release of `version` in `folder`; writes
/// its notes to `target`.
pub fn check(folder: &Path, version: &str, target: &Path) -> Vec<String> {
    let mut found = problems(folder, version);
    if version != cargo_version() {
        found.push(format!("Cargo.toml is at {}, not {version}", cargo_version()));
    }
    match notes(&read("CHANGELOG.md"), version) {
        Some(text) => fs::write(target, text).expect("the notes are written"),
        None => found.push(format!("CHANGELOG.md does not start with notes for {version}")),
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    const VERSION: &str = "1.2.3";

    /// Only the directory of a zip.
    fn zip(names: &[&str]) -> Vec<u8> {
        let mut zip = Vec::new();
        for name in names {
            let mut entry = [0; 46];
            entry[..4].copy_from_slice(b"PK\x01\x02");
            entry[28] = name.len() as u8;
            zip.extend(entry);
            zip.extend(name.bytes());
        }
        let mut end = [0; 22];
        end[..4].copy_from_slice(b"PK\x05\x06");
        end[10] = names.len() as u8;
        zip.extend(end);
        zip
    }

    struct Release(TempDir);

    impl Release {
        fn new() -> Self {
            let release = Self(TempDir::new().unwrap());
            for name in expected(VERSION) {
                release.write(&name, "x");
            }
            for (name, portable) in zips(VERSION) {
                release.write_zip(&name, portable);
            }
            release
        }

        fn write(&self, name: &str, data: impl AsRef<[u8]>) {
            fs::write(self.0.path().join(name), data).unwrap();
        }

        fn write_zip(&self, name: &str, portable: bool) {
            let names = ["uti\\uti.exe", "uti/data/README.txt"];
            let zip = zip(&names[..1 + usize::from(portable)]);
            let hash = sha256(&zip);
            self.write(name, zip);
            self.write(&format!("{name}.sha256"), &hash);
            if !portable {
                let manifest = read("packaging/scoop/uti.json");
                let manifest = manifest.replace("@VERSION@", VERSION).replace("@SHA256@", &hash);
                self.write("uti.json", manifest);
            }
        }

        fn rename(&self, old: &str, new: &str) {
            fs::rename(self.0.path().join(old), self.0.path().join(new)).unwrap();
        }

        fn problems(&self) -> Vec<String> {
            problems(self.0.path(), VERSION)
        }
    }

    #[test]
    fn complete() {
        assert_eq!(Release::new().problems(), [""; 0]);
    }

    #[test]
    fn missing_and_unknown_files() {
        let release = Release::new();
        release.rename("install.sh", "other.sh");
        let expected = ["install.sh is missing", "other.sh does not belong to the release"];
        assert_eq!(release.problems(), expected);
    }

    /// What stopped the release of 0.11.0.
    #[test]
    fn a_hash_written_to_a_file_named_like_it() {
        let release = Release::new();
        release.rename(&format!("uti-{VERSION}-windows-x64.zip.sha256"), "0123abcd");
        assert_eq!(release.problems().len(), 2);
    }

    #[test]
    fn an_empty_file() {
        let release = Release::new();
        release.write("install.sh", "");
        assert_eq!(release.problems(), ["install.sh is empty"]);
    }

    #[test]
    fn a_wrong_hash() {
        let release = Release::new();
        release.write(&format!("uti-{VERSION}-windows-x64-portable.zip.sha256"), "0");
        assert_eq!(release.problems().len(), 1);
    }

    #[test]
    fn a_zip_with_settings_that_should_have_none() {
        let release = Release::new();
        let name = format!("uti-{VERSION}-windows-x64.zip");
        release.write_zip(&name, true);
        assert!(release.problems().contains(&format!("{name} has a folder uti/data")));
    }

    #[test]
    fn a_manifest_of_another_version() {
        let release = Release::new();
        let path = release.0.path().join("uti.json");
        let manifest = fs::read_to_string(path).unwrap();
        release.write("uti.json", manifest.replacen(VERSION, "1.2.2", 1));
        assert_eq!(release.problems().len(), 1);
    }

    #[test]
    fn the_notes() {
        let text = "# Changes\n\n## 1.2.3\n\nNew.\n\n## 1.2.2\n\nOld.\n";
        assert_eq!(notes(text, VERSION).as_deref(), Some("New.\n"));
        let other = text.replace("1.2.3", "1.3.0");
        for bad in [&other, "# Changes\n", "## 1.2.3\n\n## 1.2.2\n\nOld.\n"] {
            assert_eq!(notes(bad, VERSION), None);
        }
        assert!(notes(&read("CHANGELOG.md"), &cargo_version()).is_some());
    }
}
