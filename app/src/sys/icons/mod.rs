//! uti's own icons: GNOME's, under names that no icon theme has
//!
//! The icon theme of the desktop comes first, and may lack a name or have
//! another picture for it. `packaging/icons` has a copy of each icon that uti
//! names itself, called `uti-NAME-symbolic`.

#[cfg(unix)]
mod linux;
#[cfg(unix)]
pub use linux::register;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::register;

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::fs;
    use std::path::Path;

    /// Adds the symbolic icons that the code in `dir` names, without its tests.
    fn named(dir: &Path, names: &mut BTreeSet<String>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                named(&path, names);
                continue;
            }
            let text = fs::read_to_string(&path).unwrap();
            let code = text.split("mod tests {").next().unwrap();
            let strings = code.lines().flat_map(|line| line.split('"').skip(1).step_by(2));
            names.extend(strings.filter(|s| s.ends_with("-symbolic")).map(String::from));
        }
    }

    #[test]
    fn uti_has_each_icon_it_names_and_no_other() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut names = BTreeSet::new();
        named(&root.join("src"), &mut names);
        names.remove("-symbolic");
        // libadwaita has these in itself.
        names.retain(|name| !name.starts_with("adw-"));
        let all: BTreeSet<String> =
            fs::read_dir(root.join("packaging/icons/hicolor/scalable/actions"))
                .unwrap()
                .map(|file| file.unwrap().path().file_stem().unwrap().to_str().unwrap().into())
                .collect();
        // GTK takes `NAME-rtl` by itself where text runs from right to left.
        let (mirrored, files): (BTreeSet<_>, BTreeSet<_>) =
            all.into_iter().partition(|name| name.ends_with("-rtl"));
        assert_eq!(names, files);
        assert!(mirrored.iter().all(|name| files.contains(name.trim_end_matches("-rtl"))));
        assert!(files.iter().all(|name| name.starts_with("uti-")), "{files:?}");
    }
}
