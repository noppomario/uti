//! What decides in CI: which jobs run, in which containers, and whether their
//! results are good enough to merge or release.

mod blocks;
#[cfg(test)]
mod docs;
mod images;
mod jobs;
mod look;
mod release;
mod results;
#[cfg(test)]
mod size;
mod spec;
mod stores;
mod words;
#[cfg(test)]
mod workflows;

use regex::Regex;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{exit, Command, Stdio};
use std::{env, fs, thread};

const USAGE: &str = "usage: cargo run -p uti-tools -- COMMAND

select                      for the job \"changes\": jobs, desktops, images, version
                            (env EVENT; READY: true for ready containers)
gate                        exit status 1 unless every selected job passed and
                            nothing else was skipped (env NEEDS: toJSON(needs))
images missing|all          the ready containers to build, as JSON
images build NAME [--push]
scenarios DESKTOP           those to run there
results DIR [DESKTOP..]     compares DIR/<desktop>/<scenario>.txt with spec.toml
look fetch DIR DESKTOP..    the pictures of the last commits of main
look compare NEW MAIN PAGE PR
                            reports what differs, PAGE shows it; exit status 1
                            unless the owner approved that on the pull request
release check DIR VERSION NOTES
                            exit status 1 unless DIR has the files of VERSION;
                            writes its notes, the first of CHANGELOG.md
readme list SYSTEM          the steps of README.md there
readme show SYSTEM STEP     the commands of one
copr VERSION                the state of its last build there
stores                      whether each has the latest release (env GH_TOKEN)";

/// The repository.
fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("the repository")
}

/// A file of the repository.
fn read(file: impl AsRef<Path>) -> String {
    let path = root().join(file);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The output of a program that has to succeed.
fn output(program: &str, args: &[&str]) -> String {
    try_output(program, args).unwrap_or_else(|e| panic!("{e}"))
}

fn try_output(program: &str, args: &[&str]) -> Result<String, String> {
    let out = Command::new(program).args(args).current_dir(root()).output();
    let out = out.map_err(|e| format!("{program}: {e}"))?;
    if !out.status.success() {
        return Err(format!("{program} {args:?}: {}", String::from_utf8_lossy(&out.stderr)));
    }
    String::from_utf8(out.stdout).map_err(|e| format!("{program}: {e}"))
}

/// The output of a program that reads `input` and has to succeed.
fn pipe(program: &str, args: &[&str], input: &[u8]) -> String {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap_or_else(|e| panic!("{program}: {e}"));
    let mut stdin = child.stdin.take().expect("a pipe");
    let out = thread::scope(|scope| {
        // Moved, so that it is closed at the end.
        scope.spawn(move || stdin.write_all(input));
        child.wait_with_output().expect("its output")
    });
    assert!(out.status.success(), "{program} {args:?}: {}", out.status);
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).unwrap_or_else(|e| panic!("{e}"))
}

/// What the first group of `pattern` matches in `text`, each time.
fn all<'a>(pattern: &str, text: &'a str) -> Vec<&'a str> {
    let pattern = regex(pattern);
    pattern
        .captures_iter(text)
        .map(|c| c.get(1).expect("a group").as_str())
        .collect()
}

/// Shows each problem in the run on GitHub; whether there is none.
fn report(problems: &[String]) -> bool {
    problems.iter().for_each(|problem| println!("::error::{problem}"));
    problems.is_empty()
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let path = PathBuf::from;
    let good = match args[..] {
        ["select"] => {
            jobs::print_selected();
            images::print_selected();
            println!("version={}", release::cargo_version());
            true
        },
        ["gate"] => jobs::gate(&env::var("NEEDS").expect("NEEDS")),
        ["images", which @ ("missing" | "all")] => images::list(which == "all"),
        ["images", "build", name] => images::build(name, false),
        ["images", "build", name, "--push"] => images::build(name, true),
        ["scenarios", desktop] => {
            println!("{}", spec::Spec::real().scenarios(desktop).join("\n"));
            true
        },
        ["results", folder, ref desktops @ ..] => results::report(&path(folder), desktops),
        ["look", "fetch", folder, ref desktops @ ..] => look::fetch(&path(folder), desktops),
        ["look", "compare", new, main, page, pull_request] => {
            look::compare(&path(new), &path(main), &path(page), pull_request)
        },
        ["release", "check", folder, version, notes] => {
            report(&release::check(&path(folder), version, &path(notes)))
        },
        ["readme", "list", system] => blocks::list(system),
        ["readme", "show", system, step] => blocks::show(system, step),
        ["copr", version] => stores::print_build(version),
        ["stores"] => stores::check(),
        _ => usage(),
    };
    exit(i32::from(!good));
}

fn usage() -> ! {
    eprintln!("{USAGE}");
    exit(2)
}
