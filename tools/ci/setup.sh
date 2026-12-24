#!/usr/bin/env bash
# Installs what a job of ci.yml needs in a container of a plain distribution.
# images.yml keeps the results as ready containers, in which this does nothing.
# Usage: tools/ci/setup.sh ENVIRONMENT (a name in tools/src/images.rs)
set -euo pipefail

environment="${1:?usage: setup.sh ENVIRONMENT}"
[[ "$(cat /etc/uti-ci 2>/dev/null)" != "$environment" ]] || exit 0
cd "$(dirname "$0")/../.."

# shellcheck source=/dev/null
. /etc/os-release
if [[ $ID == ubuntu ]]; then
  # As on the runner itself: Azure's mirror first. archive.ubuntu.com can be
  # slow enough (0.4 MB/s) to hold up a run for half an hour.
  printf 'http://azure.archive.ubuntu.com/ubuntu/\tpriority:1\nhttp://archive.ubuntu.com/ubuntu/\tpriority:2\n' >/etc/apt/mirrors.txt
  sed -i 's|^URIs: .*|URIs: mirror+file:/etc/apt/mirrors.txt|' /etc/apt/sources.list.d/ubuntu.sources
fi
# minrate and timeout: leave a slow mirror for another one.
dnf=(dnf -y --setopt=install_weak_deps=False --setopt=minrate=100k --setopt=timeout=10)

case "$environment" in
  rpm-*)
    "${dnf[@]}" install git cargo rpm-build
    "${dnf[@]}" builddep packaging/uti.spec
    ;;
  deb) packaging/deb/install-build-deps.sh ;;
  arch)
    # shellcheck source=/dev/null disable=SC2154
    (. packaging/aur/PKGBUILD && pacman -Syu --noconfirm --needed git "${makedepends[@]}")
    ;;
  ubuntu-gnome)
    tools/e2e/setup.sh gnome
    apt-get install -y --no-install-recommends ca-certificates gh
    ;;
  *-gnome | *-kwin | *-sway | *-hyprland) tools/e2e/setup.sh "${environment##*-}" ;;
  *) echo "unknown environment: $environment" >&2; exit 1 ;;
esac
