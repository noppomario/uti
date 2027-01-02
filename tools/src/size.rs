//! A test that no Rust file grows until nobody finds anything in it (ADR-066).

use crate::{output, read};

/// Lines of a file without its unit tests.
const LIMIT: usize = 800;

fn lines(source: &str) -> usize {
    let code = source.split("\n#[cfg(test)]\nmod tests {").next().unwrap();
    code.trim_end().lines().count()
}

#[test]
fn files_are_not_too_long() {
    let files = output("git", &["ls-files", "--cached", "--others", "--exclude-standard", "*.rs"]);
    let long: Vec<String> = files
        .lines()
        // One that was just deleted is still in the index.
        .filter(|file| crate::root().join(file).exists())
        .map(|file| (file, lines(&read(file))))
        .filter(|(_, lines)| *lines > LIMIT)
        .map(|(file, lines)| format!("{file}: {lines}"))
        .collect();
    assert!(
        long.is_empty(),
        "more than {LIMIT} lines without the unit tests: {long:?}. Split by subject \
         (.claude/rules/structure.md); do not raise the limit"
    );
}

#[test]
fn unit_tests_do_not_count() {
    assert_eq!(lines("a\nb\n\n#[cfg(test)]\nmod tests {\n    c\n}\n"), 2);
    assert_eq!(lines("#[cfg(test)]\nmod docs;\na\n"), 3);
}
