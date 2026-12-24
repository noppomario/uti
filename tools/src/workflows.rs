//! Tests of the workflows against what selects their jobs.

use crate::images::IMAGES;
use crate::jobs::{everything_weekly, matrix, select, union, ALWAYS, DESKTOPS, RULES};
use crate::{all, read, regex};
use std::collections::BTreeSet;

/// The text of each job of a workflow, with its id.
pub fn jobs(workflow: &str) -> Vec<(String, String)> {
    let text = read(format!(".github/workflows/{workflow}"));
    let (_, text) = text.split_once("\njobs:\n").expect("jobs");
    let id = regex(r"(?m)^  ([\w-]+):\n");
    let ids: Vec<_> =
        id.captures_iter(text).map(|c| (c[1].to_string(), c.get(0).unwrap())).collect();
    (0..ids.len())
        .map(|i| {
            let end = ids.get(i + 1).map_or(text.len(), |(_, next)| next.start());
            (ids[i].0.clone(), text[ids[i].1.end()..end].to_string())
        })
        .collect()
}

fn job(workflow: &str, id: &str) -> String {
    let found = jobs(workflow).into_iter().find(|(job, _)| job == id);
    found.unwrap_or_else(|| panic!("no job {id} in {workflow}")).1
}

/// The jobs that a job waits for.
fn needs(text: &str) -> BTreeSet<String> {
    let lists = all(r"(?m)^    needs: \[(.*)\]", text);
    lists.iter().flat_map(|list| list.split(", ")).map(String::from).collect()
}

fn strings(names: impl IntoIterator<Item = &'static str>) -> BTreeSet<String> {
    names.into_iter().map(String::from).collect()
}

#[test]
fn every_job_can_be_selected_and_is_in_the_gate() {
    let gate = needs(&job("ci.yml", "ci"));
    let ids = jobs("ci.yml").into_iter().map(|(id, _)| id);
    assert_eq!(gate, ids.filter(|id| id != "ci" && id != "report").collect());
    assert_eq!(gate, strings(crate::jobs::jobs(&everything_weekly())));
}

#[test]
fn jobs_run_when_selected() {
    for (id, text) in jobs("ci.yml") {
        if !ALWAYS.contains(&id.as_str()) && id != "ci" && id != "report" {
            let selected = format!("contains(fromJSON(needs.changes.outputs.jobs), '{id}')");
            assert!(text.contains(&selected), "{id}");
        }
    }
}

#[test]
fn what_a_job_waits_for_is_selected_with_it() {
    assert!(needs(&job("ci.yml", "ubuntu-desktop")).contains("deb"));
    for (id, text) in jobs("ci.yml") {
        if id == "ci" || id == "results" {
            continue;
        }
        for (pattern, groups) in RULES {
            let names = strings(union(groups));
            if names.contains(&id) {
                let missing: Vec<_> = needs(&text)
                    .into_iter()
                    .filter(|n| n != "changes" && !names.contains(n))
                    .collect();
                assert!(missing.is_empty(), "{pattern}: {id} waits for {missing:?}");
            }
        }
    }
}

#[test]
fn what_a_container_installs_is_tried_by_the_jobs_in_it() {
    let mut used = BTreeSet::new();
    for (id, text) in jobs("ci.yml") {
        for name in all(r"needs\.changes\.outputs\.images\)(?:\.|\[')?([\w-]+|\[.*?\])", &text) {
            let images: BTreeSet<String> = if name.contains("matrix.image") {
                let rows = matrix(&union(&[DESKTOPS]));
                rows.iter().map(|row| row["image"].as_str().unwrap().to_string()).collect()
            } else {
                let one = if name.contains("rpm-") { "rpm-" } else { name };
                let fits = |n: &str| n == one || one == "rpm-" && n.starts_with(one);
                IMAGES.iter().map(|(n, ..)| n.to_string()).filter(|n| fits(n)).collect()
            };
            assert!(!images.is_empty(), "{id}: {name}");
            for (_, _, files) in IMAGES.iter().filter(|(n, ..)| images.contains(*n)) {
                for file in *files {
                    let jobs = strings(crate::jobs::jobs(&select(&[file])));
                    assert!(jobs.contains(&id), "{id} does not run for {file}");
                }
            }
            used.extend(images);
        }
    }
    assert_eq!(used, IMAGES.iter().map(|(name, ..)| name.to_string()).collect());
}

#[test]
fn every_job_finds_its_container() {
    let ci = read(".github/workflows/ci.yml");
    let mut used: BTreeSet<String> = all(r"outputs\.images\)(?:\.|\[')(\w[\w-]*)", &ci)
        .into_iter()
        .map(String::from)
        .collect();
    let desktops = matrix(&union(&[DESKTOPS, &["rawhide"]]));
    used.extend(desktops.iter().map(|row| row["image"].as_str().unwrap().to_string()));
    let releases = all(r"fedora: \[(.*)\]", &ci)[0];
    used.extend(releases.split(", ").map(|release| format!("rpm-{release}")));
    let there = crate::images::select(&BTreeSet::new());
    assert_eq!(used, there.as_object().unwrap().keys().cloned().collect());
}

#[test]
fn rust_is_there_before_its_cache() {
    for (id, text) in jobs("ci.yml") {
        if text.contains("outputs.images)") {
            if let Some(cache) = text.find("rust-cache@") {
                assert!(text.find("tools/ci/setup.sh").is_some_and(|at| at < cache), "{id}");
            }
        }
    }
}

#[test]
fn every_job_has_a_time_limit() {
    // A called workflow has the limits of its own jobs.
    let limit = regex(r"(?m)^    (timeout-minutes: (\d+|\$\{\{ .* \|\| \d+ \}\}.*)|uses: \./.*)$");
    for path in crate::results::entries(&crate::root().join(".github/workflows")) {
        let workflow = crate::results::name(&path);
        for (id, text) in jobs(workflow) {
            assert!(limit.is_match(&text), "{workflow}: {id}");
        }
    }
}

#[test]
fn a_release_is_built_as_rehearsed() {
    for id in ["windows", "deb"] {
        let called = format!("    uses: ./.github/workflows/build-{id}.yml\n");
        assert!(job("ci.yml", id).contains(&called));
        assert!(job("release.yml", id).contains(&called));
    }
    for workflow in ["ci.yml", "release.yml"] {
        assert!(job(workflow, "release").contains("release check dist"), "{workflow}");
    }
    for file in [
        ".github/workflows/release.yml",
        "packaging/windows/bundle.ps1",
        "packaging/deb/build.sh",
    ] {
        assert!(crate::jobs::jobs(&select(&[file])).contains("release"), "{file}");
    }
}

#[test]
fn a_run_on_main_does_not_cancel_another() {
    let group =
        "group: ci-${{ github.event_name == 'pull_request' && github.ref || github.run_id }}";
    assert!(read(".github/workflows/ci.yml").contains(group));
}

#[test]
fn changes_of_the_containers_are_tried() {
    let workflow = read(".github/workflows/images.yml");
    for file in IMAGES
        .iter()
        .flat_map(|(_, _, files)| *files)
        .filter(|f| f.starts_with("tools/"))
    {
        assert!(workflow.contains(&format!("- {file}\n")), "{file}");
    }
}
