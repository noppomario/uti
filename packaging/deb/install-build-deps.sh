#!/bin/bash
# Installs what packaging/deb/build.sh needs on a fresh Ubuntu (26.04+) or
# Debian (testing) container; rustup installs the toolchain of
# rust-toolchain.toml on the first cargo call.
set -euo pipefail

export DEBIAN_FRONTEND=noninteractive
apt-get update
apt-get install -y --no-install-recommends ca-certificates git gcc libc6-dev pkg-config rustup \
    dpkg-dev libgtk-4-dev libadwaita-1-dev libgtk4-layer-shell-dev
