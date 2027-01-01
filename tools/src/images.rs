//! The containers in which jobs of `ci.yml` run: ready ones with the packages
//! installed (ghcr.io/noppomario/uti/ci), so that a run neither waits for the
//! mirrors of the distributions nor fails with them.
//!
//! The tag has a hash of all that decides what is installed (words.rs: not of
//! what a package says about uti). For a change of
//! that, or if the registry does not answer, jobs get the plain container of
//! the distribution and install the packages themselves.

use crate::{pipe, read, root, try_output, words};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::process::Command;
use std::{env, thread};

const REPOSITORY: &str = "noppomario/uti/ci";
const FEDORA44: &str = "registry.fedoraproject.org/fedora:44";
const FEDORA45: &str = "registry.fedoraproject.org/fedora:45";
const UBUNTU: &str = "ubuntu:26.04";
const ARCH: &str = "archlinux:base-devel";
const DOCKERFILE: &str = "tools/ci/Dockerfile";
const SETUP: &str = "tools/ci/setup.sh";
const DESKTOP: &[&str] = &[DOCKERFILE, SETUP, "tools/e2e/setup.sh"];
const RPM: &[&str] = &[DOCKERFILE, SETUP, "packaging/uti.spec"];
const README: &[&str] = &["tools/readme/Dockerfile"];

/// The name of each, the plain container, and the files that decide what is
/// installed, the first of them the Dockerfile.
pub const IMAGES: &[(&str, &str, &[&str])] = &[
    ("fedora44-gnome", FEDORA44, DESKTOP),
    ("fedora45-gnome", FEDORA45, DESKTOP),
    ("fedora45-kwin", FEDORA45, DESKTOP),
    ("fedora45-sway", FEDORA45, DESKTOP),
    ("arch-hyprland", "archlinux:latest", DESKTOP),
    ("ubuntu-gnome", UBUNTU, DESKTOP),
    ("rpm-44", FEDORA44, RPM),
    ("rpm-45", FEDORA45, RPM),
    (
        "deb",
        UBUNTU,
        &[
            DOCKERFILE,
            SETUP,
            "packaging/deb/install-build-deps.sh",
            "packaging/deb/debian/control",
        ],
    ),
    ("arch", ARCH, &[DOCKERFILE, SETUP, "packaging/aur/PKGBUILD"]),
    ("readme-fedora", FEDORA44, README),
    ("readme-ubuntu", UBUNTU, README),
    ("readme-arch", ARCH, README),
];
/// Rawhide changes every day: always plain.
const PLAIN: (&str, &str) = ("rawhide-gnome", "registry.fedoraproject.org/fedora:rawhide");

/// The ready container `name`, which is installed from `base` with `files`.
fn image(name: &str, base: &str, files: &[&str]) -> String {
    let mut data = base.as_bytes().to_vec();
    for file in files {
        data.extend(words::without(file, &read(file)).as_bytes());
    }
    format!("ghcr.io/{REPOSITORY}:{name}-{}", &sha256(&data)[..12])
}

/// The hash of `data` in hexadecimal.
pub fn sha256(data: &[u8]) -> String {
    pipe("sha256sum", &[], data).split(' ').next().expect("a hash").to_string()
}

/// The names of those that anyone can pull as they are now.
fn published() -> BTreeSet<&'static str> {
    let ask = |args: &[&str]| try_output("curl", &[&["-fsS", "--max-time", "10"], args].concat());
    let url = format!("https://ghcr.io/token?scope=repository:{REPOSITORY}:pull");
    let token = ask(&[&url]).map(|answer| {
        let answer: Value = serde_json::from_str(&answer).unwrap_or_default();
        format!("Authorization: Bearer {}", answer["token"].as_str().unwrap_or_default())
    });
    let token = match token {
        Ok(token) => token,
        Err(e) => {
            eprintln!("ghcr.io: {e}");
            return BTreeSet::new();
        },
    };
    const ACCEPT: &str = "Accept: application/vnd.oci.image.index.v1+json, \
        application/vnd.oci.image.manifest.v1+json, \
        application/vnd.docker.distribution.manifest.v2+json";
    let exists = |(name, base, files): &(&str, &str, &[&str])| {
        let image = image(name, base, files);
        let (_, tag) = image.rsplit_once(':').expect("a tag");
        let url = format!("https://ghcr.io/v2/{REPOSITORY}/manifests/{tag}");
        let answer = ask(&["--head", "-H", &token, "-H", ACCEPT, &url]);
        answer.map_err(|_| eprintln!("no ready container {tag}")).is_ok()
    };
    thread::scope(|scope| {
        let asked: Vec<_> = IMAGES.iter().map(|i| (i.0, scope.spawn(move || exists(i)))).collect();
        asked
            .into_iter()
            .filter_map(|(name, there)| there.join().ok()?.then_some(name))
            .collect()
    })
}

/// The container for each name, a ready one for those in `ready`.
pub fn select(ready: &BTreeSet<&str>) -> Value {
    let mut found = json!({ PLAIN.0: PLAIN.1 });
    for (name, base, files) in IMAGES {
        found[*name] = if ready.contains(name) {
            image(name, base, files).into()
        } else {
            (*base).into()
        };
    }
    found
}

/// Prints the output of the job "changes": images, a container for each name.
pub fn print_selected() {
    let ready = env::var("READY").is_ok_and(|ready| ready == "true");
    println!("images={}", select(&if ready { published() } else { BTreeSet::new() }));
}

/// Prints the names to build.
pub fn list(all: bool) -> bool {
    let there = if all { BTreeSet::new() } else { published() };
    let names: Vec<&str> = IMAGES.iter().map(|(name, ..)| *name).collect();
    println!("{}", json!(names.iter().filter(|n| !there.contains(*n)).collect::<Vec<_>>()));
    true
}

/// How long to wait for one, in seconds: they take up to 3 minutes.
const TIME: &str = "360";

/// Builds a ready container.
pub fn build(name: &str, push: bool) -> bool {
    let (_, base, files) = IMAGES
        .iter()
        .find(|(n, ..)| *n == name)
        .unwrap_or_else(|| panic!("no container {name}"));
    let image = image(name, base, files);
    let run = |program: &str, args: &[&str]| {
        Command::new(program)
            .args(args)
            .current_dir(root())
            .status()
            .is_ok_and(|s| s.success())
    };
    let arguments = [
        format!("BASE={base}"),
        format!("ENVIRONMENT={name}"),
        format!("SYSTEM={}", name.trim_start_matches("readme-")),
    ];
    // Links the package to the repository, whose visibility it gets.
    let label = "org.opencontainers.image.source=https://github.com/noppomario/uti";
    let mut command = vec![
        TIME, "docker", "build", "--pull", "-t", &image, "--label", label, "-f", files[0],
    ];
    command.extend(arguments.iter().flat_map(|argument| ["--build-arg", argument]));
    command.push(".");
    // Now and then a mirror sends next to nothing: start again, with new connections.
    let built = run("timeout", &command) || run("timeout", &command);
    built && (!push || run("docker", &["push", &image]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_container_when_there_is_no_ready_one() {
        let chosen = select(&BTreeSet::from(["deb"]));
        let ready = crate::regex(r"^ghcr\.io/noppomario/uti/ci:deb-[0-9a-f]{12}$");
        assert!(ready.is_match(chosen["deb"].as_str().unwrap()));
        assert_eq!(chosen["ubuntu-gnome"], UBUNTU);
    }

    #[test]
    fn the_tag_follows_what_is_installed() {
        let tags =
            [("a", DESKTOP), ("b", DESKTOP), ("a", RPM)].map(|(base, f)| image("x", base, f));
        assert_eq!(BTreeSet::from(tags).len(), 3);
    }
}
