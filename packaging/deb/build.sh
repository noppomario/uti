#!/bin/bash
# Builds the Debian / Ubuntu packages of packaging/deb/debian from this
# checkout with the distribution's Rust, as the PPA does (ppa.sh). Run on the
# oldest target release (Ubuntu 26.04) after install-build-deps.sh.
#
# Usage: packaging/deb/build.sh VERSION OUT_DIR
set -euo pipefail

version=${1:?usage: build.sh VERSION OUT_DIR}
out=${2:?usage: build.sh VERSION OUT_DIR}
command -v dh > /dev/null || { echo "Error: dh not found (run packaging/deb/install-build-deps.sh)"; exit 1; }
cd "$(dirname "$0")/../.."
[ ! -e debian ] || { echo "Error: debian/ exists in the repository root"; exit 1; }
mkdir -p "$out"
out=$(realpath "$out")

trap 'rm -rf debian' EXIT
cp -R packaging/deb/debian debian
cat > debian/changelog << CHANGELOG
uti ($version) unstable; urgency=medium

  * Release $version.

 -- uti <noreply@github.com>  $(date -R)
CHANGELOG
dpkg-checkbuilddeps
DEB_OUT="$out" DEB_BUILD_OPTIONS=noautodbgsym debian/rules binary
ls -l "$out"
