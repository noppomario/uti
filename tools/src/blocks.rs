//! The command blocks of README.md and what `tools/readme/blocks.toml` does
//! with them.

use crate::{read as file, regex};
use std::collections::BTreeMap;
use toml::Value;

const SHELLS: &[&str] = &["bash", "sh", "shell", "console", "powershell"];

/// The heading or summary above a block, and its number there.
type Key = (String, i64);

/// The commands of each block of a shell.
pub fn read(text: &str) -> BTreeMap<Key, String> {
    let heading = regex(r"^#+ (.*)|^<summary>(.*)</summary>");
    // The headings have an emoji.
    let decoration = regex(r"<[^>]*>|^[^\p{L}\d`]+");
    let mut blocks = BTreeMap::new();
    let (mut title, mut count) = (String::new(), 0);
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        if let Some(language) = line.strip_prefix("```") {
            let commands = lines.by_ref().take_while(|line| !line.starts_with("```"));
            let commands: String = commands.flat_map(|line| [line, "\n"]).collect();
            if SHELLS.contains(&language.trim()) {
                count += 1;
                blocks.insert((title.clone(), count), commands);
            }
        } else if let Some(found) = heading.captures(line) {
            let text = found.get(1).or(found.get(2)).expect("a title").as_str();
            (title, count) = (decoration.replace_all(text, "").trim().to_string(), 0);
        }
    }
    blocks
}

fn entries() -> Vec<(Key, Value)> {
    let raw: toml::Table = file("tools/readme/blocks.toml").parse().expect("blocks.toml");
    let entries = raw["blocks"].as_array().expect("blocks").iter();
    let number = |e: &Value| e.get("number").map_or(1, |n| n.as_integer().expect("a number"));
    entries
        .map(|e| ((e["block"].as_str().expect("a block").to_string(), number(e)), e.clone()))
        .collect()
}

/// The step and key of each block that `system` runs, in order.
fn steps(system: &str) -> Vec<(String, Key)> {
    let runs = |entry: &Value| {
        let on = entry.get("on").and_then(Value::as_array);
        on.is_some_and(|on| on.iter().any(|s| s.as_str() == Some(system)))
    };
    let entries = entries().into_iter().filter(|(_, entry)| runs(entry));
    entries
        .map(|(key, e)| (e["step"].as_str().expect("a step").to_string(), key))
        .collect()
}

/// Prints the steps of `system`; whether it has some.
pub fn list(system: &str) -> bool {
    let steps = steps(system);
    steps.iter().for_each(|(step, _)| println!("{step}"));
    !steps.is_empty()
}

/// Prints the commands of one step; whether there is one.
pub fn show(system: &str, step: &str) -> bool {
    let key = steps(system).into_iter().find(|(name, _)| name == step);
    let commands = key.and_then(|(_, key)| read(&file("README.md")).remove(&key));
    commands.inspect(|commands| print!("{commands}")).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn blocks_of_a_text() {
        let text = "## \u{1f680} Start\n```bash\na\n# b\n```\n```json\n{}\n```\n```bash\nc\n```\n\
            <summary><strong>More</strong></summary>\n```powershell\nd\n```\n";
        let expected = [("Start", 1, "a\n# b\n"), ("Start", 2, "c\n"), ("More", 1, "d\n")]
            .map(|(title, n, commands)| ((title.to_string(), n), commands.to_string()));
        assert_eq!(read(text), BTreeMap::from(expected));
    }

    #[test]
    fn every_block_is_run_or_has_a_reason() {
        let entries = entries();
        let keys: BTreeSet<Key> = entries.iter().map(|(key, _)| key.clone()).collect();
        assert_eq!(read(&file("README.md")).into_keys().collect::<BTreeSet<_>>(), keys);
        assert_eq!(entries.len(), keys.len(), "one entry each");
        for (key, entry) in entries {
            assert_ne!(entry.get("skip").is_some(), entry.get("on").is_some(), "{key:?}");
        }
    }

    #[test]
    fn a_system_has_each_step_once() {
        for system in ["fedora", "ubuntu", "arch"] {
            let steps = steps(system);
            let names: BTreeSet<&str> = steps.iter().map(|(step, _)| step.as_str()).collect();
            assert_eq!(names.len(), steps.len(), "{system}");
            assert!(BTreeSet::from(["script", "remove", "manual"]).is_subset(&names));
        }
    }
}
