#!/usr/bin/env python3
"""Checks that every place README.md installs uti from has the latest release.

Usage: stores.py (needs the internet; weekly in CI)
"""

import gzip
import io
import json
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


def install_sh(get, latest):
    return latest if get(f"{REPO}/releases/latest/download/install.sh") else None


def scoop(get, _latest):
    manifest = get(f"{REPO}/releases/latest/download/uti.json")
    return manifest and json.loads(manifest)["version"]


def copr(get, _latest):
    answer = get(
        "https://copr.fedorainfracloud.org/api_3/package?ownername=noppomario&projectname=uti"
        "&packagename=uti&with_latest_succeeded_build=True"
    )
    build = answer and json.loads(answer)["builds"]["latest_succeeded"]
    return build and build["source_package"]["version"].split("-")[0]


def ppa(get, _latest):
    packages = get(
        "https://ppa.launchpadcontent.net/noppomario/uti/ubuntu/dists/resolute/main/binary-amd64/Packages.gz"
    )
    found = packages and re.search(
        r"^Package: uti\n(?:.+\n)*?Version: ([\d.]+)", gzip.decompress(packages).decode(), re.M
    )
    return found and found[1]


def obs(get, _latest):
    folder = "https://download.opensuse.org/repositories/home:/noppomario:/uti/Arch/x86_64"
    database = get(f"{folder}/home_noppomario_uti_Arch.db")
    if database is None:
        return None
    with tarfile.open(fileobj=io.BytesIO(database)) as tar:
        found = [match[1] for name in tar.getnames() if (match := re.fullmatch(r"uti-(\d[\d.]*)-\d+", name))]
    return found[0] if found else None


def winget(get, latest):
    manifest = f"manifests/n/noppomario/uti/{latest}/noppomario.uti.yaml"
    return latest if get(f"https://raw.githubusercontent.com/microsoft/winget-pkgs/master/{manifest}") else None


STORES = {
    "install.sh": install_sh,
    "Scoop": scoop,
    "COPR": copr,
    "PPA": ppa,
    "Open Build Service": obs,
    "winget": winget,
}


def problems(get, latest, age, pending=frozenset(PENDING)):
    """What is wrong with the stores, `age` after the release of `latest`."""
    found = []
    for name, store in STORES.items():
        version = store(get, latest)
        print(f"{name}: {version or 'nothing'}{' (pending)' if name in pending else ''}")
        if name in pending:
            if version:
                found.append(f"{name} has uti now: remove it from PENDING in tools/stores/stores.py")
        elif version != latest and age > GRACE:
            found.append(f"{name} has {version or 'nothing'}, the latest release is {latest}")
    return found


def main():
    release = json.loads(fetch("https://api.github.com/repos/noppomario/uti/releases/latest"))
    latest = release["tag_name"].removeprefix("v")
    age = datetime.now(UTC) - datetime.fromisoformat(release["published_at"])
    print(f"latest release: {latest}, {age.days} days old")
    found = problems(fetch, latest, age)
    for problem in found:
        print(f"::error::{problem}")
    return int(bool(found))


if __name__ == "__main__":
    sys.exit(main())
