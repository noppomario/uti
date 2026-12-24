#!/usr/bin/env python3
"""Checks the files of a release before it is published. ci.yml rehearses with
the files of each pull request what release.yml does with the real ones.

Usage: release.py version
  prints the version in Cargo.toml
Usage: release.py check DIR VERSION NOTES
  exit status 1 unless DIR holds exactly the files of a release of VERSION;
  writes its notes, the first section of CHANGELOG.md, to NOTES
"""

import hashlib
import json
import re
import sys
import tomllib
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
DOWNLOAD = "https://github.com/noppomario/uti/releases/download"


def cargo_version(root=ROOT):
    return tomllib.loads((root / "Cargo.toml").read_text(encoding="utf-8"))["workspace"]["package"]["version"]


def zips(version):
    """The name of each Windows zip, and whether it has the folder data."""
    return {f"uti-{version}-windows-x64-portable.zip": True, f"uti-{version}-windows-x64.zip": False}


def expected(version):
    """Names of the files that a release has."""
    return {
        "install.sh",
        "uti.json",
        *zips(version),
        *(f"{name}.sha256" for name in zips(version)),
        f"uti_{version}_amd64.deb",
        f"uti-daemon_{version}_amd64.deb",
        f"gnome-shell-extension-uti_{version}_all.deb",
    }


def notes(changelog, version):
    """The first section of the changelog, which has to be about `version`."""
    match = re.search(r"^## ([^\n]*)\n(.*?)(?=^## |\Z)", changelog, re.M | re.S)
    if not match or match[1] != version or not match[2].strip():
        raise ValueError(f"CHANGELOG.md does not start with notes for {version}")
    return match[2].strip() + "\n"


def problems(folder, version):
    """What is wrong with the files in `folder`."""
    names = {path.name for path in folder.iterdir()}
    found = [f"{name} is missing" for name in sorted(expected(version) - names)]
    found += [f"{name} does not belong to the release" for name in sorted(names - expected(version))]
    found += [f"{path.name} is empty" for path in sorted(folder.iterdir()) if not path.stat().st_size]
    if found:
        return found
    hashes = {}
    for name, portable in zips(version).items():
        hashes[name] = hashlib.sha256((folder / name).read_bytes()).hexdigest()
        if (folder / f"{name}.sha256").read_text(encoding="utf-8").strip() != hashes[name]:
            found.append(f"{name}.sha256 is not the hash of the zip")
        with zipfile.ZipFile(folder / name) as archive:
            files = {file.replace("\\", "/") for file in archive.namelist()}
        if "uti/uti.exe" not in files:
            found.append(f"{name} has no uti/uti.exe")
        if any(file.startswith("uti/data/") for file in files) != portable:
            found.append(f"{name} {'has no' if portable else 'has a'} folder uti/data")
    scoop = json.loads((folder / "uti.json").read_text(encoding="utf-8"))
    package = scoop["architecture"]["64bit"]
    name = f"uti-{version}-windows-x64.zip"
    if (scoop["version"], package["url"], package["hash"]) != (version, f"{DOWNLOAD}/v{version}/{name}", hashes[name]):
        found.append(f"uti.json is not about {name}")
    return found


def main():
    match sys.argv[1:]:
        case ["version"]:
            print(cargo_version())
        case ["check", folder, version, target]:
            found = [] if version == cargo_version() else [f"Cargo.toml is at {cargo_version()}, not {version}"]
            found += problems(Path(folder), version)
            try:
                text = notes((ROOT / "CHANGELOG.md").read_text(encoding="utf-8"), version)
                Path(target).write_text(text, encoding="utf-8")
            except ValueError as error:
                found.append(str(error))
            for problem in found:
                print(f"::error::{problem}")
            return int(bool(found))
        case _:
            sys.exit(__doc__)
    return 0


if __name__ == "__main__":
    sys.exit(main())
