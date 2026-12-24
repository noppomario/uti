#!/usr/bin/env python3
"""Which jobs of ci.yml a change needs, and whether they all passed.

Usage: jobs.py select  (env EVENT; in a checkout with history)
  prints the outputs of the job "changes": jobs, desktops
Usage: jobs.py gate    (env NEEDS: toJSON(needs))
  the merge gate: exit status 1 unless every selected job passed and nothing
  else was skipped
"""

import json
import os
import re
import subprocess
import sys
from pathlib import Path

sys.path.append(str(Path(__file__).resolve().parents[1] / "readme"))
import blocks  # noqa: E402

FEDORA = {"gnome": "fedora45", "fedora44": "fedora44", "kwin": "fedora45", "sway": "fedora45", "rawhide": "rawhide"}
# Environments of the job "desktop". Rawhide only tells early what the next
# GNOME breaks: weekly and manual runs.
GNOME = {"gnome", "fedora44"}
DESKTOPS = GNOME | {"kwin", "sway", "hyprland"}

UBUNTU = {"deb", "ubuntu-desktop"}
WINDOWS = {"windows-test", "windows", "windows-desktop"}
RUST = {"rust", "mutants"}
# The commands of README.md, with the packages that they need.
INSTALL = {"install-fedora", "package", "install-ubuntu", "deb", "install-arch", "arch"}
# Every change: they take seconds.
ALWAYS = {"changes", "lint"}
# On pull requests only for a change of the check itself: what they check
# changes without a change here.
WEEKLY = {"rawhide", "stores"}
EVERYTHING = RUST | DESKTOPS | UBUNTU | WINDOWS | INSTALL | {"ppa", "winget"}

# The first pattern that matches a file's path says what checks it. A file
# without one gets everything.
RULES = [
    (r"docs/|\.claude/|(?!README)[^/]+\.md$|\.(gitignore|editorconfig|markdownlint\.json)$|lefthook\.yml$", set()),
    (r"\.github/(dependabot|workflows/codeql)\.yml$|app/run-dev\.sh$", set()),
    (r"ruff\.toml$|tools/biome\.json$", set()),
    (r"tools/stores/", {"stores"}),
    (r"\.cargo/mutants\.toml$", {"mutants"}),
    (r"PSScriptAnalyzerSettings\.psd1$", {"windows-test"}),
    # Logic without GTK: changed in places to see a test fail.
    (r"app/src/state/", {"rust", "mutants", "install-ubuntu"} | DESKTOPS | UBUNTU | WINDOWS),
    (r"core/src/", {"rust", "mutants", "install-ubuntu"} | DESKTOPS | UBUNTU | WINDOWS),
    # The app: files that only one system compiles, then the rest.
    (r"app/src/(desktop/windows/|sys/\w+/windows\.rs$)|app/data/windows\.css$", {"rust"} | WINDOWS),
    (r"app/src/(desktop/(wayland/|gnome\.rs$)|sys/\w+/linux\.rs$)", {"rust", "install-ubuntu"} | DESKTOPS | UBUNTU),
    (r"app/packaging/", INSTALL | DESKTOPS | UBUNTU | WINDOWS),
    (r"app/(src|data)/", {"rust", "install-ubuntu"} | DESKTOPS | UBUNTU | WINDOWS),
    (r"daemon/(systemd|udev)/", INSTALL | UBUNTU),
    (r"daemon/src/", {"rust", "install-ubuntu"} | DESKTOPS | UBUNTU),
    (r"(rustfmt|deny)\.toml$", RUST),
    (r"gnome-extension/(extension\.js|biome\.json)$", {"install-ubuntu"} | GNOME | UBUNTU),
    (r"gnome-extension/", INSTALL | GNOME | UBUNTU),
    # Packages. What a release attaches needs "windows" and "deb": together
    # they select the rehearsal.
    (r"(install\.sh|README\.md)$|tools/readme/|\.github/workflows/install\.yml$", INSTALL),
    (r"packaging/(aur|obs)/", {"arch", "install-arch"}),
    (r"packaging/deb/", {"install-ubuntu", "windows", "ppa"} | UBUNTU),
    (r"packaging/vendor-source\.sh$", {"arch", "install-arch", "ppa"}),
    (r"packaging/(uti\.spec|make-srpm\.sh)$|\.copr/", {"package", "install-fedora"}),
    (r"packaging/(windows|scoop)/|\.github/actions/windows-gtk/", {"deb"} | WINDOWS),
    (r"packaging/winget/", {"winget", "windows-test"}),
    (r"\.github/workflows/(release|build-(windows|deb))\.yml$|tools/ci/(test_)?release\.py$", UBUNTU | WINDOWS),
    (r"LICENSE$", {"package", "arch", "deb", "windows"}),
    # The end-to-end checks.
    (r"tools/e2e/(windows\.js|run-windows\.js|.*\.ps1)$", WINDOWS),
    (r"tools/e2e/(gnome-scale|linux|text-app|desktop-app|drag-source)\.js$", DESKTOPS | UBUNTU),
    (r"e2e/src/windows\.rs$", {"rust"} | WINDOWS),
    (r"e2e/(src/linux\.rs$|protocols/)", {"rust"} | DESKTOPS | UBUNTU),
    (r"e2e/", {"rust"} | DESKTOPS | UBUNTU | {"windows", "windows-desktop"}),
    # Also the packages of the Rust jobs (tools/ci/images.py).
    (r"tools/e2e/setup\.sh$", RUST | DESKTOPS | UBUNTU),
    (r"tools/e2e/(.*\.sh$|.*-(input|device)\.py$|protocols/)", DESKTOPS | UBUNTU),
    (r"tools/e2e/", DESKTOPS | UBUNTU | {"windows", "windows-desktop"}),
]
# Pull requests reuse the caches that main writes: rust-cache and GTK.
CACHES = {"rust", "deb", "package", "arch", "windows-test", "windows"} | DESKTOPS
CACHED = re.compile(
    r"(.*/)?Cargo\.(toml|lock)$|rust-toolchain\.toml$|\.github/(workflows/(ci|build-\w+)\.yml|actions/)"
)


def select(files):
    """Names of what the changed `files` need (jobs and desktops)."""
    needed = set()
    for file in files:
        needed |= next((names for pattern, names in RULES if re.match(pattern, file)), EVERYTHING)
    return needed


def selected(event, files, tested=False):
    """`tested`: this very tree passed the merge gate already."""
    if event == "pull_request":
        return select(files)
    if event == "push" and tested:
        return CACHES if any(map(CACHED.match, files)) else set()
    return EVERYTHING - {"mutants"} if event == "push" else EVERYTHING | WEEKLY


def matrix(names):
    """The matrix of the job "desktop": only one Hyprland at a time can have
    the runner's display device, so several jobs share its scenarios. The others
    run some at once: one job each leaves runners (20 at most) for the jobs that
    everything waits for."""
    return [
        {
            "name": name,
            "desktop": "gnome" if name in FEDORA and name not in ("kwin", "sway") else name,
            "os": FEDORA.get(name, "arch"),
            "image": f"{FEDORA.get(name, 'arch')}-{'gnome' if name in GNOME | {'rawhide'} else name}",
            "shard": f"{part}/{of}",
            "part": part,
        }
        for name in sorted(names & (DESKTOPS | {"rawhide"}))
        for of in [5 if name == "hyprland" else 1]
        for part in range(1, of + 1)
    ]


def jobs(names):
    """Ids of the jobs in ci.yml that run for `names`."""
    desktops = names & (DESKTOPS | {"rawhide"})
    found = (names - desktops) | ALWAYS | ({"desktop"} if desktops else set())
    if found & {"desktop", "ubuntu-desktop", "windows-desktop"}:
        found.add("results")
    if {"windows", "deb"} <= found:
        found.add("release")
    return found


def problems(needs):
    """Why the merge gate stays closed, given the context `needs`."""
    if needs["changes"]["result"] != "success":
        return ["changes: " + needs["changes"]["result"]]
    expected = set(json.loads(needs["changes"]["outputs"]["jobs"]))
    found = [f"{job}: needed, but not in the gate" for job in sorted(expected - set(needs))]
    for job, need in needs.items():
        if need["result"] != "success" and (job in expected or need["result"] != "skipped"):
            found.append(f"{job}: {need['result']}")
    return found


def same_commands():
    """README.md has the command blocks it had before: only words changed."""
    old, new = (blocks.read(git("show", f"{commit}:README.md")) for commit in ("HEAD^1", "HEAD"))
    return old == new


def git(*args):
    return subprocess.run(["git", *args], check=True, capture_output=True, text=True).stdout


def main():
    if sys.argv[1:] == ["gate"]:
        needs = json.loads(os.environ["NEEDS"])
        for job, need in needs.items():
            print(f"{need['result']:10} {job}")
        found = problems(needs)
        for problem in found:
            print(f"::error::{problem}")
        return int(bool(found))
    if sys.argv[1:] != ["select"]:
        sys.exit(__doc__)
    event = os.environ["EVENT"]
    files, tested = [], False
    if event in ("pull_request", "push"):
        # Of a pull request GitHub checks out the merge with its base. Without
        # renames: both the old and the new path count.
        files = git("diff", "--name-only", "--no-renames", "-z", "HEAD^1", "HEAD").split("\0")[:-1]
        if "README.md" in files and same_commands():
            files.remove("README.md")
        parents = git("log", "-1", "--format=%P").split()
        # A branch that had everything of main: its checks were of this tree.
        tested = len(parents) == 2 and not git("diff", "--name-only", "HEAD^2", "HEAD")
    names = selected(event, files, tested)
    print("jobs=" + json.dumps(sorted(jobs(names))))
    print("desktops=" + json.dumps(matrix(names)))
    return 0


if __name__ == "__main__":
    sys.exit(main())
