#!/usr/bin/env python3
"""Finds the pictures of the scenario look that look different from the ones of main. They
show the same each time, so any other byte is a change; whether it is meant is
for the review to say. Pictures of other scenarios are left out: there the
pointer moves, and a row or button is still lit, or not yet.

Usage: look.py fetch DIR ENVIRONMENT..
  the results of the last commits of main (HEAD^1 and before), as
  DIR/<environment>/<scenario>/*; needs the history and `gh`
Usage: look.py compare NEW MAIN PAGE
  prints a Markdown report about two folders of results, and writes PAGE: the
  pictures before and after, if some changed
"""

import base64
import html
import json
import subprocess
import sys
import tomllib
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

# How far to go back in main for an environment that few changes need.
COMMITS = 30
# Of the page, pictures included.
MAX_BYTES = 12_000_000
PICTURES = "look/*.look.png"

HEAD = """<!DOCTYPE html>
<meta charset="utf-8"><meta name="viewport" content="width=device-width">
<title>uti: look</title>"""
STYLE = """
body { font: 16px sans-serif; margin: 16px; background: #8a94a0; color: #000 }
section { margin-bottom: 32px }
.pair { display: flex; flex-wrap: wrap; gap: 12px; align-items: flex-start }
figure { margin: 0 } figcaption { margin: 4px 0 }
.difference { position: relative; isolation: isolate; background: #000 }
.difference img + img { position: absolute; left: 0; top: 0; mix-blend-mode: difference }
img { max-width: 100% }
"""


def gh(*args):
    return subprocess.run(["gh", *args], check=True, capture_output=True, text=True).stdout


def heads(log):
    """The commits that CI tried for each one of main, given `git log` lines
    of a commit and its parents: a merged branch, or the commit itself."""
    return [[*parents[1:], commit] for commit, *parents in map(str.split, log.splitlines())]


def sources(environments, tried, runs, artifacts):
    """The run to take each environment from, the newest that has it: {name:
    (run, commit)}. `runs(commit)`: ids of those that passed; `artifacts(run)`:
    names of what they left."""
    found = {}
    for commits in tried:
        for commit in commits:
            for run in runs(commit):
                there = {name.removeprefix("results-").rpartition("-")[0] for name in artifacts(run)}
                for environment in there & set(environments) - set(found):
                    found[environment] = (run, commit)
            if len(found) == len(environments):
                return found
    return found


def fetch(folder, environments):
    spec = tomllib.loads(Path(__file__).with_name("spec.toml").read_text(encoding="utf-8"))
    environments = [name for name in environments if name in spec["where"]["look"]]
    log = subprocess.run(
        ["git", "log", "--first-parent", f"-{COMMITS}", "--format=%H %P", "HEAD^1"],
        check=True,
        capture_output=True,
        text=True,
    ).stdout

    def runs(commit):
        query = f"repos/{{owner}}/{{repo}}/actions/workflows/ci.yml/runs?head_sha={commit}&status=success"
        return [run["id"] for run in json.loads(gh("api", query))["workflow_runs"]]

    def artifacts(run):
        query = f"repos/{{owner}}/{{repo}}/actions/runs/{run}/artifacts?per_page=100"
        return [a["name"] for a in json.loads(gh("api", query))["artifacts"] if not a["expired"]]

    def download(item):
        environment, (run, commit) = item
        parts = folder / f"{environment}.parts"
        gh("run", "download", str(run), "-p", f"results-{environment}-*", "-D", str(parts))
        # One artifact is unpacked as it is, several into a folder each.
        for picture in parts.glob(f"**/{PICTURES}"):
            place = folder / environment / picture.parent.name
            place.mkdir(parents=True, exist_ok=True)
            picture.rename(place / picture.name)
        print(f"{environment}: run {run} of {commit}")

    with ThreadPoolExecutor() as pool:
        list(pool.map(download, sources(environments, heads(log), runs, artifacts).items()))


def pictures(folder):
    """{environment: {name: path}}"""
    found = {}
    for path in sorted(folder.glob(f"*/{PICTURES}")):
        found.setdefault(path.parts[-3], {})[path.name.removesuffix(".look.png")] = path
    return found


def differences(new, old):
    """What is not the same in both, and how many pictures were compared:
    ({name: [environment]} changed, added, gone, count)."""
    changed, added, gone, count = {}, {}, {}, 0
    for environment in new.keys() & old.keys():
        now, before = new[environment], old[environment]
        for name in now.keys() | before.keys():
            if name not in before:
                added.setdefault(name, []).append(environment)
            elif name not in now:
                gone.setdefault(name, []).append(environment)
            else:
                count += 1
                if now[name].read_bytes() != before[name].read_bytes():
                    changed.setdefault(name, []).append(environment)
    return *({name: sorted(found[name]) for name in sorted(found)} for found in (changed, added, gone)), count


def page(changed, new, old):
    """The pictures before and after, one environment of each first, and how
    many of them did not fit."""

    def image(path):
        return f'<img src="data:image/png;base64,{base64.b64encode(path.read_bytes()).decode()}">'

    turns = max(map(len, changed.values()))
    pairs = [(name, found[i]) for i in range(turns) for name, found in changed.items() if i < len(found)]
    parts, size, left = [], 0, 0
    for name, environment in pairs:
        before, after = image(old[environment][name]), image(new[environment][name])
        section = (
            f'<section><h2>{html.escape(name)} ({html.escape(environment)})</h2><div class="pair">'
            f"<figure><figcaption>main</figcaption>{before}</figure>"
            f"<figure><figcaption>this change</figcaption>{after}</figure>"
            f'<figure><figcaption>difference</figcaption><div class="difference">{before}{after}</div></figure>'
            "</div></section>\n"
        )
        if size + len(section) > MAX_BYTES:
            left += 1
            continue
        size += len(section)
        parts.append(section)
    more = f"<p>{left} more did not fit here: see the results of the run.</p>" if left else ""
    return f"{HEAD}<style>{STYLE}</style>\n{''.join(parts)}{more}\n"


def report(new, old, changed, added, gone, count):
    lines = ["#### Look", ""]
    missing = sorted(new.keys() - old.keys())
    if missing:
        lines += [f"- ❓ No pictures of main to compare with: {', '.join(missing)}"]
    lines += [f"- {count} pictures compared with main, {sum(map(len, changed.values()))} look different"]
    for title, found in (("Changed", changed), ("New", added), ("Gone", gone)):
        if found:
            lines += ["", f"<details><summary>{title}: {len(found)}</summary>", ""]
            lines += [f"- `{name}`: {', '.join(environments)}" for name, environments in found.items()]
            lines += ["", "</details>"]
    return "\n".join(lines)


def main():
    match sys.argv[1:]:
        case ["fetch", folder, *environments] if environments:
            fetch(Path(folder), environments)
        case ["compare", new, old, out]:
            new, old = pictures(Path(new)), pictures(Path(old))
            changed, added, gone, count = differences(new, old)
            print(report(new, old, changed, added, gone, count))
            if changed:
                Path(out).write_text(page(changed, new, old), encoding="utf-8")
        case _:
            sys.exit(__doc__)


if __name__ == "__main__":
    main()
