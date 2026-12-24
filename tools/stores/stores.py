#!/usr/bin/env python3
"""Checks that every place README.md installs uti from has the latest release.

Usage: stores.py (needs the internet and GH_TOKEN; weekly in CI)
"""

import gzip
import io
import json
import os
import re
import sys
import tarfile
import urllib.error
import urllib.request
from datetime import UTC, datetime, timedelta

REPO = "https://github.com/noppomario/uti"
# Reviews and builds elsewhere take this long at most.
GRACE = timedelta(days=7)
# Not registered yet, or first released with the next version. Remove a store
# from here once it has uti: the check fails until then.
PENDING = {"install.sh", "PPA", "Open Build Service", "winget"}


def fetch(url):
    """The body, or nothing if there is no such page."""
    try:
        with urllib.request.urlopen(url, timeout=30) as answer:
            return answer.read()
    except urllib.error.HTTPError as error:
        if error.code == 404:
            return None
        raise


def install_sh(get, releases):
    return releases[0] if get(f"{REPO}/releases/latest/download/install.sh") else None


def scoop(get, _releases):
    manifest = get(f"{REPO}/releases/latest/download/uti.json")
    return manifest and json.loads(manifest)["version"]


def copr(get, _releases):
    answer = get(
        "https://copr.fedorainfracloud.org/api_3/package?ownername=noppomario&projectname=uti"
        "&packagename=uti&with_latest_succeeded_build=True"
    )
    build = answer and json.loads(answer)["builds"]["latest_succeeded"]
    return build and build["source_package"]["version"].split("-")[0]


def ppa(get, _releases):
    # The server of the packages answers 403 for a PPA that does not exist.
    if not get("https://api.launchpad.net/1.0/~noppomario/+archive/ubuntu/uti"):
        return None
    packages = get(
        "https://ppa.launchpadcontent.net/noppomario/uti/ubuntu/dists/resolute/main/binary-amd64/Packages.gz"
    )
    found = packages and re.search(
        r"^Package: uti\n(?:.+\n)*?Version: ([\d.]+)", gzip.decompress(packages).decode(), re.M
    )
    return found and found[1]


def obs(get, _releases):
    folder = "https://download.opensuse.org/repositories/home:/noppomario:/uti/Arch/x86_64"
    database = get(f"{folder}/home_noppomario_uti_Arch.db")
    if database is None:
        return None
    with tarfile.open(fileobj=io.BytesIO(database)) as tar:
        found = [match[1] for name in tar.getnames() if (match := re.fullmatch(r"uti-(\d[\d.]*)-\d+", name))]
    return found[0] if found else None


def winget(get, releases):
    folder = "https://raw.githubusercontent.com/microsoft/winget-pkgs/master/manifests/n/noppomario/uti"
    return next((version for version in releases if get(f"{folder}/{version}/noppomario.uti.yaml")), None)


STORES = {
    "install.sh": install_sh,
    "Scoop": scoop,
    "COPR": copr,
    "PPA": ppa,
    "Open Build Service": obs,
    "winget": winget,
}


def number(version):
    return tuple(map(int, version.split(".")))


def problems(get, releases, pending=frozenset(PENDING)):
    """What is wrong with the stores. `releases`: the age of each by version,
    newest first."""
    due = next((version for version, age in releases.items() if age > GRACE), None)
    found = []
    for name, store in STORES.items():
        version = store(get, list(releases))
        print(f"{name}: {version or 'nothing'}{' (pending)' if name in pending else ''}")
        if name in pending:
            if version:
                found.append(f"{name} has uti now: remove it from PENDING in tools/stores/stores.py")
        elif due and (not version or number(version) < number(due)):
            found.append(f"{name} has {version or 'nothing'}, although {due} is out for more than {GRACE.days} days")
    return found


def main():
    # With a token: runners share the few requests without one.
    request = urllib.request.Request(
        "https://api.github.com/repos/noppomario/uti/releases?per_page=30",
        headers={"Authorization": f"Bearer {os.environ['GH_TOKEN']}"},
    )
    now = datetime.now(UTC)
    releases = {
        release["tag_name"].removeprefix("v"): now - datetime.fromisoformat(release["published_at"])
        for release in json.loads(fetch(request))
        if not release["draft"] and not release["prerelease"]
    }
    print("releases:", ", ".join(f"{version} ({age.days} days)" for version, age in list(releases.items())[:3]))
    found = problems(fetch, releases)
    for problem in found:
        print(f"::error::{problem}")
    return int(bool(found))


if __name__ == "__main__":
    sys.exit(main())
