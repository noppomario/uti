//! Launcher search ranking (no GIO types)

/// Maximum number of search results.
pub const MAX_RESULTS: usize = 20;

/// Name and description of a launcher item or installed app, as searched.
pub struct SearchText<'a> {
    pub name: &'a str,
    pub description: &'a str,
    /// An installed app, not an item of the launcher tree.
    pub installed: bool,
}

/// Indices of `items` matching `query` (name or description, case-insensitive
/// substring), ordered exact name match, then name prefix, then by name;
/// at most [`MAX_RESULTS`]. An installed app with the name of an item found
/// before it is left out, and so is what has the same description too.
pub fn rank(items: &[SearchText<'_>], query: &str) -> Vec<usize> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return Vec::new();
    }
    let mut seen = std::collections::HashSet::new();
    let mut in_tree = std::collections::HashSet::new();
    let mut hits: Vec<(u8, String, usize)> = items
        .iter()
        .enumerate()
        .filter_map(|(i, app)| {
            let name = app.name.to_lowercase();
            let matched = name.contains(&query) || app.description.to_lowercase().contains(&query);
            let twice = app.installed && in_tree.contains(&name);
            if matched && !app.installed {
                in_tree.insert(name.clone());
            }
            if !matched || twice || !seen.insert((name.clone(), app.description)) {
                return None;
            }
            let rank = if name == query {
                0
            } else if name.starts_with(&query) {
                1
            } else {
                2
            };
            Some((rank, name, i))
        })
        .collect();
    hits.sort();
    hits.into_iter().take(MAX_RESULTS).map(|(_, _, i)| i).collect()
}

/// The installed app a launcher command starts, to borrow its icon: the
/// one whose command line has the same program (by file name), or among
/// several or for a program that runs others, the one with the same arguments
/// too. `apps` holds each app's command line without field codes (`%U`);
/// `None` when unclear.
pub fn match_command(command: &str, args: &[String], apps: &[Vec<String>]) -> Option<usize> {
    const RUN_OTHERS: [&str; 7] = ["flatpak", "snap", "env", "sh", "bash", "python3", "java"];
    let program = |p: &str| p.rsplit('/').next().unwrap_or(p).to_owned();
    let name = program(command);
    let candidates: Vec<usize> = (0..apps.len())
        .filter(|&i| apps[i].first().is_some_and(|p| program(p) == name))
        .collect();
    match candidates.as_slice() {
        [one] if !RUN_OTHERS.contains(&name.as_str()) => Some(*one),
        many => {
            let same: Vec<usize> =
                many.iter().copied().filter(|&i| apps[i][1..] == *args).collect();
            (same.len() == 1).then(|| same[0])
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apps(list: &[(&'static str, &'static str)]) -> Vec<SearchText<'static>> {
        list.iter()
            .map(|(name, description)| SearchText {
                name,
                description,
                installed: false,
            })
            .collect()
    }

    fn names<'a>(apps: &'a [SearchText<'a>], idx: &[usize]) -> Vec<&'a str> {
        idx.iter().map(|&i| apps[i].name).collect()
    }

    fn argv(lines: &[&str]) -> Vec<Vec<String>> {
        lines.iter().map(|l| l.split(' ').map(String::from).collect()).collect()
    }

    #[test]
    fn commands_match_apps_by_program_name() {
        let apps = argv(&["nautilus --new-window", "/usr/share/code/code", "gnome-text-editor"]);
        assert_eq!(match_command("nautilus", &[], &apps), Some(0));
        assert_eq!(match_command("/usr/bin/code", &["-n".into()], &apps), Some(1));
        assert_eq!(match_command("ptyxis", &[], &apps), None);
    }

    #[test]
    fn shared_programs_need_the_same_arguments() {
        let apps =
            argv(&["libreoffice --writer", "libreoffice --calc", "flatpak run a", "flatpak run b"]);
        assert_eq!(match_command("libreoffice", &["--calc".into()], &apps), Some(1));
        assert_eq!(match_command("libreoffice", &[], &apps), None);
        assert_eq!(match_command("flatpak", &["run".into(), "b".into()], &apps), Some(3));
    }

    #[test]
    fn a_command_of_a_program_that_runs_others_is_no_app() {
        let apps = argv(&["flatpak run org.gimp.GIMP"]);
        assert_eq!(match_command("flatpak", &["update".into()], &apps), None);
        let run = ["run".into(), "org.gimp.GIMP".into()];
        assert_eq!(match_command("flatpak", &run, &apps), Some(0));
    }

    #[test]
    fn items_of_one_name_that_open_other_things_are_all_found() {
        let item = |name, description, installed| SearchText {
            name,
            description,
            installed,
        };
        let a = [
            item("README.md", "/work/a/README.md", false),
            item("README.md", "/work/b/README.md", false),
            item("Files", "nautilus", false),
            item("files", "Access files", true),
            item("Editor", "From the distribution", true),
            item("Editor", "From Flathub", true),
        ];
        assert_eq!(rank(&a, "readme"), [0, 1]);
        assert_eq!(rank(&a, "files"), [2], "the app of an item is in the tree already");
        assert_eq!(rank(&a, "access"), [3], "the item is not found by this");
        assert_eq!(rank(&a, "editor"), [4, 5]);
    }

    #[test]
    fn exact_then_prefix_then_alphabetical() {
        let a = apps(&[
            ("Text Editor", "Edit text files"),
            ("Files", "Access and organize files"),
            ("Firefox", "Browse the web"),
            ("Fi", "Exact"),
            ("Profile", "Has fi inside"),
        ]);
        assert_eq!(
            names(&a, &rank(&a, "fi")),
            vec!["Fi", "Files", "Firefox", "Profile", "Text Editor"]
        );
    }

    #[test]
    fn matches_description_case_insensitively() {
        let a = apps(&[("Nautilus", "Access and organize FILES"), ("Calculator", "Math")]);
        assert_eq!(names(&a, &rank(&a, "files")), vec!["Nautilus"]);
    }

    #[test]
    fn empty_query_matches_nothing() {
        let a = apps(&[("Files", "")]);
        assert!(rank(&a, "").is_empty());
        assert!(rank(&a, "   ").is_empty());
    }

    #[test]
    fn duplicates_are_dropped_and_results_capped() {
        let mut list: Vec<(&'static str, &'static str)> = vec![("App", "x"), ("App", "x")];
        let many: Vec<String> = (0..30).map(|i| format!("App {i:02}")).collect();
        let many: Vec<&'static str> =
            many.into_iter().map(|s| &*Box::leak(s.into_boxed_str())).collect();
        list.extend(many.iter().map(|n| (*n, "")));
        let a = apps(&list);
        let r = rank(&a, "app");
        assert_eq!(r.len(), MAX_RESULTS);
        assert_eq!(r[0], 0);
        assert!(!r.contains(&1));
    }
}
