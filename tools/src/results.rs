//! Compares end-to-end results with `spec.toml`: good only if every feature
//! was checked and works in each environment, at the first try. With the
//! results of all environments also only if each operation of the app was used
//! somewhere: a new one without a scenario shows up.

use crate::spec::{idle, Spec};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// One line of a scenario: how it went, its feature and what was checked.
struct Check {
    result: String,
    feature: Option<String>,
    text: String,
}

/// The checks of all scenarios in `folder`.
fn checks(folder: &Path) -> Vec<Check> {
    let line = crate::regex(r"(?m)^(ok|FAIL|retry)\s+(?:\[([\w.-]+)\] )?(.*)$");
    let mut found = vec![];
    for path in entries(folder).iter().filter(|p| p.extension().is_some_and(|e| e == "txt")) {
        let text = String::from_utf8_lossy(&fs::read(path).expect("results")).into_owned();
        found.extend(line.captures_iter(&text).map(|c| Check {
            result: c[1].into(),
            feature: c.get(2).map(|f| f.as_str().into()),
            text: c[3].into(),
        }));
    }
    found
}

/// What is in `folder`, sorted; nothing if it does not exist.
pub fn entries(folder: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .map(|e| e.expect("an entry").path())
        .collect();
    found.sort();
    found
}

/// Why `environment` does not work completely: features and texts.
fn problems(spec: &Spec, environment: &str, checks: &[Check]) -> Vec<(String, String)> {
    let required = spec.required(environment);
    if checks.is_empty() {
        let missing = required.iter().map(|f| (f.to_string(), String::new()));
        return [("run".to_string(), "no results".to_string())]
            .into_iter()
            .chain(missing)
            .collect();
    }
    let of = |result: &'static str| checks.iter().filter(move |c| c.result == result);
    let feature = |c: &Check| c.feature.clone().unwrap_or("run".into());
    let mut found: Vec<_> = of("FAIL").map(|c| (feature(c), c.text.clone())).collect();
    // Passing alone tells a busy runner from a plain bug; neither is fine.
    found.extend(of("retry").map(|c| (feature(c), format!("failed at first: {}", c.text))));
    let tried =
        |f: &str| checks.iter().any(|c| c.result != "retry" && c.feature.as_deref() == Some(f));
    found.extend(
        required
            .iter()
            .filter(|f| !tried(f))
            .map(|f| (f.to_string(), "not checked".into())),
    );
    for check in of("ok") {
        let known = check.feature.as_deref().is_some_and(|f| spec.is_feature(f));
        let problem = (feature(check), "not in spec.toml".to_string());
        if !known && !found.contains(&problem) {
            found.push(problem);
        }
    }
    found
}

/// Prints a report in Markdown on `folder/<environment>/<scenario>.txt` and
/// `folder/<environment>/<scenario>/uti.log`; the `expected` environments have
/// to be there. Whether all is fine.
pub fn report(folder: &Path, expected: &[&str]) -> bool {
    let spec = Spec::real();
    let folders = entries(folder);
    for name in folders
        .iter()
        .filter(|p| p.is_dir())
        .map(|p| name(p))
        .chain(expected.iter().copied())
    {
        assert!(!spec.title(name).is_empty(), "not in spec.toml: {name}");
    }
    let there = |e: &str| expected.contains(&e) || folder.join(e).is_dir();
    let results: Vec<(&str, Vec<Check>)> = (spec.environments.iter().map(|(e, _)| e.as_str()))
        .filter(|e| there(e))
        .map(|e| (e, checks(&folder.join(e))))
        .collect();
    if results.is_empty() {
        println!("No desktop checks ran for this change.");
        return true;
    }
    let wrong: BTreeMap<&str, _> =
        results.iter().map(|(e, checks)| (*e, problems(&spec, e, checks))).collect();
    let fails = |e: &str, feature: &str| wrong[e].iter().any(|(f, _)| f == feature);

    println!("| | Features that work | Checks |\n| --- | --- | --- |");
    for (e, checks) in &results {
        let required = spec.required(e);
        let works = required.iter().filter(|f| !fails(e, f)).count();
        let passed = checks.iter().filter(|c| c.result == "ok").count();
        let sign = sign(wrong[e].is_empty());
        println!("| {sign} {} | {works} of {} | {passed} |", spec.title(e), required.len());
    }
    for (e, _) in &results {
        for (feature, text) in wrong[e].iter().filter(|(_, text)| !text.is_empty()) {
            let text: String = text.chars().take(300).collect();
            print!("\n- {}, **{feature}**: `{}`", spec.title(e), text.replace('`', "'"));
        }
    }
    let titles: Vec<&str> = results.iter().map(|(e, _)| spec.title(e)).collect();
    println!("\n\n<details><summary>By feature</summary>\n\n| | {} |", titles.join(" | "));
    println!("| --- |{}", " --- |".repeat(results.len()));
    for (feature, text) in &spec.features {
        let cell = |e: &str| {
            if spec.is_unchecked(e, feature) {
                "not here"
            } else if spec.required(e).contains(&feature.as_str()) {
                sign(!fails(e, feature))
            } else {
                ""
            }
        };
        let cells: Vec<&str> = results.iter().map(|(e, _)| cell(e)).collect();
        println!("| {text} | {} |", cells.join(" | "));
    }
    println!("\n</details>");
    let reasons: Vec<String> = (results.iter())
        .flat_map(|(e, _)| {
            spec.unchecked.get(*e).into_iter().flatten().map(move |(f, why)| (e, f, why))
        })
        .map(|(e, f, why)| {
            let text = &spec.features.iter().find(|(name, _)| name == f).expect("a feature").1;
            format!("- {}, {text}: {why}", spec.title(e))
        })
        .collect();
    if !reasons.is_empty() {
        println!(
            "\n<details><summary>Not checked, and why</summary>\n\n{}\n\n</details>",
            reasons.join("\n")
        );
    }
    let good = wrong.values().all(Vec::is_empty);
    print!("\nOperations of the app that no scenario uses: ");
    if spec.environments.iter().any(|(e, _)| e != "rawhide" && !there(e)) {
        println!("not looked for, as not all environments ran.");
        return good;
    }
    let logs: Vec<PathBuf> = (folders.iter().flat_map(|e| entries(e)))
        .map(|scenario| scenario.join("uti.log"))
        .filter(|log| log.exists())
        .collect();
    let idle = idle(&spec, &logs);
    println!("{}", if idle.is_empty() { "none." } else { "" });
    for (operation, text) in &idle {
        println!("\n- {} `{operation}`: {text}", sign(false));
    }
    good && idle.is_empty()
}

fn sign(good: bool) -> &'static str {
    if good {
        "\u{2705}"
    } else {
        "\u{274c}"
    }
}

/// The last part of `path`.
pub fn name(path: &Path) -> &str {
    path.file_name().and_then(|n| n.to_str()).expect("a name in UTF-8")
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPEC: &str = r#"
[environments]
one = "One"
two = "Two"
[unchecked.two]
"a.second" = "does not exist"
[where]
b = ["two"]
[a]
first = "first"
second = "second"
[b]
only = "only"
"#;

    fn found(environment: &str, text: &str) -> Vec<String> {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("a.txt"), text).unwrap();
        let found = problems(&Spec::new(SPEC), environment, &checks(folder.path()));
        found.into_iter().map(|(feature, text)| format!("{feature}: {text}")).collect()
    }

    #[test]
    fn what_has_to_work() {
        assert_eq!(Spec::new(SPEC).required("one"), ["a.first", "a.second"]);
        assert_eq!(Spec::new(SPEC).required("two"), ["a.first", "b.only"]);
    }

    #[test]
    fn everything_works() {
        assert!(found("one", "ok   [a.first] x\nok   [a.second] y\n").is_empty());
    }

    #[test]
    fn failures() {
        assert_eq!(found("one", "FAIL [a.first] x\nok   [a.second] y\n"), ["a.first: x"]);
    }

    #[test]
    fn not_checked() {
        assert_eq!(found("one", "ok   [a.first] x\n"), ["a.second: not checked"]);
    }

    #[test]
    fn not_in_the_list() {
        let good = "ok   [a.first] x\nok   [b.only] y\n";
        assert_eq!(found("two", &format!("{good}ok   [b.new] z\n")), ["b.new: not in spec.toml"]);
        assert_eq!(found("two", &format!("{good}ok   z\n")), ["run: not in spec.toml"]);
    }

    #[test]
    fn a_second_try_does_not_count() {
        let text = "ok   [a.first] x\nok   [a.second] y\nretry [a.first] x\n";
        assert_eq!(found("one", text), ["a.first: failed at first: x"]);
    }

    #[test]
    fn no_results() {
        assert!(found("one", "").contains(&"run: no results".to_string()));
    }

    #[test]
    fn the_real_list_is_valid() {
        assert!(!Spec::real().required("gnome").is_empty());
    }
}
