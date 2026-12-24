#!/usr/bin/env python3
"""The containers in which jobs of ci.yml run: ready ones with the packages
installed (ghcr.io/noppomario/uti/ci), so that a run neither waits for the
mirrors of the distributions nor fails with them.

The tag has a hash of all that decides what is installed. For a change of that,
or if the registry does not answer, jobs get the plain container of the
distribution and install the packages themselves.

Usage: images.py select       (env READY: true, or anything else for plain ones)
  prints the output of the job "changes": images, a container for each name
Usage: images.py missing | all
  prints the names to build as JSON
Usage: images.py build NAME [--push]
"""

import hashlib
import json
import os
import subprocess
import sys
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
REPOSITORY = "noppomario/uti/ci"
FEDORA = "registry.fedoraproject.org/fedora:"
SETUP = ["tools/ci/Dockerfile", "tools/ci/setup.sh"]
DESKTOP = [*SETUP, "tools/e2e/setup.sh"]
README = ["tools/readme/Dockerfile"]

# Name: the plain container, and the files that decide what is installed.
IMAGES = {
    "fedora44-gnome": (FEDORA + "44", DESKTOP),
    "fedora45-gnome": (FEDORA + "45", DESKTOP),
    "fedora45-kwin": (FEDORA + "45", DESKTOP),
    "fedora45-sway": (FEDORA + "45", DESKTOP),
    "arch-hyprland": ("archlinux:latest", DESKTOP),
    "ubuntu-gnome": ("ubuntu:26.04", DESKTOP),
    "rpm-44": (FEDORA + "44", [*SETUP, "packaging/uti.spec"]),
    "rpm-45": (FEDORA + "45", [*SETUP, "packaging/uti.spec"]),
    "deb": ("ubuntu:26.04", [*SETUP, "packaging/deb/install-build-deps.sh", "packaging/deb/debian/control"]),
    "arch": ("archlinux:base-devel", [*SETUP, "packaging/aur/PKGBUILD"]),
    "readme-fedora": (FEDORA + "44", README),
    "readme-ubuntu": ("ubuntu:26.04", README),
    "readme-arch": ("archlinux:base-devel", README),
}
# Rawhide changes every day: always plain.
PLAIN = {"rawhide-gnome": FEDORA + "rawhide"}


def tag(name):
    base, files = IMAGES[name]
    digest = hashlib.sha256(base.encode())
    for file in files:
        digest.update((ROOT / file).read_bytes())
    return f"{name}-{digest.hexdigest()[:12]}"


def published(names):
    """Those of `names` that anyone can pull as they are now."""
    try:
        url = f"https://ghcr.io/token?scope=repository:{REPOSITORY}:pull"
        with urllib.request.urlopen(url, timeout=10) as answer:
            token = json.load(answer)["token"]
    except (OSError, KeyError, ValueError) as e:
        print(f"ghcr.io: {e}", file=sys.stderr)
        return set()

    def exists(name):
        request = urllib.request.Request(
            f"https://ghcr.io/v2/{REPOSITORY}/manifests/{tag(name)}",
            method="HEAD",
            headers={
                "Authorization": f"Bearer {token}",
                "Accept": "application/vnd.oci.image.index.v1+json, application/vnd.oci.image.manifest.v1+json, "
                "application/vnd.docker.distribution.manifest.v2+json",
            },
        )
        try:
            with urllib.request.urlopen(request, timeout=10):
                return True
        except OSError as e:
            print(f"{tag(name)}: {e}", file=sys.stderr)
            return False

    with ThreadPoolExecutor() as pool:
        return {name for name, there in zip(names, pool.map(exists, names), strict=True) if there}


def select(ready):
    """The container for each name, a ready one for those in `ready`."""
    return PLAIN | {
        name: f"ghcr.io/{REPOSITORY}:{tag(name)}" if name in ready else base for name, (base, _) in IMAGES.items()
    }


def build(name, push):
    base, files = IMAGES[name]
    image = f"ghcr.io/{REPOSITORY}:{tag(name)}"
    arguments = {"BASE": base, "ENVIRONMENT": name, "SYSTEM": name.removeprefix("readme-")}
    # Links the package to the repository, whose visibility it gets.
    label = "org.opencontainers.image.source=https://github.com/noppomario/uti"
    command = ["docker", "build", "--pull", "-t", image, "--label", label, "-f", files[0]]
    for key, value in arguments.items():
        command += ["--build-arg", f"{key}={value}"]
    subprocess.run([*command, "."], cwd=ROOT, check=True)
    if push:
        subprocess.run(["docker", "push", image], check=True)


def main():
    match sys.argv[1:]:
        case ["select"]:
            ready = published(IMAGES) if os.environ["READY"] == "true" else set()
            print(f"images={json.dumps(select(ready))}")
        case ["missing"]:
            print(json.dumps(sorted(IMAGES.keys() - published(IMAGES))))
        case ["all"]:
            print(json.dumps(sorted(IMAGES)))
        case ["build", name, *options] if name in IMAGES and options in ([], ["--push"]):
            build(name, bool(options))
        case _:
            sys.exit(__doc__)


if __name__ == "__main__":
    main()
