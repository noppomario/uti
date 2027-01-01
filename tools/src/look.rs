//! Finds the pictures of the scenario `look` that differ from those of main.
//! They show the same each time, so any other byte is a change, and only the
//! owner of the repository can say whether it is meant: until a comment of theirs
//! on the pull request approves these very pictures, the check fails. So those
//! of main are approved ones. Pictures of other scenarios are left out: there
//! the pointer moves, and a row or button is still lit, or not yet.

use crate::results::{entries, name};
use crate::spec::Spec;
use crate::{output, pipe, try_output};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::{fs, thread};

/// How far to go back in main for an environment that few changes need.
const COMMITS: &str = "-30";
/// Of the page, pictures included.
const MAX_BYTES: usize = 12_000_000;
const PICTURE: &str = ".look.png";
/// Starts the line that approves, before what [`Differences::id`] says.
const APPROVED: &str = "Look approved:";

const HEAD: &str = r#"<!DOCTYPE html>
<meta charset="utf-8"><meta name="viewport" content="width=device-width">
<title>uti: look</title><style>
body { font: 16px sans-serif; margin: 16px; background: #8a94a0; color: #000 }
section { margin-bottom: 32px }
.pair { display: flex; flex-wrap: wrap; gap: 12px; align-items: flex-start }
figure { margin: 0 } figcaption { margin: 4px 0 }
.difference { position: relative; isolation: isolate; background: #000 }
.difference img + img { position: absolute; left: 0; top: 0; mix-blend-mode: difference }
img { max-width: 100% }
</style>
"#;

/// The commits that CI tried for each one of main, given lines of a commit and
/// its parents: a merged branch, or the commit itself.
fn heads(log: &str) -> Vec<Vec<String>> {
    let heads = |line: &str| {
        let mut line = line.split_whitespace().map(String::from);
        let commit = line.next().expect("a commit");
        [commit].into_iter().chain(line.skip(1)).collect()
    };
    log.lines().map(heads).collect()
}

/// The run to take each environment from, the newest that has it, and its
/// commit. `runs`: ids of those of a commit that passed; `artifacts`: names of
/// what one left.
fn sources(
    environments: &[&str],
    tried: &[Vec<String>],
    runs: impl Fn(&str) -> Vec<String>,
    artifacts: impl Fn(&str) -> Vec<String>,
) -> BTreeMap<String, (String, String)> {
    let mut found = BTreeMap::new();
    for commit in tried.iter().flatten() {
        if found.len() == environments.len() {
            break;
        }
        for run in runs(commit) {
            for artifact in artifacts(&run) {
                let Some((name, _)) =
                    artifact.strip_prefix("results-").and_then(|name| name.rsplit_once('-'))
                else {
                    continue;
                };
                if environments.contains(&name) {
                    found.entry(name.to_string()).or_insert((run.clone(), commit.clone()));
                }
            }
        }
    }
    found
}

/// Downloads the pictures of the last commits of main that this one has, as
/// `folder/<environment>/look/*`; needs the history and `gh`.
pub fn fetch(folder: &Path, environments: &[&str]) -> bool {
    let base = output("git", &["merge-base", "origin/main", "HEAD"]);
    let base = base.trim();
    // Of main: an environment that takes no pictures any more loses them.
    let spec = Spec::new(&output("git", &["show", &format!("{base}:tools/e2e/spec.toml")]));
    let environments: Vec<&str> = environments
        .iter()
        .copied()
        .filter(|e| spec.scenarios(e).contains(&"look"))
        .collect();
    let log = output("git", &["log", "--first-parent", COMMITS, "--format=%H %P", base]);
    let ask = |query: String, jq: &str| -> Vec<String> {
        let query = format!("repos/{{owner}}/{{repo}}/actions/{query}");
        output("gh", &["api", &query, "--jq", jq]).lines().map(String::from).collect()
    };
    let found = sources(
        &environments,
        &heads(&log),
        |commit| {
            // Only these wait for an approval. What they tried is what main got:
            // a branch has to be up to date to be merged.
            let only = "event=pull_request&status=success";
            let query = format!("workflows/ci.yml/runs?head_sha={commit}&{only}");
            ask(query, ".workflow_runs[].id")
        },
        |run| {
            let query = format!("runs/{run}/artifacts?per_page=100");
            ask(query, ".artifacts[] | select(.expired | not) | .name")
        },
    );
    let folder = std::path::absolute(folder).expect("a folder");
    thread::scope(|scope| {
        let downloads: Vec<_> = (found.iter())
            .map(|(environment, (run, commit))| {
                let folder = &folder;
                scope.spawn(move || {
                    let parts = folder.join(format!("{environment}.parts"));
                    let (pattern, to) =
                        (format!("results-{environment}-*"), parts.to_str().expect("UTF-8"));
                    let done =
                        try_output("gh", &["run", "download", run, "-p", &pattern, "-D", to]);
                    if let Err(e) = &done {
                        eprintln!("{e}");
                        return false;
                    }
                    let look = folder.join(environment).join("look");
                    fs::create_dir_all(&look).expect("a folder");
                    // One artifact is unpacked as it is, several into a folder each.
                    let folders = entries(&parts).into_iter().map(|part| part.join("look"));
                    for picture in folders.chain([parts.join("look")]).flat_map(|f| entries(&f)) {
                        if name(&picture).ends_with(PICTURE) {
                            fs::rename(&picture, look.join(name(&picture))).expect("a picture");
                        }
                    }
                    println!("{environment}: run {run} of {commit}");
                    true
                })
            })
            .collect();
        // Not `all`, which stops at the first that failed.
        let failed = downloads.into_iter().map(|d| d.join().unwrap_or(false)).filter(|good| !good);
        failed.count() == 0
    })
}

/// Paths by environment and name.
type Pictures = BTreeMap<String, BTreeMap<String, PathBuf>>;

fn pictures(folder: &Path) -> Pictures {
    let mut found = Pictures::new();
    for environment in entries(folder) {
        for path in entries(&environment.join("look")) {
            if let Some(picture) = name(&path).strip_suffix(PICTURE) {
                let of = found.entry(name(&environment).into()).or_default();
                of.insert(picture.into(), path.clone());
            }
        }
    }
    found
}

/// What is not the same in both: environments by the name of the picture.
#[derive(Debug, Default, PartialEq)]
struct Differences {
    changed: BTreeMap<String, Vec<String>>,
    added: BTreeMap<String, Vec<String>>,
    gone: BTreeMap<String, Vec<String>>,
    /// How many pictures were compared.
    count: usize,
}

impl Differences {
    fn new(new: &Pictures, old: &Pictures) -> Self {
        let mut found = Self::default();
        // Where one side has none at all, each of the other is new or gone.
        let none = BTreeMap::new();
        for environment in new.keys().chain(old.keys()).collect::<BTreeSet<_>>() {
            let now = new.get(environment).unwrap_or(&none);
            let before = old.get(environment).unwrap_or(&none);
            let add = |to: &mut BTreeMap<String, Vec<String>>, name: &String| {
                to.entry(name.clone()).or_default().push(environment.clone());
            };
            for (name, path) in now {
                if let Some(before) = before.get(name) {
                    found.count += 1;
                    let bytes = |path| fs::read(path).expect("a picture");
                    if bytes(path) != bytes(before) {
                        add(&mut found.changed, name);
                    }
                } else {
                    add(&mut found.added, name);
                }
            }
            for name in before.keys().filter(|name| !now.contains_key(*name)) {
                add(&mut found.gone, name);
            }
        }
        found
    }

    /// Names these differences: another picture, or one more, gives another id.
    /// None without a difference.
    fn id(&self, new: &Pictures) -> Option<String> {
        let mut all = Vec::new();
        for (what, found) in
            [("changed", &self.changed), ("added", &self.added), ("gone", &self.gone)]
        {
            for (name, environment) in
                found.iter().flat_map(|(name, all)| all.iter().map(move |e| (name, e)))
            {
                let path = new.get(environment).and_then(|pictures| pictures.get(name));
                let bytes = path.map_or(Vec::new(), |path| fs::read(path).expect("a picture"));
                all.extend(format!("{what} {environment}/{name} {}\n", bytes.len()).bytes());
                all.extend(bytes);
            }
        }
        (!all.is_empty()).then(|| pipe("sha256sum", &[], &all).chars().take(12).collect())
    }

    /// The pictures before and after, one environment of each first; says how
    /// many of them did not fit into `max` bytes.
    fn page(&self, new: &Pictures, old: &Pictures, max: usize) -> String {
        let image = |path: &PathBuf| {
            let data = output("base64", &["-w0", path.to_str().expect("UTF-8")]);
            format!(r#"<img src="data:image/png;base64,{data}">"#)
        };
        let shown = || self.changed.iter().chain(&self.added);
        let turns = shown().map(|(_, environments)| environments.len()).max().unwrap_or(0);
        let (mut page, mut size, mut left) = (HEAD.to_string(), 0, 0);
        for (turn, (name, environments)) in
            (0..turns).flat_map(|turn| shown().map(move |change| (turn, change)))
        {
            let Some(environment) = environments.get(turn) else {
                continue;
            };
            let after = image(&new[environment][name]);
            let before = old.get(environment).and_then(|pictures| pictures.get(name)).map(image);
            let figures = before.map_or_else(
                || format!("<figure><figcaption>new</figcaption>{after}</figure>"),
                |before| {
                    format!(
                        r#"<figure><figcaption>main</figcaption>{before}</figure>
<figure><figcaption>this change</figcaption>{after}</figure>
<figure><figcaption>difference</figcaption><div class="difference">{before}{after}</div></figure>"#
                    )
                },
            );
            let section = format!(
                r#"<section><h2>{name} ({environment})</h2><div class="pair">
{figures}
</div></section>
"#
            );
            if size + section.len() > max {
                left += 1;
            } else {
                size += section.len();
                page += &section;
            }
        }
        if left > 0 {
            page += &format!("<p>{left} more did not fit here: see the results of the run.</p>\n");
        }
        page
    }

    /// Markdown.
    fn report(&self, new: &Pictures, old: &Pictures) -> String {
        let mut text = "#### Look\n".to_string();
        let mut line = |line: &str| writeln!(text, "{line}").expect("a string");
        line("");
        let missing: Vec<&str> =
            new.keys().filter(|e| !old.contains_key(*e)).map(String::as_str).collect();
        if !missing.is_empty() {
            line(&format!(
                "- \u{2753} No pictures of main to compare with: {}",
                missing.join(", ")
            ));
        }
        let different: usize = self.changed.values().map(Vec::len).sum();
        line(&format!(
            "- {} pictures compared with main, {different} look different",
            self.count
        ));
        for (title, found) in
            [("Changed", &self.changed), ("New", &self.added), ("Gone", &self.gone)]
        {
            if !found.is_empty() {
                line(&format!("\n<details><summary>{title}: {}</summary>\n", found.len()));
                found
                    .iter()
                    .for_each(|(name, e)| line(&format!("- `{name}`: {}", e.join(", "))));
                line("\n</details>");
            }
        }
        text
    }
}

/// Whether a line of `comments` approves the differences `id`.
fn approved(comments: &str, id: &str) -> bool {
    comments
        .lines()
        .filter_map(|line| line.trim().strip_prefix(APPROVED))
        .any(|approved| approved.trim().trim_matches('`') == id)
}

/// What the owner of the repository wrote below the pull request.
fn comments(pull_request: &str) -> String {
    let query = format!("repos/{{owner}}/{{repo}}/issues/{pull_request}/comments?per_page=100");
    let bodies = r#".[] | select(.author_association == "OWNER") | .body"#;
    output("gh", &["api", "--paginate", &query, "--jq", bodies])
}

/// Prints a report about two folders of results, and writes `page` if some
/// pictures changed or are new. Whether nothing looks different, or that is approved.
pub fn compare(new: &Path, old: &Path, page: &Path, pull_request: &str) -> bool {
    let absolute = |path: &Path| std::path::absolute(path).expect("a folder");
    let (new, old) = (pictures(&absolute(new)), pictures(&absolute(old)));
    let differences = Differences::new(&new, &old);
    print!("{}", differences.report(&new, &old));
    if !(differences.changed.is_empty() && differences.added.is_empty()) {
        fs::write(page, differences.page(&new, &old, MAX_BYTES)).expect("the page");
    }
    let Some(id) = differences.id(&new) else {
        return true;
    };
    let good = approved(&comments(pull_request), &id);
    if good {
        println!("\n\u{2705} These differences are approved: `{id}`");
    } else {
        println!("\n\u{274c} Not approved yet (REVIEW.md, \"Look\"). `{APPROVED} {id}`");
    }
    good
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(texts: &[&str]) -> Vec<String> {
        texts.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn a_merge_was_tried_as_its_branch() {
        assert_eq!(heads("m2 m1 b2\nm1 m0\n"), [strings(&["m2", "b2"]), strings(&["m1"])]);
    }

    #[test]
    fn the_newest_run_that_has_an_environment() {
        let runs = |commit: &str| match commit {
            "b2" => strings(&["2"]),
            "b1" => strings(&["1"]),
            _ => vec![],
        };
        let artifacts = |run: &str| match run {
            "2" => strings(&["results-windows-1", "results-windows-2", "release-windows"]),
            _ => strings(&["results-windows-1", "results-gnome-1"]),
        };
        let tried = [strings(&["b3"]), strings(&["b2"]), strings(&["b1"])];
        let found = sources(&["gnome", "windows"], &tried, runs, artifacts);
        assert_eq!(found["windows"], ("2".into(), "b2".into()));
        assert_eq!(found["gnome"], ("1".into(), "b1".into()));
        assert!(sources(&["sway"], &tried, runs, artifacts).is_empty());
    }

    fn results(folder: &Path, files: &[(&str, &str)]) -> Pictures {
        for (file, content) in files {
            let path = folder.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }
        pictures(folder)
    }

    #[test]
    fn only_what_changed_is_reported() {
        let folder = tempfile::tempdir().unwrap();
        let old = [
            ("gnome/look/menu.look.png", "a"),
            ("gnome/look/same.look.png", "s"),
            ("gnome/look/gone.look.png", "g"),
            ("gnome/look/clock.png", "1"),
            ("gnome/edit/other.look.png", "1"),
            ("kwin/look/menu.look.png", "a"),
        ];
        let new = [
            ("gnome/look/menu.look.png", "b"),
            ("gnome/look/same.look.png", "s"),
            ("gnome/look/new.look.png", "n"),
            ("gnome/look/clock.png", "2"),
            ("gnome/edit/other.look.png", "2"),
            ("kwin/look/menu.look.png", "b"),
            ("sway/look/menu.look.png", "b"),
        ];
        let old = results(&folder.path().join("old"), &old);
        let new = results(&folder.path().join("new"), &new);
        let found = Differences::new(&new, &old);
        let one = |name: &str, e: &[&str]| BTreeMap::from([(name.to_string(), strings(e))]);
        assert_eq!(found.changed, one("menu", &["gnome", "kwin"]));
        assert_eq!(
            found.added,
            BTreeMap::from([
                ("new".to_string(), strings(&["gnome"])),
                ("menu".to_string(), strings(&["sway"])),
            ])
        );
        assert_eq!(found.gone, one("gone", &["gnome"]));
        let text = found.report(&new, &old);
        assert!(text.contains("3 pictures compared with main, 2 look different"), "{text}");
        assert!(text.contains("- `menu`: gnome, kwin"), "{text}");
        assert!(text.contains("No pictures of main to compare with: sway"), "{text}");
    }

    #[test]
    fn only_the_very_same_differences_are_approved() {
        let folder = tempfile::tempdir().unwrap();
        let old = results(
            &folder.path().join("old"),
            &[("sway/look/menu.look.png", "a"), ("sway/look/same.look.png", "s")],
        );
        let id = |name: &str, files: &[(&str, &str)]| {
            let new = results(&folder.path().join(name), files);
            Differences::new(&new, &old).id(&new)
        };
        let same = ("sway/look/same.look.png", "s");
        assert_eq!(id("none", &[("sway/look/menu.look.png", "a"), same]), None);
        let changed = id("changed", &[("sway/look/menu.look.png", "b"), same]).expect("an id");
        // In another folder, as in the next run.
        let again = id("again", &[("sway/look/menu.look.png", "b"), same]);
        assert_eq!(again.as_ref(), Some(&changed));
        let others = [
            id("other", &[("sway/look/menu.look.png", "c"), same]),
            id("more", &[("sway/look/menu.look.png", "b"), ("sway/look/same.look.png", "t")]),
            id(
                "added",
                &[("sway/look/menu.look.png", "b"), same, ("sway/look/new.look.png", "n")],
            ),
            id("gone", &[same]),
            id("all gone", &[]),
            id(
                "unknown",
                &[("sway/look/menu.look.png", "a"), same, ("kwin/look/menu.look.png", "a")],
            ),
        ];
        let different: BTreeSet<_> = others.iter().flatten().chain([&changed]).collect();
        assert_eq!(different.len(), 7, "{others:?}");

        assert!(approved(
            &format!("Fine.\r\n\r\nLook approved: {changed}\r\nhttps://x"),
            &changed
        ));
        assert!(approved(&format!("Look approved: `{changed}`"), &changed));
        assert!(!approved(&format!("Look approved: {}", others[0].as_ref().unwrap()), &changed));
        assert!(!approved(&format!("Not yet: Look approved: {changed}"), &changed));
        assert!(!approved("Look approved:", &changed));
        assert!(!approved("", &changed));
    }

    #[test]
    fn the_page_has_as_much_as_fits() {
        let folder = tempfile::tempdir().unwrap();
        let files = ["gnome/look/0.look.png", "gnome/look/1.look.png", "gnome/look/2.look.png"];
        let old = results(&folder.path().join("old"), &files.map(|f| (f, "a")));
        let new = results(&folder.path().join("new"), &files.map(|f| (f, "b")));
        let found = Differences::new(&new, &old);
        let sections = |page: &str| page.matches("<section>").count();
        assert_eq!(sections(&found.page(&new, &old, MAX_BYTES)), 3);
        let nothing = Pictures::new();
        let page = Differences::new(&new, &nothing).page(&new, &nothing, MAX_BYTES);
        assert_eq!((sections(&page), page.matches("<figcaption>new<").count()), (3, 3));
        let page = found.page(&new, &old, 700);
        assert_eq!(sections(&page), 1);
        assert!(page.contains("2 more did not fit"), "{page}");
    }
}
