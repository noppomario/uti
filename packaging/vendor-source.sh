#!/bin/bash
# Writes the source of uti with its crates, for build services without network
# (deb/ppa.sh, obs/publish.sh): DIR/uti-VERSION/ and DIR/uti-VERSION.tar.xz,
# with the same bytes for the same commit.
#
# Usage: packaging/vendor-source.sh REF VERSION DIR
set -euo pipefail

ref=${1:?usage: vendor-source.sh REF VERSION DIR}
version=${2:?usage: vendor-source.sh REF VERSION DIR}
dir=$(realpath "${3:?usage: vendor-source.sh REF VERSION DIR}")
root=$(cd "$(dirname "$0")/.." && pwd)

git() { command git -c safe.directory="$root" -C "$root" "$@"; }
src="$dir/uti-$version"
mkdir -p "$src/.cargo"
git archive "$ref" | tar -x -C "$src"
(cd "$src" && cargo vendor --locked --quiet vendor > /dev/null)
cat > "$src/.cargo/config.toml" << 'CONFIG'
[source.crates-io]
replace-with = "vendored-sources"

[source.vendored-sources]
directory = "vendor"
CONFIG
tar -C "$dir" --sort=name --mtime="@$(git log -1 --format=%ct "$ref")" \
    --owner=0 --group=0 --numeric-owner -c "uti-$version" |
    xz -6 -T4 > "$src.tar.xz"
