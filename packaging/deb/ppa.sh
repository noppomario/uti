#!/bin/bash
# Builds one source package per released, supported Ubuntu from 26.04 on and
# uploads them to a Launchpad PPA, which builds the packages. A PPA takes
# sources only and builds without network, so the crates are vendored.
#
# Usage: packaging/deb/ppa.sh REF OUT_DIR [ppa:OWNER/NAME]
#
# REF is a vX.Y.Z tag, or any commit without a PPA. Without a PPA the packages
# are only built, unsigned. Uploading needs $PPA_GPG_PRIVATE_KEY: a key without
# passphrase that is registered in the Launchpad account. Versions the PPA
# already has are skipped, so a run can be repeated.
set -euo pipefail

ref=${1:?usage: ppa.sh REF OUT_DIR [ppa:OWNER/NAME]}
out=${2:?usage: ppa.sh REF OUT_DIR [ppa:OWNER/NAME]}
ppa=${3:-}
root=$(cd "$(dirname "$0")/../.." && pwd)
mkdir -p "$out"
out=$(realpath "$out")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

maintainer="uti <noreply@github.com>"
if [ -n "$ppa" ]; then
    [[ "$ref" =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "Error: $ref is not a release tag"; exit 1; }
    version=${ref#v}
    export GNUPGHOME="$work/gnupg"
    install -d -m 700 "$GNUPGHOME"
    printf '%s\n' "${PPA_GPG_PRIVATE_KEY:?PPA_GPG_PRIVATE_KEY is not set}" | gpg --batch --quiet --import
    keys=$(gpg --batch --list-secret-keys --with-colons)
    key=$(awk -F: '$1 == "fpr" { print $10; exit }' <<< "$keys")
    maintainer=$(awk -F: '$1 == "uid" { print $10; exit }' <<< "$keys")
else
    version=0.0.0
fi

# The same bytes for every run: a PPA refuses a changed .orig of a known version.
git() { command git -c safe.directory="$root" -C "$root" "$@"; }
src="$work/uti-$version"
mkdir -p "$src/.cargo"
git archive "$ref" | tar -x -C "$src"
(cd "$src" && cargo vendor --locked --quiet vendor > /dev/null)
cat > "$src/.cargo/config.toml" << 'CONFIG'
[source.crates-io]
replace-with = "vendored-sources"

[source.vendored-sources]
directory = "vendor"
CONFIG
tar -C "$work" --sort=name --mtime="@$(git log -1 --format=%ct "$ref")" \
    --owner=0 --group=0 --numeric-owner -c "uti-$version" |
    xz -6 -T4 > "$work/uti_$version.orig.tar.xz"

cp -R "$src/packaging/deb/debian" "$src/debian"
# "26.04 LTS" and "26.10" -> "26.04", "26.10", next to their code names.
releases=$(paste <(ubuntu-distro-info --supported -r | cut -d' ' -f1) <(ubuntu-distro-info --supported) |
    awk -v devel="$(ubuntu-distro-info --devel)" '$1 >= 26.04 && $2 != devel')
[ -n "$releases" ] || { echo "Error: no supported Ubuntu release found"; exit 1; }
while read -r number series; do
    full="$version-1~ubuntu$number.1"
    if [ -n "$ppa" ]; then
        name=${ppa#ppa:}
        known=$(curl -fsS "https://api.launchpad.net/devel/~${name%/*}/+archive/ubuntu/${name#*/}?ws.op=getPublishedSources&source_name=uti&exact_match=true&version=$full&ws.show=total_size")
        if [ "$known" != 0 ]; then
            echo "$full is already in $ppa"
            continue
        fi
    fi
    cat > "$src/debian/changelog" << CHANGELOG
uti ($full) $series; urgency=medium

  * Release $version: https://github.com/noppomario/uti/releases/tag/v$version

 -- $maintainer  $(date -R)
CHANGELOG
    (cd "$src" && dpkg-buildpackage -S -sa -d -nc --no-sign)
    if [ -n "$ppa" ]; then
        debsign -k"$key" "$work/uti_${full}_source.changes"
        dput "$ppa" "$work/uti_${full}_source.changes"
    fi
done <<< "$releases"
find "$work" -maxdepth 1 -type f -exec cp {} "$out/" \;
ls -l "$out"
