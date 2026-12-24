//! `tools/e2e/spec.toml`: the features and where each one counts.

use crate::{read, regex, root};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use toml::{Table, Value};

/// Entries by key, in the order of the file.
type Texts = Vec<(String, String)>;

pub struct Spec {
    /// Titles by name.
    pub environments: Texts,
    /// What works, by `scenario.feature`.
    pub features: Texts,
    pub unchecked: BTreeMap<String, Texts>,
    pub places: BTreeMap<String, Vec<String>>,
    pub seconds: BTreeMap<String, i64>,
    operations: Texts,
    unused: Texts,
}

fn table(value: Option<Value>) -> Table {
    value.map_or_else(Table::new, |v| v.try_into().expect("a table"))
}

fn texts(table: Table) -> Texts {
    let text = |v: Value| v.as_str().expect("a text").to_string();
    table.into_iter().map(|(k, v)| (k, text(v))).collect()
}

fn has(texts: &Texts, key: &str) -> bool {
    texts.iter().any(|(k, _)| k == key)
}

impl Spec {
    pub fn real() -> Self {
        Self::new(&read("tools/e2e/spec.toml"))
    }

    pub fn new(text: &str) -> Self {
        let raw: Table = text.parse().unwrap_or_else(|e| panic!("spec.toml: {e}"));
        let take = |name: &str| table(raw.get(name).cloned());
        let own = ["environments", "unchecked", "where", "seconds", "operations", "unused"];
        let features = (raw.iter().filter(|(scenario, _)| !own.contains(&scenario.as_str())))
            .flat_map(|(scenario, keys)| {
                let keys = texts(table(Some(keys.clone())));
                keys.into_iter().map(move |(key, text)| (format!("{scenario}.{key}"), text))
            })
            .collect();
        let spec = Self {
            features,
            environments: texts(take("environments")),
            unchecked: (take("unchecked").into_iter())
                .map(|(name, reasons)| (name, texts(table(Some(reasons)))))
                .collect(),
            places: (take("where").into_iter())
                .map(|(name, places)| (name, places.try_into().expect("environments")))
                .collect(),
            seconds: (take("seconds").into_iter())
                .map(|(name, seconds)| (name, seconds.as_integer().expect("seconds")))
                .collect(),
            operations: texts(take("operations")),
            unused: texts(take("unused")),
        };
        for (environment, reasons) in &spec.unchecked {
            let known = has(&spec.environments, environment)
                && reasons.iter().all(|(feature, _)| has(&spec.features, feature));
            assert!(known, "spec.toml: [unchecked.{environment}] names what does not exist");
        }
        spec
    }

    pub fn title<'a>(&'a self, environment: &str) -> &'a str {
        let found = self.environments.iter().find(|(name, _)| name == environment);
        found.map_or("", |(_, title)| title)
    }

    /// Names of the scenarios that run in `environment`.
    pub fn scenarios(&self, environment: &str) -> Vec<&str> {
        let mut found: Vec<&str> = vec![];
        for (feature, _) in &self.features {
            let name = scenario(feature);
            let here = self.places.get(name).is_none_or(|p| p.iter().any(|p| p == environment));
            if here && !found.contains(&name) {
                found.push(name);
            }
        }
        found
    }

    /// The scenarios for each of so many runners that share the work: the
    /// longest first, each to the runner with the least so far.
    pub fn shares(&self, environment: &str, runners: usize) -> Vec<Vec<&str>> {
        let mut shares = vec![(0, vec![]); runners];
        let mut scenarios = self.scenarios(environment);
        scenarios.sort_by_key(|name| -self.seconds[*name]);
        for name in scenarios {
            let least = shares.iter_mut().min_by_key(|(seconds, _)| *seconds).expect("a runner");
            least.0 += self.seconds[name];
            least.1.push(name);
        }
        shares.into_iter().map(|(_, names)| names).collect()
    }

    pub fn is_feature(&self, name: &str) -> bool {
        has(&self.features, name)
    }

    /// Whether `feature` does not have to work in `environment`, with a reason.
    pub fn is_unchecked(&self, environment: &str, feature: &str) -> bool {
        self.unchecked.get(environment).is_some_and(|reasons| has(reasons, feature))
    }

    /// The features that have to work in `environment`.
    pub fn required(&self, environment: &str) -> Vec<&str> {
        let scenarios = self.scenarios(environment);
        (self.features.iter().map(|(feature, _)| feature.as_str()))
            .filter(|f| scenarios.contains(&scenario(f)) && !self.is_unchecked(environment, f))
            .collect()
    }

    /// Operations of the app that wrote no line to its `logs` though no reason
    /// is given, and reasons for what does not exist, each with what is wrong.
    pub fn idle(&self, root: &Path, logs: &[PathBuf]) -> Vec<(String, &'static str)> {
        let mut names: Vec<(String, String)> = vec![];
        for (prefix, place) in &self.operations {
            let (file, name) = place.split_once(' ').expect("a file and an enum");
            let source =
                fs::read_to_string(root.join(file)).unwrap_or_else(|e| panic!("{file}: {e}"));
            for variant in variants(&source, name) {
                names.push((format!("{name}.{variant}"), format!("{prefix}{variant}")));
            }
        }
        // The texts up to the end of a word after each prefix.
        let mut used = BTreeSet::new();
        for log in logs {
            let log = String::from_utf8_lossy(&fs::read(log).expect("a log")).into_owned();
            for line in log.lines().filter_map(|line| line.strip_prefix("DEBUG ")) {
                for (prefix, _) in &self.operations {
                    if let Some(rest) = line.strip_prefix(prefix.as_str()) {
                        let word = rest.find(|c: char| !c.is_alphanumeric() && c != '_');
                        used.insert(format!("{prefix}{}", &rest[..word.unwrap_or(rest.len())]));
                    }
                }
            }
        }
        let idle = (names.iter())
            .filter(|(name, start)| !used.contains(start) && !has(&self.unused, name))
            .map(|(name, _)| (name.clone(), "no scenario uses it"));
        let gone = (self.unused.iter())
            .filter(|(name, _)| !has(&names, name))
            .map(|(name, _)| (name.clone(), "[unused] names nothing"));
        idle.chain(gone).collect()
    }
}

fn scenario(feature: &str) -> &str {
    feature.split('.').next().expect("a scenario")
}

/// Names of the variants of enum `name` in Rust `source`.
fn variants(source: &str, name: &str) -> Vec<String> {
    let body = regex(&format!(r"(?ms)^pub enum {name} \{{\n(.*?)^\}}"));
    let body = body.captures(source).unwrap_or_else(|| panic!("no enum {name}"));
    crate::all(r"(?m)^    (\w+)\b", &body[1])
        .into_iter()
        .map(String::from)
        .collect()
}

/// Operations not used in any of the real `logs`.
pub fn idle(spec: &Spec, logs: &[PathBuf]) -> Vec<(String, &'static str)> {
    spec.idle(root(), logs)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPEC: &str = r#"
[operations]
"msg=" = "app.rs Msg"
"msg=Row(" = "app.rs Item"
[a]
first = "first"
[unused]
"#;
    const APP: &str = "pub enum Msg {
    /// Shows it.
    Show,
    ShowAll(bool),
    Row(Item, usize),
}
pub enum Item {
    Edit,
    Open {
        at: usize,
    },
}
";
    const LOG: &str = "DEBUG msg=Show active=true
DEBUG msg=ShowAll(true) active
DEBUG msg=Row(Edit, 1) active
";

    fn idle(reasons: &str, log: &str) -> Vec<(String, &'static str)> {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("app.rs"), APP).unwrap();
        fs::write(folder.path().join("uti.log"), log).unwrap();
        Spec::new(&format!("{SPEC}{reasons}")).idle(folder.path(), &[folder.path().join("uti.log")])
    }

    #[test]
    fn every_operation_is_used() {
        assert_eq!(idle("", &format!("{LOG}DEBUG msg=Row(Open {{ at: 1 }}, 1)\n")), []);
        assert_eq!(idle("", LOG), [("Item.Open".to_string(), "no scenario uses it")]);
        assert_eq!(idle(r#""Item.Open" = "why""#, LOG), []);
    }

    #[test]
    fn a_longer_name_is_another_operation() {
        let found = idle("", "DEBUG msg=ShowAll(true) active\n");
        assert!(found.contains(&("Msg.Show".to_string(), "no scenario uses it")));
    }

    #[test]
    fn reasons_for_what_does_not_exist() {
        let log = format!("{LOG}DEBUG msg=Row(Open {{ at: 1 }}, 1)\n");
        let found = idle("\"Msg.Show\" = \"not each time\"\n\"Msg.Gone\" = \"why\"", &log);
        assert_eq!(found, [("Msg.Gone".to_string(), "[unused] names nothing")]);
    }

    #[test]
    fn the_real_operations() {
        let found = super::idle(&Spec::real(), &[]);
        for name in
            ["Msg.Toggle", "MenuItem.Edit", "Event.Reload", "Key.Digit", "WindowCommand.Hide"]
        {
            assert!(found.iter().any(|(n, _)| n == name), "{name}");
        }
    }

    #[test]
    fn runners_share_all_scenarios_evenly() {
        let spec = Spec::real();
        for (environment, _) in &spec.environments {
            let shares = spec.shares(environment, 5);
            let (mut all, mut scenarios) = (shares.concat(), spec.scenarios(environment));
            all.sort();
            scenarios.sort();
            assert_eq!(all, scenarios);
            let times = shares.iter().map(|s| s.iter().map(|n| spec.seconds[*n]).sum::<i64>());
            let (least, most) = (times.clone().min().unwrap(), times.max().unwrap());
            assert!(most - least < 20, "{environment}: {least} to {most} s");
        }
        let scenarios: BTreeSet<_> = spec.features.iter().map(|(f, _)| scenario(f)).collect();
        assert!(spec.seconds.keys().map(String::as_str).eq(scenarios));
    }
}
