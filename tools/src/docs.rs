//! Tests that the docs name what exists: files, recipes, jobs, options, keys, launcher items.

use crate::{all, output, read, regex};
use regex::Regex;
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::Path;

type Names = BTreeSet<String>;

/// Read from old files, without effect.
const IGNORED: [&str; 2] = ["theme.color", "theme.accentColor"];

/// Keys in the docs that no shortcut of uti has: those of other apps, of the
/// editor's text, and an example of `hotkey`.
const OTHER_KEYS: [&str; 4] = ["Alt+Tab", "Ctrl+V", "Ctrl+Enter", "Ctrl+Shift+V"];

fn files() -> Names {
    output("git", &["ls-files"]).lines().map(String::from).collect()
}

/// The files, and the folders that they are in.
fn paths() -> Names {
    let files = files();
    let folders = files.iter().flat_map(|file| Path::new(file).ancestors().skip(1));
    let folders: Names = folders.map(|folder| folder.to_str().unwrap().to_string()).collect();
    &files | &folders
}

/// Without old decisions and releases, which name what is gone since.
fn docs() -> Vec<(String, String)> {
    let old = regex("^(docs/adr/|CHANGELOG)");
    let docs = files().into_iter().filter(|file| file.ends_with(".md") && !old.is_match(file));
    docs.map(|file| (file.clone(), read(file))).collect()
}

/// `*` matches everything, also folders.
fn glob(pattern: &str) -> Regex {
    regex(&format!("^{}$", regex::escape(pattern).replace(r"\*", ".*")))
}

/// The public fields of a struct as in JSON.
fn fields(source: &str, name: &str) -> Vec<String> {
    let body = source.split_once(&format!("\npub struct {name} {{\n")).expect("the struct").1;
    let body = body.split_once("\n}").expect("its end").0;
    let camel = |name: &str| {
        let mut words = name.split('_');
        let first = words.next().unwrap().to_string();
        words.fold(first, |all, word| all + &word[..1].to_uppercase() + &word[1..])
    };
    all(r"(?m)^    pub (\w+):", body).into_iter().map(camel).collect()
}

/// The first column of the table with this heading, and the text after it.
fn table<'a>(text: &'a str, heading: &str) -> (Vec<&'a str>, &'a str) {
    let (_, rest) = text.split_once(heading).unwrap_or_else(|| panic!("no table {heading}"));
    let (table, rest) = rest.split_once("\n\n").expect("text after the table");
    (
        all(r"(?m)^\| `?([^|`]+?)`? \|", table)
            .into_iter()
            .filter(|r| !r.starts_with("---"))
            .collect(),
        rest,
    )
}

#[test]
fn paths_exist() {
    // Those in code spans. rumdl checks the links.
    let paths = paths();
    let tops: BTreeSet<&str> =
        paths.iter().filter_map(|path| Some(path.split_once('/')?.0)).collect();
    let line = regex(r":\d+$");
    let variable = regex(r"\{[^}]*\}|<[^>]*>");
    let mut seen = 0;
    for (doc, text) in docs() {
        for word in all(r"`([^`\n]+)`", &text).iter().flat_map(|code| code.split_whitespace()) {
            let path = line.replace(word.trim_end_matches([':', ',']), "");
            let path = path.trim_end_matches('/').trim_start_matches("./");
            if path.split_once('/').is_some_and(|(top, _)| tops.contains(top)) {
                let pattern = glob(&variable.replace_all(path, "*"));
                assert!(paths.iter().any(|path| pattern.is_match(path)), "{doc}: {path}");
                seen += 1;
            }
        }
    }
    assert!(seen > 50);
}

#[test]
fn every_page_is_linked() {
    let readme = read("README.md");
    let page = regex(r"^docs/(guide/)?[^/]+\.md$");
    for page in files().iter().filter(|file| page.is_match(file)) {
        assert!(readme.contains(&format!("]({page})")), "README.md has no link to {page}");
        assert!(
            regex(r"\]\((\.\./)+README\.md").is_match(&read(page)),
            "{page} has no link back"
        );
    }
}

#[test]
fn claude_knows_the_folders() {
    let known = read("CLAUDE.md");
    for file in files().iter().filter(|file| !file.starts_with('.')) {
        if let Some((folder, _)) = file.split_once('/') {
            assert!(known.contains(&format!("`{folder}/`")), "{folder}");
        }
    }
}

#[test]
fn rules_are_about_files() {
    let files = files();
    let mut seen = 0;
    for rule in files.iter().filter(|file| file.starts_with(".claude/rules/")) {
        let text = read(rule);
        for pattern in all(r#"(?m)^  - "(.*)"$"#, text.split("---").nth(1).expect("a header")) {
            let glob = glob(pattern);
            assert!(files.iter().any(|file| glob.is_match(file)), "{rule}: {pattern}");
            seen += 1;
        }
    }
    assert!(seen > 3);
}

#[test]
fn recipes_exist() {
    let justfile = read("justfile");
    let recipes: BTreeSet<&str> =
        all(r"(?m)^([a-z][\w-]*)\b[^\n=]*:", &justfile).into_iter().collect();
    let name = regex("^[a-z][a-z-]*$");
    let mut found = Names::new();
    for (_, text) in docs() {
        for words in all(r"(?m)(?:`|^)just ([^`\n]*)", &text) {
            let names = words.split_whitespace().take_while(|word| name.is_match(word));
            found.extend(names.map(String::from));
        }
    }
    assert!(["ci", "lint-md"].iter().all(|recipe| found.contains(*recipe)));
    let unknown: Vec<_> = found.iter().filter(|r| !recipes.contains(r.as_str())).collect();
    assert!(unknown.is_empty(), "{unknown:?}");
}

#[test]
fn the_table_of_jobs() {
    let plain = |name: &str| regex(r" \(.*\)$").replace(name, "").into_owned();
    let jobs = crate::workflows::jobs("ci.yml");
    let mut names: Names =
        jobs.iter().map(|(_, text)| plain(all("    name: (.*)", text)[0])).collect();
    for unlisted in ["Select jobs", "Report the failure"] {
        assert!(names.remove(unlisted));
    }
    let docs = read("docs/DEVELOPMENT.md");
    let (rows, _) = table(&docs, "| Job | Runs |\n");
    assert_eq!(rows.into_iter().map(plain).collect::<Names>(), names);
}

#[test]
fn versions_of_fedora_and_gnome() {
    let (ci, readme) = (read(".github/workflows/ci.yml"), read("README.md"));
    let releases = all(r"fedora: \[(.*)\]", &ci)[0];
    assert!(read("docs/DEVELOPMENT.md").contains(&format!("`fedora: [{releases}]`")));
    let oldest = releases.split(", ").min().unwrap();
    assert!(readme.contains(&format!("Fedora {oldest}+")));

    let metadata: Value = serde_json::from_str(&read("gnome-extension/metadata.json")).unwrap();
    let versions = metadata["shell-version"].as_array().unwrap().iter();
    let versions: Vec<&str> = versions.map(|version| version.as_str().unwrap()).collect();
    assert!(readme.contains(&format!("GNOME {} on Wayland", versions.join(" or "))));
}

#[test]
fn options_of_the_configuration() {
    let (source, docs) = (read("app/src/config/mod.rs"), read("docs/guide/configuration.md"));
    let mut options: Names = fields(&source, "AppConfig").into_iter().collect();
    for (group, name) in [("theme", "ThemeConfig"), ("mouse", "MouseConfig")] {
        assert!(options.remove(group));
        options.extend(fields(&source, name).iter().map(|field| format!("{group}.{field}")));
    }
    let (rows, after) = table(&docs, "| Option | Type | Default | Description |\n");
    let after = after.split("\n\n").next().unwrap();
    assert!(IGNORED.iter().all(|option| after.contains(&format!("`{option}`"))));
    assert_eq!(options, rows.into_iter().chain(IGNORED).map(String::from).collect());
}

/// The shortcuts in the code, as the docs write them: `<Control>d` is `Ctrl+D`.
fn shortcuts() -> Names {
    let files = files();
    let files = files.iter().filter(|file| file.starts_with("app/src/ui/"));
    let code: String = files.map(read).collect();
    let key = regex(r"^(<(Control|Shift|Alt)>)+\w+$|^(F\d+|Delete|Menu)$");
    let literals = all(r#""([^"\n]*)""#, &code).into_iter().flat_map(str::split_whitespace);
    let keys = literals.filter(|word| key.is_match(word)).map(|word| {
        let (modifiers, key) = word.rsplit_once('>').unwrap_or(("", word));
        let key = match key {
            "comma" => ",".to_string(),
            "question" => "?".to_string(),
            key => key[..1].to_uppercase() + &key[1..],
        };
        modifiers.replace("Control", "Ctrl").replace('<', "").replace('>', "+")
            + if modifiers.is_empty() { "" } else { "+" }
            + &key
    });
    keys.collect()
}

#[test]
fn keys_exist() {
    let shortcuts = shortcuts();
    assert!(["Ctrl+D", "Ctrl+?", "Shift+F10", "F2"]
        .iter()
        .all(|key| shortcuts.contains(*key)));
    // A single letter, too: what was a key once stays in a sentence.
    let key = r"(?:\*\*|`)((?:(?:Ctrl|Shift|Alt)\+)+[^\s*`]+|F\d+|[A-Z])(?:\*\*|`)";
    for (doc, text) in docs().into_iter().filter(|(doc, _)| !doc.starts_with(".claude/")) {
        for key in all(key, &text) {
            assert!(shortcuts.contains(key) || OTHER_KEYS.contains(&key), "{doc}: {key}");
        }
    }
    let usage = read("docs/guide/usage.md");
    for key in shortcuts {
        assert!(usage.contains(&format!("**{key}**")), "docs/guide/usage.md lacks {key}");
    }
}

#[test]
fn items_of_the_launcher() {
    let code = read("app/src/launcher/mod.rs");
    let kinds = code.split_once("\npub enum NodeKind {\n").expect("the enum").1;
    let kinds = kinds.split_once("\n}").expect("its end").0;
    let mut kinds: Names =
        all(r"(?m)^    ([A-Z]\w+)", kinds).into_iter().map(str::to_lowercase).collect();
    assert!(kinds.remove("raw"));
    let guide = read("docs/guide/launcher-config.md");
    let (_, types) = guide.split_once("\n## Item Types\n").expect("the section");
    let types = types.split("\n## ").next().unwrap().split_once("\n| ---").expect("the table").1;
    let rows = all(r"(?m)^\| `(\w+)` +\|", types);
    assert_eq!(rows.into_iter().map(String::from).collect::<Names>(), kinds);
}

#[test]
fn variables_of_the_environment() {
    let code = output("git", &["grep", "-hoE", "UTI_[A-Z_]+", "--", ":!*.md"]);
    let known: BTreeSet<&str> = code.lines().collect();
    for (doc, text) in docs() {
        for name in all("(UTI_[A-Z_]+)", &text) {
            assert!(known.contains(name), "{doc}: {name}");
        }
    }
}
