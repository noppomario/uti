//! Whether every place that README.md installs uti from has the latest
//! release. Needs the internet and `GH_TOKEN`; weekly in CI.

use crate::{output, pipe, regex, report};
use serde_json::Value;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::process::Command;

const REPO: &str = "https://github.com/noppomario/uti";
const BUILDS: &str = "https://copr.fedorainfracloud.org/api_3/build/list?ownername=noppomario\
    &projectname=uti&limit=5";
/// Reviews and builds elsewhere take this many days at most.
const GRACE: i64 = 7;
/// Not registered yet, or first released with the next version. Remove a store
/// from here once it has uti: the check fails until then.
const PENDING: &[&str] = &["install.sh", "winget"];

/// The body of a page, if there is one.
type Get<'a> = &'a dyn Fn(&str) -> Option<Vec<u8>>;
/// The version that a store has, given all releases, newest first.
type Store = fn(Get, &[&str]) -> Option<String>;

const STORES: &[(&str, Store)] = &[
    ("install.sh", install_sh),
    ("Scoop", scoop),
    ("COPR", copr),
    ("PPA", ppa),
    ("Open Build Service", obs),
    ("winget", winget),
];

fn fetch(url: &str) -> Option<Vec<u8>> {
    // -f: a retry writes the page after that of the error.
    let args = ["-sfL", "--retry", "5", "--max-time", "30", "-w", "%{stderr}%{http_code}", url];
    let answer = Command::new("curl").args(args).output().expect("curl");
    match String::from_utf8_lossy(&answer.stderr).as_ref() {
        "200" => Some(answer.stdout),
        "404" => None,
        error => panic!("{url}: {error}"),
    }
}

fn json(body: &[u8]) -> Value {
    serde_json::from_slice(body).expect("JSON")
}

fn install_sh(get: Get, releases: &[&str]) -> Option<String> {
    get(&format!("{REPO}/releases/latest/download/install.sh"))?;
    releases.first().map(ToString::to_string)
}

fn scoop(get: Get, _: &[&str]) -> Option<String> {
    let manifest = get(&format!("{REPO}/releases/latest/download/uti.json"))?;
    Some(json(&manifest)["version"].as_str()?.to_string())
}

/// The number and state of the last build of `version` in COPR.
fn build(get: Get, version: &str) -> Option<(i64, String)> {
    let builds = json(&get(BUILDS)?);
    let of_version = |build: &&Value| {
        let source = build["source_package"]["version"].as_str();
        source.is_some_and(|source| source.starts_with(&format!("{version}-")))
    };
    let build = builds["items"].as_array()?.iter().find(of_version)?;
    Some((build["id"].as_i64()?, build["state"].as_str()?.to_string()))
}

/// Prints `NUMBER STATE` of the last build in COPR, if there is one.
pub fn print_build(version: &str) -> bool {
    build(&fetch, version).inspect(|(id, state)| println!("{id} {state}")).is_some()
}

fn copr(get: Get, _: &[&str]) -> Option<String> {
    let answer = get("https://copr.fedorainfracloud.org/api_3/package?ownername=noppomario\
        &projectname=uti&packagename=uti&with_latest_succeeded_build=True")?;
    let build = &json(&answer)["builds"]["latest_succeeded"]["source_package"]["version"];
    Some(build.as_str()?.split('-').next()?.to_string())
}

fn ppa(get: Get, _: &[&str]) -> Option<String> {
    // The server of the packages answers 403 for a PPA that does not exist.
    get("https://api.launchpad.net/1.0/~noppomario/+archive/ubuntu/uti")?;
    let packages = get("https://ppa.launchpadcontent.net/noppomario/uti/ubuntu/dists/resolute\
        /main/binary-amd64/Packages.gz")?;
    let packages = pipe("gzip", &["-d"], &packages);
    let version = regex(r"(?m)^Package: uti\n(?:.+\n)*?Version: ([\d.]+)");
    Some(version.captures(&packages)?[1].to_string())
}

fn obs(get: Get, _: &[&str]) -> Option<String> {
    let folder = "https://download.opensuse.org/repositories/home:/noppomario:/uti/Arch/x86_64";
    let database = get(&format!("{folder}/home_noppomario_uti_Arch.db"))?;
    let names = pipe("tar", &["-tz"], &database);
    Some(regex(r"(?m)^uti-(\d[\d.]*)-[\d.]+/").captures(&names)?[1].to_string())
}

fn winget(get: Get, releases: &[&str]) -> Option<String> {
    let folder = "https://raw.githubusercontent.com/microsoft/winget-pkgs/master/manifests/n\
        /noppomario/uti";
    let there = |version: &&&str| get(&format!("{folder}/{version}/noppomario.uti.yaml")).is_some();
    releases.iter().find(there).map(ToString::to_string)
}

fn number(version: &str) -> Vec<u32> {
    version.split('.').map(|part| part.parse().expect("a version")).collect()
}

/// What is wrong with the stores, given each release, newest first, and its
/// age in days.
fn problems(get: Get, releases: &[(&str, i64)], pending: &[&str]) -> Vec<String> {
    let due = releases.iter().find(|(_, age)| *age > GRACE).map(|(version, _)| *version);
    let versions: Vec<&str> = releases.iter().map(|(version, _)| *version).collect();
    let mut found = Vec::new();
    for (name, store) in STORES {
        // One that does not answer does not hide what is wrong with the others.
        let Ok(version) = catch_unwind(AssertUnwindSafe(|| store(get, &versions))) else {
            found.push(format!("{name}: no answer that can be read"));
            continue;
        };
        let shown = version.as_deref().unwrap_or("nothing");
        let waiting = pending.contains(name);
        println!("{name}: {shown}{}", if waiting { " (pending)" } else { "" });
        if waiting && version.is_some() {
            found.push(format!(
                "{name} has uti {shown} now: remove it from PENDING in tools/src/stores.rs, and run \
                 release.yml by hand for the latest release if that is newer"
            ));
        }
        let old = |due: &&str| version.as_ref().is_none_or(|v| number(v) < number(due));
        if let Some(due) = due.filter(|due| !waiting && old(due)) {
            found.push(format!(
                "{name} has {shown}, although {due} is out for more than {GRACE} days"
            ));
        }
    }
    found
}

pub fn check() -> bool {
    // With a token: runners share the few requests without one.
    const RELEASES: &str = r#".[] | select((.draft or .prerelease) | not)
        | "\(.tag_name | ltrimstr("v")) \((now - (.published_at | fromdate)) / 86400 | floor)""#;
    let releases =
        output("gh", &["api", "repos/noppomario/uti/releases?per_page=30", "--jq", RELEASES]);
    let releases = releases.lines().map(|line| {
        let (version, age) = line.split_once(' ').expect("a version and its age");
        (version, age.parse().expect("days"))
    });
    let releases: Vec<(&str, i64)> = releases.collect();
    println!("releases and their days: {:?}", &releases[..releases.len().min(3)]);
    report(&problems(&fetch, &releases, PENDING))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::fs;

    type Pages = Vec<(String, Vec<u8>)>;

    /// The database of a repository of Arch: a folder for each package.
    fn database(folders: &[&str]) -> Vec<u8> {
        let dir = tempfile::tempdir().unwrap();
        folders
            .iter()
            .for_each(|folder| fs::create_dir(dir.path().join(folder)).unwrap());
        let tar = Command::new("tar").arg("-cz").args(folders).current_dir(&dir).output();
        tar.unwrap().stdout
    }

    fn answers(version: &str) -> Pages {
        let packages = format!(
            "Package: uti-daemon\nVersion: 9\n\n\
             Package: uti\nArchitecture: amd64\nVersion: {version}-1~ubuntu26.04.1\n"
        );
        let gzip = Command::new("sh").args(["-c", "printf %s \"$0\" | gzip", &packages]).output();
        let build = json!({"source_package": {"version": format!("{version}-1")}});
        let build = json!({"builds": {"latest_succeeded": build}});
        let database = database(&["uti-daemon-9-1", &format!("uti-{version}-1.1")]);
        let pages: [(&str, Vec<u8>); 6] = [
            ("install.sh", "#!/bin/bash".into()),
            ("uti.json", json!({ "version": version }).to_string().into()),
            ("api_3/package", build.to_string().into()),
            ("api.launchpad.net", "{}".into()),
            ("Packages.gz", gzip.unwrap().stdout),
            ("home_noppomario_uti_Arch.db", database),
        ];
        let mut pages: Pages = pages.map(|(part, body)| (part.to_string(), body)).into();
        pages.push((format!("/uti/{version}/noppomario.uti.yaml"), b"x".into()));
        pages
    }

    const OLD: &[(&str, i64)] = &[("1.2.3", 30), ("1.2.2", 60)];
    const RECENT: &[(&str, i64)] = &[("1.2.3", 1), ("1.2.2", 60)];

    fn found(pages: &Pages, releases: &[(&str, i64)], pending: &[&str]) -> usize {
        let page = |url: &str| pages.iter().find(|(part, _)| url.contains(part.as_str()));
        problems(&|url| page(url).map(|(_, body)| body.clone()), releases, pending).len()
    }

    #[test]
    fn all_have_the_release() {
        assert_eq!(found(&answers("1.2.3"), OLD, &[]), 0);
    }

    #[test]
    fn an_old_version_counts_after_a_while() {
        assert_eq!(found(&answers("1.2.2"), OLD, &[]), 5);
        assert_eq!(found(&answers("1.2.2"), RECENT, &[]), 0);
    }

    #[test]
    fn a_new_release_does_not_excuse_an_older_gap() {
        assert_eq!(found(&answers("1.2.1"), RECENT, &[]), 5);
    }

    #[test]
    fn the_readme_offers_winget_once_it_has_uti() {
        let readme = include_str!("../../README.md");
        assert_eq!(readme.contains("winget install"), !PENDING.contains(&"winget"));
    }

    #[test]
    fn a_missing_store() {
        let all: Vec<&str> = STORES.iter().map(|(name, _)| *name).collect();
        assert_eq!(found(&Pages::new(), OLD, &[]), all.len());
        assert_eq!(found(&Pages::new(), OLD, &all), 0);
    }

    #[test]
    fn a_store_that_does_not_answer() {
        let pages = answers("1.2.2");
        let get = |url: &str| {
            assert!(!url.contains("api_3/package"), "503");
            pages
                .iter()
                .find(|(part, _)| url.contains(part.as_str()))
                .map(|(_, body)| body.clone())
        };
        let found = problems(&get, OLD, &[]);
        assert_eq!(found.len(), STORES.len() - 1, "{found:?}");
        assert!(found.iter().any(|p| p.starts_with("COPR: no answer")), "{found:?}");
    }

    #[test]
    fn a_ppa_that_does_not_exist() {
        let get = |url: &str| {
            assert!(!url.contains("launchpadcontent"));
            None
        };
        assert_eq!(ppa(&get, &[]), None);
    }

    #[test]
    fn a_pending_store_that_has_uti() {
        assert_eq!(found(&answers("1.2.3"), OLD, &["PPA"]), 1);
    }

    #[test]
    fn the_build_of_a_version() {
        let item = |id: i64, version: &str| json!({"id": id, "state": "running", "source_package": {"version": version}});
        let waiting = json!({"id": 4, "state": "pending", "source_package": {"version": null}});
        let items = [waiting, item(3, "1.2.30-1"), item(2, "1.2.3-1"), item(1, "1.2.3-1")];
        let answer = json!({ "items": items }).to_string();
        let get = |_: &str| Some(answer.clone().into_bytes());
        assert_eq!(build(&get, "1.2.3"), Some((2, "running".to_string())));
        assert_eq!(build(&get, "1.2.4"), None);
    }
}
