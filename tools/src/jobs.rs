//! Which jobs of `ci.yml` a change needs, and whether they all passed.

use crate::spec::Spec;
use crate::{blocks, output, regex, words};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::env;

pub type Names = BTreeSet<&'static str>;

const RAWHIDE: &str = "rawhide";
const GNOME: &[&str] = &["gnome", "fedora44"];
/// Environments of the job "desktop". Rawhide only tells early what the next
/// GNOME breaks: weekly and manual runs.
pub const DESKTOPS: &[&str] = &["gnome", "fedora44", "kwin", "sway", "hyprland"];
const UBUNTU: &[&str] = &["deb", "ubuntu-desktop"];
const WINDOWS: &[&str] = &["windows-test", "windows", "windows-desktop"];
const RUST: &[&str] = &["rust", "mutants"];
/// The commands of README.md, with the packages that they need.
const INSTALL: &[&str] =
    &["install-fedora", "package", "install-ubuntu", "deb", "install-arch", "arch"];
/// What builds the packages: enough where only words for people change in one.
const BUILDS: &[&str] = &["package", "deb", "ppa", "arch", "winget", "windows"];
/// Every change: they take seconds.
pub const ALWAYS: &[&str] = &["changes", "lint"];
/// On pull requests only for a change of the check itself: what they check
/// changes without a change here.
const WEEKLY: &[&str] = &[RAWHIDE, "stores"];

/// The jobs that write the caches which pull requests reuse: rust-cache and GTK.
const CACHES: &[&str] = &["rust", "deb", "package", "arch", "windows-test", "windows"];
const CACHED: &str = r"^((.*/)?Cargo\.(toml|lock)$|rust-toolchain\.toml$|\.github/(workflows/(ci|build-\w+)\.yml|actions/))";

/// The first pattern that matches the start of a file's path says what checks
/// it. A file without one gets everything.
pub const RULES: &[(&str, &[&[&str]])] = &[
    (
        r"README\.md$|install\.sh$|tools/readme/|\.github/workflows/install\.yml$",
        &[INSTALL],
    ),
    (
        r"docs/|\.claude/|[^/]+\.md$|\.(gitignore|editorconfig|markdownlint\.json)$|lefthook\.yml$",
        &[],
    ),
    (
        r"\.github/(dependabot|workflows/codeql)\.yml$|app/run-dev\.sh$|tools/biome\.json$",
        &[],
    ),
    (r"tools/src/stores\.rs$", &[&["rust", "stores"]]),
    (r"\.cargo/mutants\.toml$", &[&["mutants"]]),
    (r"PSScriptAnalyzerSettings\.psd1$", &[&["windows-test"]]),
    // Logic without GTK: changed in places to see a test fail.
    (
        r"(app/src/state|core/src)/",
        &[RUST, &["install-ubuntu"], DESKTOPS, UBUNTU, WINDOWS],
    ),
    // The app: files that only one system compiles, then the rest.
    (
        r"app/src/(desktop/windows/|sys/\w+/windows\.rs$)|app/data/windows\.css$",
        &[&["rust"], WINDOWS],
    ),
    (
        r"app/src/(desktop/(wayland/|gnome\.rs$)|sys/\w+/linux\.rs$)",
        &[&["rust", "install-ubuntu"], DESKTOPS, UBUNTU],
    ),
    // Linux only, and read by uti on no system: the desktops use a build that
    // is not installed, except on Ubuntu.
    (r"app/packaging/(io\.|LICENSE)", &[INSTALL, UBUNTU]),
    (r"app/packaging/", &[INSTALL, DESKTOPS, UBUNTU, WINDOWS]),
    (r"app/(src|data)/", &[&["rust", "install-ubuntu"], DESKTOPS, UBUNTU, WINDOWS]),
    (r"daemon/(systemd|udev)/", &[INSTALL, UBUNTU]),
    (r"daemon/src/", &[&["rust", "install-ubuntu"], DESKTOPS, UBUNTU]),
    (r"(rustfmt|deny)\.toml$", &[RUST]),
    (
        r"gnome-extension/(extension\.js|biome\.json)$",
        &[&["install-ubuntu"], GNOME, UBUNTU],
    ),
    (r"gnome-extension/", &[INSTALL, GNOME, UBUNTU]),
    // Packages. What a release attaches needs "windows" and "deb": together
    // they select the rehearsal.
    (r"packaging/(aur|obs)/", &[&["arch", "install-arch"]]),
    (r"packaging/deb/", &[&["install-ubuntu", "windows", "ppa"], UBUNTU]),
    (r"packaging/vendor-source\.sh$", &[&["arch", "install-arch", "ppa"]]),
    (
        r"packaging/(uti\.spec|make-srpm\.sh)$|\.copr/",
        &[&["package", "install-fedora"]],
    ),
    (r"packaging/windows/|\.github/actions/windows-gtk/", &[&["deb"], WINDOWS]),
    (r"packaging/scoop/", &[&["deb", "windows"]]),
    (r"packaging/winget/.*\.ps1$", &[&["winget", "windows-test"]]),
    (r"packaging/winget/", &[&["winget"]]),
    (
        r"\.github/workflows/(release|build-(windows|deb))\.yml$|tools/src/release\.rs$",
        &[&["rust"], UBUNTU, WINDOWS],
    ),
    (r"LICENSE$", &[&["package", "arch", "deb", "windows"]]),
    // The end-to-end checks.
    (r"tools/e2e/.*\.ps1$", &[WINDOWS]),
    (r"tools/e2e/.*\.js$", &[DESKTOPS, UBUNTU]),
    (r"e2e/src/(main|(run_)?windows)\.rs$", &[&["rust"], WINDOWS]),
    (r"e2e/(src/linux\.rs$|protocols/)", &[&["rust"], DESKTOPS, UBUNTU]),
    (r"e2e/", &[&["rust", "windows", "windows-desktop"], DESKTOPS, UBUNTU]),
    // Also the packages of the Rust jobs (images.rs).
    (r"tools/e2e/setup\.sh$", &[RUST, DESKTOPS, UBUNTU]),
    (r"tools/e2e/.*\.sh$", &[DESKTOPS, UBUNTU]),
    (r"tools/e2e/", &[&["rust", "windows", "windows-desktop"], DESKTOPS, UBUNTU]),
];

/// The names in all `groups`.
pub fn union(groups: &[&[&'static str]]) -> Names {
    groups.concat().into_iter().collect()
}

pub fn everything() -> Names {
    union(&[RUST, DESKTOPS, UBUNTU, WINDOWS, INSTALL, &["ppa", "winget"]])
}

pub fn everything_weekly() -> Names {
    &everything() | &union(&[WEEKLY])
}

/// The number of the rule for `file`.
fn rule(file: &str) -> Option<usize> {
    RULES
        .iter()
        .position(|(pattern, _)| regex(&format!("^(?:{pattern})")).is_match(file))
}

/// What the changed `files` need: jobs and desktops.
pub fn select(files: &[&str]) -> Names {
    files
        .iter()
        .flat_map(|file| rule(file).map_or_else(everything, |r| union(RULES[r].1)))
        .collect()
}

/// What a change of nothing but the words (words.rs) in `files` needs.
fn select_builds(files: &[&str]) -> Names {
    &select(files) & &union(&[BUILDS])
}

/// `tested`: this very tree passed the merge gate already.
fn selected(event: &str, files: &[&str], tested: bool) -> Names {
    match event {
        "pull_request" => select(files),
        "push" if tested => {
            let cached = regex(CACHED);
            if files.iter().any(|file| cached.is_match(file)) {
                union(&[CACHES, DESKTOPS])
            } else {
                Names::new()
            }
        },
        "push" => everything().into_iter().filter(|name| *name != "mutants").collect(),
        _ => everything_weekly(),
    }
}

/// Runners that share the scenarios: more where only one can run at a time,
/// where everything waits for a build, and where a desktop is slow: GNOME 51
/// blurs without a graphics card. The others run some at once: one job each
/// leaves runners (20 at most) for the jobs that everything waits for.
const HYPRLAND_RUNNERS: usize = 5;
const BLUR_RUNNERS: usize = 2;
const UBUNTU_RUNNERS: usize = 2;
const WINDOWS_RUNNERS: usize = 6;

/// A row of a matrix for each of the `runners` of an environment.
fn shares(environment: &str, runners: usize) -> Vec<Value> {
    let shares = Spec::real();
    let shares = shares.shares(environment, runners).into_iter().zip(1..);
    shares
        .map(|(names, part)| json!({"part": part, "scenarios": names.join(" ")}))
        .collect()
}

/// The rows of the job "desktop".
pub fn matrix(names: &Names) -> Vec<Value> {
    let rows = |name: &&'static str| {
        let (os, desktop) = match *name {
            "hyprland" => ("arch", *name),
            "fedora44" | RAWHIDE => (*name, "gnome"),
            _ => ("fedora45", *name),
        };
        let mut rows = shares(
            desktop,
            match *name {
                "hyprland" => HYPRLAND_RUNNERS,
                "gnome" => BLUR_RUNNERS,
                _ => 1,
            },
        );
        let runners = rows.len();
        for row in &mut rows {
            row["shard"] = format!("{}/{runners}", row["part"]).into();
            row["name"] = (*name).into();
            row["os"] = os.into();
            row["desktop"] = desktop.into();
            row["image"] = format!("{os}-{desktop}").into();
        }
        rows
    };
    names.iter().filter(|name| is_desktop(name)).flat_map(rows).collect()
}

fn is_desktop(name: &str) -> bool {
    DESKTOPS.contains(&name) || name == RAWHIDE
}

/// Ids of the jobs in `ci.yml` that run for `names`.
pub fn jobs(names: &Names) -> Names {
    let mut found: Names = names.iter().copied().filter(|name| !is_desktop(name)).collect();
    found.extend(ALWAYS);
    if names.iter().any(|name| is_desktop(name)) {
        found.insert("desktop");
    }
    if ["desktop", "ubuntu-desktop", "windows-desktop"]
        .iter()
        .any(|job| found.contains(job))
    {
        found.insert("results");
    }
    if found.contains("windows") && found.contains("deb") {
        found.insert("release");
    }
    found
}

/// Whether README.md has the command blocks it had before: only words changed.
fn same_commands() -> bool {
    let blocks =
        |commit: &str| blocks::read(&output("git", &["show", &format!("{commit}:README.md")]));
    blocks("HEAD^1") == blocks("HEAD")
}

/// Prints the outputs of the job "changes": jobs, and the rows of matrices.
pub fn print_selected() {
    let event = env::var("EVENT").expect("EVENT");
    let (mut files, mut tested) = (String::new(), false);
    if event == "pull_request" || event == "push" {
        // Of a pull request GitHub checks out the merge with its base. Without
        // renames: both the old and the new path count.
        files = output("git", &["diff", "--name-only", "--no-renames", "-z", "HEAD^1", "HEAD"]);
        // A branch that had everything of main: its checks were of this tree.
        let parents = output("git", &["log", "-1", "--format=%P"]);
        tested = parents.split_whitespace().count() == 2
            && output("git", &["diff", "--name-only", "HEAD^2", "HEAD"]).is_empty();
    }
    let files: Vec<&str> = (files.split_terminator('\0'))
        .filter(|file| *file != "README.md" || !same_commands())
        .collect();
    let (worded, files): (Vec<&str>, Vec<&str>) = files
        .iter()
        .partition(|file| event == "pull_request" && words::only(file, "HEAD^1", "HEAD"));
    let names = &selected(&event, &files, tested) | &select_builds(&worded);
    println!("jobs={}", json!(jobs(&names)));
    println!("desktops={}", json!(matrix(&names)));
    println!("ubuntu={}", json!(shares("ubuntu", UBUNTU_RUNNERS)));
    println!("windows={}", json!(shares("windows", WINDOWS_RUNNERS)));
}

/// Why the merge gate stays closed, given the context `needs`.
fn problems(needs: &Value) -> Vec<String> {
    let result = |job: &str| needs[job]["result"].as_str().unwrap_or("not in the gate");
    if result("changes") != "success" {
        return vec![format!("changes: {}", result("changes"))];
    }
    let expected = needs["changes"]["outputs"]["jobs"].as_str().expect("the selected jobs");
    let expected: Vec<String> = serde_json::from_str(expected).expect("a list of jobs");
    let other = needs.as_object().expect("jobs").keys().filter(|job| !expected.contains(job));
    (expected.iter().filter(|job| result(job) != "success"))
        .chain(other.filter(|job| !["success", "skipped"].contains(&result(job))))
        .map(|job| format!("{job}: {}", result(job)))
        .collect()
}

/// The merge gate: whether every selected job passed and nothing else was
/// skipped, given `toJSON(needs)`.
pub fn gate(needs: &str) -> bool {
    let needs: Value = serde_json::from_str(needs).expect("JSON");
    for (job, need) in needs.as_object().expect("jobs") {
        println!("{:10} {job}", need["result"].as_str().unwrap_or_default());
    }
    crate::report(&problems(&needs))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn has(names: &Names, all: &[&str]) -> bool {
        all.iter().all(|name| names.contains(name))
    }

    #[test]
    fn docs_need_only_what_always_runs() {
        assert_eq!(jobs(&select(&["CHANGELOG.md", "docs/adr/records.md"])), union(&[ALWAYS]));
    }

    #[test]
    fn an_unknown_file_needs_everything() {
        for file in ["new/thing.txt", ".github/workflows/ci.yml", "Cargo.lock", "tools/src/jobs.rs"]
        {
            assert_eq!(select(&["CHANGELOG.md", file]), everything(), "{file}");
        }
    }

    #[test]
    fn the_readme_is_tried_where_its_commands_changed() {
        assert!(has(
            &select(&["README.md"]),
            &["install-fedora", "install-ubuntu", "install-arch"]
        ));
        assert!(has(&select(&["install.sh"]), &["install-ubuntu"]));
    }

    #[test]
    fn files_of_one_system() {
        let windows = jobs(&select(&["app/src/sys/fs/windows.rs"]));
        assert!(has(&windows, &["windows-desktop", "results"]));
        assert!(!windows.contains("desktop"));
        assert!(!select(&["app/src/desktop/wayland/sway.rs"]).contains("windows"));
        assert!(has(&select(&["app/src/sys/fs/mod.rs"]), &["sway", "windows", "ubuntu-desktop"]));
    }

    #[test]
    fn the_daemon_is_used_on_every_desktop() {
        assert!(has(&select(&["daemon/src/main.rs"]), DESKTOPS));
    }

    #[test]
    fn the_scoop_manifest_is_part_of_the_windows_build() {
        assert!(select(&["packaging/scoop/uti.json"]).contains("windows"));
    }

    #[test]
    fn a_description_needs_the_packages_that_have_it() {
        let metainfo = "app/packaging/io.github.noppomario.uti.metainfo.xml";
        let whole = select(&[metainfo]);
        assert!(has(&whole, &["install-fedora", "ubuntu-desktop"]));
        assert!(!whole.contains("gnome") && !whole.contains("windows"));
        assert_eq!(select_builds(&[metainfo]), Names::from(["arch", "deb", "package"]));
        for (path, _) in words::WORDS {
            let files = output("git", &["ls-files"]);
            let file = files.lines().find(|file| regex(path).is_match(file)).expect(path);
            assert!(!select_builds(&[file]).is_empty(), "{file}");
        }
    }

    #[test]
    fn a_weekly_check_runs_when_it_changes() {
        assert!(jobs(&select(&["tools/src/stores.rs"])).contains("stores"));
    }

    #[test]
    fn every_rule_is_about_a_file() {
        let files = output("git", &["ls-files"]);
        let used: BTreeSet<usize> = files.lines().filter_map(rule).collect();
        let unused = (0..RULES.len()).filter(|r| !used.contains(r)).map(|r| RULES[r].0);
        assert_eq!(unused.collect::<Vec<_>>(), [""; 0]);
    }

    #[test]
    fn main_is_not_checked_twice() {
        assert_eq!(selected("push", &["app/src/ui.rs"], true), Names::new());
        let again = selected("push", &["app/src/ui.rs"], false);
        assert_eq!(&everything() - &again, Names::from(["mutants"]));
        assert_eq!(selected("push", &["Cargo.lock"], true), union(&[CACHES, DESKTOPS]));
        assert!(has(
            &selected("workflow_dispatch", &[], false),
            &["rawhide", "stores", "mutants"]
        ));
    }

    #[test]
    fn rows_of_the_desktops() {
        let rows = matrix(&Names::from(["fedora44", "rust"]));
        let [row] = &rows[..] else { panic!("one row") };
        for (key, value) in [
            ("name", "fedora44"),
            ("desktop", "gnome"),
            ("os", "fedora44"),
            ("image", "fedora44-gnome"),
            ("shard", "1/1"),
        ] {
            assert_eq!(row[key], value);
        }
        let scenarios = Spec::real().scenarios("gnome").len();
        assert_eq!(row["scenarios"].as_str().unwrap().split(' ').count(), scenarios);
        let rows = matrix(&Names::from(["hyprland", "kwin"]));
        assert_eq!(rows.len(), 6);
        assert_eq!(rows[4]["image"], "arch-hyprland");
        assert_eq!(rows[4]["shard"], "5/5");
        assert_eq!(rows[5]["image"], "fedora45-kwin");
    }

    fn found(results: &[(&str, &str)], expected: &[&str]) -> Vec<String> {
        let outputs = json!({"jobs": json!(expected).to_string()});
        let mut needs = json!({"changes": {"result": "success", "outputs": outputs}});
        for (job, result) in results {
            needs[*job] = json!({"result": result, "outputs": {}});
        }
        problems(&needs)
    }

    #[test]
    fn open_when_the_selected_jobs_passed() {
        let good = [("lint", "success"), ("rust", "skipped")];
        assert_eq!(found(&good, &["changes", "lint"]), [""; 0]);
    }

    #[test]
    fn closed_when_a_selected_job_did_not_run() {
        assert_eq!(found(&[("rust", "skipped")], &["rust"]), ["rust: skipped"]);
        assert_eq!(found(&[], &["rust"]), ["rust: not in the gate"]);
    }

    #[test]
    fn closed_on_failures() {
        for result in ["failure", "cancelled"] {
            assert_eq!(found(&[("rust", result)], &["rust"]).len(), 1);
            assert_eq!(found(&[("rust", result)], &[]).len(), 1);
        }
        assert_eq!(problems(&json!({"changes": {"result": "failure"}})).len(), 1);
    }

    #[test]
    fn the_caches_are_written_by_the_jobs_that_run_for_them() {
        let ci = crate::workflows::jobs("ci.yml");
        let writes = |text: &str| text.contains("save-if: ${{ github.ref == 'refs/heads/main'");
        let mut writers = BTreeSet::new();
        for (job, text) in &ci {
            let called = crate::all(r"uses: \./\.github/workflows/([\w-]+\.yml)", text);
            let called = called.iter().flat_map(|file| crate::workflows::jobs(file));
            if writes(text) || called.into_iter().any(|(_, text)| writes(&text)) {
                writers.insert(job.as_str());
            }
        }
        let expected = jobs(&union(&[CACHES, DESKTOPS]));
        let other = ["changes", "lint", "results", "release"];
        assert!(writers.into_iter().eq(expected.into_iter().filter(|j| !other.contains(j))));
    }
}
