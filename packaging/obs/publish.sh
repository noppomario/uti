#!/bin/bash
# Sends the Arch Linux packages (packaging/aur/PKGBUILD) to the Open Build
# Service, which builds, signs and hosts them for pacman. It builds without
# network, so the source carries the crates.
#
# Usage: packaging/obs/publish.sh vX.Y.Z PROJECT
#        packaging/obs/publish.sh REF --check OUT_DIR
#
# PROJECT is home:NAME:uti, with NAME the account, and is created when missing.
# Needs osc 1.28 and $OBS_SSH_PRIVATE_KEY, a key without passphrase that is
# registered in SUSEID for that account; fails when a build does.
# --check builds the same files into OUT_DIR as OBS does, without network: as
# root in an archlinux:base-devel container.
set -euo pipefail

usage="usage: publish.sh vX.Y.Z PROJECT | REF --check OUT_DIR"
ref=${1:?$usage}
project=${2:?$usage}
root=$(cd "$(dirname "$0")/../.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

if [ "$project" = --check ]; then
    out=${3:?$usage}
    version=0.0.0
    # shellcheck source=/dev/null disable=SC2154
    (
        . "$root/packaging/aur/PKGBUILD"
        pacman -T git "${makedepends[@]}" > /dev/null || pacman -Syu --noconfirm --needed git "${makedepends[@]}"
    )
else
    [[ "$ref" =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "Error: $ref is not a release tag"; exit 1; }
    version=${ref#v}
fi

files="$work/files"
mkdir "$files" "$work/source"
"$root/packaging/vendor-source.sh" "$ref" "$version" "$work/source"
mv "$work/source/uti-$version.tar.xz" "$files/"
cp "$root/packaging/aur/PKGBUILD" "$root/packaging/aur/uti-daemon.install" "$files/"
sum=$(sha256sum "$files/uti-$version.tar.xz" | cut -d' ' -f1)
sed -i "s/^pkgver=.*/pkgver=$version/
    s/^source=.*/source=(\"uti-$version.tar.xz\")/; s/^sha256sums=.*/sha256sums=('$sum')/" "$files/PKGBUILD"

if [ "$project" = --check ]; then
    id builder > /dev/null 2>&1 || useradd -m builder
    chmod 755 "$work"
    # CI keeps what Cargo compiled: BUILDDIR, as it needs the same path each time.
    chown -R builder "$files" ${CARGO_BUILD_BUILD_DIR:+"$CARGO_BUILD_BUILD_DIR"}
    # -d: the runtime dependencies (gnome-shell) are not needed to build.
    unshare --net su builder -c "cd '$files' && BUILDDIR=~/build PKGDEST='$files' makepkg -d --noconfirm"
    mkdir -p "$out"
    cp "$files"/*.pkg.tar.* "$out/"
    ls -l "$out"
    exit 0
fi

user=${project#home:}
user=${user%%:*}
export OSC_CONFIG="$work/oscrc"
(
    umask 077
    printf '%s\n' "${OBS_SSH_PRIVATE_KEY:?OBS_SSH_PRIVATE_KEY is not set}" > "$work/key"
    # The credentials manager is the one with which osc does not want a password.
    cat > "$OSC_CONFIG" << OSCRC
[general]
apiurl = https://api.opensuse.org
cookiejar = $work/cookies

[https://api.opensuse.org]
user = $user
sshkey = $work/key
credentials_mgr_class = osc.credentials.TransientCredentialsManager
OSCRC
)
osc meta prj "$project" -F - << META
<project name="$project">
  <title>uti</title>
  <description>Clipboard history, snippets and app launcher in one popup: https://github.com/noppomario/uti</description>
  <person userid="$user" role="maintainer"/>
  <repository name="Arch">
    <path project="Arch:Extra" repository="standard"/>
    <arch>x86_64</arch>
  </repository>
</project>
META
# rustup provides cargo too, and OBS does not choose by itself.
osc meta prjconf "$project" -F - <<< "Prefer: rust"
osc meta pkg "$project" uti -F - << META
<package name="uti" project="$project">
  <title>uti</title>
  <description>packaging/aur/PKGBUILD of https://github.com/noppomario/uti</description>
</package>
META
# pacman refuses packages of an expired key.
if ! osc signkey --extend "$project" 2>&1 | tee "$work/signkey"; then
    if grep -q "does not have a key" "$work/signkey"; then
        osc signkey --create "$project"
    else
        echo "::warning::The signing key of $project was not extended; check its expiry date"
    fi
fi

cd "$work"
osc checkout "$project" uti -o checkout
cd checkout
rm -f -- *
cp "$files"/* .
osc addremove
if [ -z "$(osc status)" ]; then
    echo "$project already has $version; building it again"
    osc rebuildpac "$project" uti
else
    osc commit -m "Release $version"
fi
# The old result stands until OBS has noticed the change, and --watch would
# count it with --fail-on-error.
sleep 60
osc results --watch "$project" uti
if ! osc results --fail-on-error "$project" uti; then
    osc results --verbose "$project" uti
    exit 1
fi
