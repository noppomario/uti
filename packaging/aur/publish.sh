#!/usr/bin/env bash
# Usage: packaging/aur/publish.sh VERSION [--check]
#
# Runs as root in an archlinux:base-devel container (release.yml, ci.yml).
# Sets pkgver, fills in the checksum of the v$VERSION tag tarball and writes
# .SRCINFO. Default: pushes the result to the AUR with the key in
# $AUR_SSH_PRIVATE_KEY. --check: builds the packages instead (no push).
set -euo pipefail

version=${1:?usage: publish.sh VERSION [--check]}
mode=${2:-push}
src=$(cd "$(dirname "$0")" && pwd)

pacman -Syu --noconfirm --needed git openssh pacman-contrib
if [ "$mode" = --check ]; then
    # shellcheck source=/dev/null disable=SC2154
    (. "$src/PKGBUILD" && pacman -S --noconfirm --needed "${makedepends[@]}")
fi
id builder >/dev/null 2>&1 || useradd -m builder
work=$(mktemp -d)
cp "$src/PKGBUILD" "$src/uti-daemon.install" "$work/"
sed -i "s/^pkgver=.*/pkgver=$version/" "$work/PKGBUILD"
chown -R builder "$work"
as_builder() { su builder -c "cd '$work' && $1"; }
as_builder "updpkgsums"
as_builder "makepkg --printsrcinfo > .SRCINFO"

if [ "$mode" = --check ]; then
    # Dependencies are installed above; -d skips the runtime ones (gnome-shell).
    as_builder "makepkg -d --noconfirm"
    ls -l "$work"/*.pkg.tar.*
    exit 0
fi

: "${AUR_SSH_PRIVATE_KEY:?AUR_SSH_PRIVATE_KEY is not set}"
mkdir -p ~/.ssh
chmod 700 ~/.ssh
printf '%s\n' "$AUR_SSH_PRIVATE_KEY" > ~/.ssh/aur
chmod 600 ~/.ssh/aur
# SHA256:RFzBCUItH9LZS0cKB5UE6ceAYhBD5C8GeOBip8Z11+4 on
# https://archlinux.org/news/aur-migration-new-ssh-hostkeys/
echo "aur.archlinux.org ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIEuBKrPzbawxA/k2g6NcyV5jmqwJ2s+zpgZGZ7tpLIcN" > ~/.ssh/aur_host
# ssh takes the home folder from /etc/passwd, which is not $HOME in a job.
export GIT_SSH_COMMAND="ssh -i $HOME/.ssh/aur -o IdentitiesOnly=yes -o UserKnownHostsFile=$HOME/.ssh/aur_host -o StrictHostKeyChecking=yes"

repo=$(mktemp -d)
git clone ssh://aur@aur.archlinux.org/uti.git "$repo"
cp "$work/PKGBUILD" "$work/.SRCINFO" "$work/uti-daemon.install" "$repo/"
cd "$repo"
git add PKGBUILD .SRCINFO uti-daemon.install
if git diff --cached --quiet; then
    echo "AUR is already at $version"
    exit 0
fi
git -c user.name="uti release" -c user.email="noreply@github.com" \
    commit -m "Update to $version"
git push origin HEAD:master
