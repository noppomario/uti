//! What files of packages say about uti in words, for people in a store: such
//! a change needs a build, as a file can become invalid, but nothing installs
//! or behaves in another way.

use crate::{regex, try_output};
use std::borrow::Cow;

/// The files that have such words, and the words.
pub const WORDS: &[(&str, &str)] = &[
    (
        r"^app/packaging/[\w.]+\.metainfo\.xml$",
        r"(?s)<summary\b.*?</summary>|<description\b.*?</description>",
    ),
    (r"^app/packaging/[\w.]+\.desktop$", r"(?m)^Comment(\[\w+\])?=.*$"),
    (r"^packaging/aur/PKGBUILD$", r#"(?m)^ *pkgdesc="[^"$`\\]*"$"#),
    (r"^packaging/deb/debian/control$", r"(?m)^Description:.*(\n .*)*"),
    (r"^packaging/uti\.spec$", r"(?m)^Summary:.*$|^%description\b[^%]*"),
    (r"^packaging/scoop/uti\.json$", r#"(?m)^ *"description": ".*",?$"#),
    (r"^packaging/obs/publish\.sh$", r"<description>[^<$`]*</description>"),
];

/// `text` of `file` without them.
pub fn without<'a>(file: &str, text: &'a str) -> Cow<'a, str> {
    let words = WORDS.iter().find(|(path, _)| regex(path).is_match(file));
    words.map_or(text.into(), |(_, words)| regex(words).replace_all(text, ""))
}

/// Whether they differ in `file` between the commits `old` and `new`, and
/// nothing else does.
pub fn only(file: &str, old: &str, new: &str) -> bool {
    let show = |commit: &str| try_output("git", &["show", &format!("{commit}:{file}")]).ok();
    let mode = |commit: &str| {
        let entry = try_output("git", &["ls-tree", commit, "--", file]).ok()?;
        entry.split(' ').next().map(String::from)
    };
    let (Some(before), Some(after)) = (show(old), show(new)) else {
        return false;
    };
    mode(old) == mode(new) && differ_only(file, &before, &after)
}

fn differ_only(file: &str, before: &str, after: &str) -> bool {
    before != after && without(file, before) == without(file, after)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{output, read};

    #[test]
    fn every_file_has_words() {
        let files = output("git", &["ls-files"]);
        for (path, _) in WORDS {
            let found: Vec<_> = files.lines().filter(|file| regex(path).is_match(file)).collect();
            let [file] = found[..] else {
                panic!("{path}: {found:?}")
            };
            let text = read(file);
            assert_ne!(without(file, &text), text, "{file}");
        }
    }

    #[test]
    fn what_decides_how_it_installs_stays() {
        for (file, kept) in [
            ("packaging/deb/debian/control", &["Build-Depends:", " cargo,", "Depends: "][..]),
            (
                "packaging/uti.spec",
                &["BuildRequires:  gcc", "%package", "%files", "Requires:"],
            ),
            ("packaging/aur/PKGBUILD", &["makedepends=(", "pkgver=", "depends=("]),
            ("packaging/obs/publish.sh", &["pacman -T", "osc commit"]),
            ("packaging/scoop/uti.json", &["\"version\"", "\"url\""]),
        ] {
            let text = read(file);
            let count = |text: &str, line: &str| text.matches(line).count();
            for line in kept {
                assert!(count(&text, line) > 0, "{file}: {line}");
                assert_eq!(
                    count(&without(file, &text), line),
                    count(&text, line),
                    "{file}: {line}"
                );
            }
        }
    }

    #[test]
    fn a_file_without_words_stays_whole() {
        let text = "Summary: x\nDescription: y\n";
        assert_eq!(without("tools/ci/setup.sh", text), text);
    }

    #[test]
    fn only_a_change_of_the_words_counts() {
        let spec = |summary: &str, needs: &str| format!("Summary: {summary}\nRequires: {needs}\n");
        let differ = |before: &str, after: &str| differ_only("packaging/uti.spec", before, after);
        assert!(differ(&spec("a", "x"), &spec("b", "x")));
        assert!(!differ(&spec("a", "x"), &spec("b", "y")));
        // Something else did change, such as whether it can be executed.
        assert!(!differ(&spec("a", "x"), &spec("a", "x")));
        assert!(!differ_only("tools/e2e/run.sh", "Summary: a\n", "Summary: b\n"));
    }

    #[test]
    fn a_command_in_the_words_is_no_word() {
        for (file, text) in [
            ("packaging/aur/PKGBUILD", "pkgdesc=\"$(id)\""),
            ("packaging/obs/publish.sh", "<description>$(id)</description>"),
        ] {
            assert_eq!(without(file, text), text);
        }
    }
}
