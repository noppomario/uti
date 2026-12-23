#!/usr/bin/env bash
# Installs what tools/e2e/run.sh needs for a desktop in a fresh container:
# Fedora (gnome, kwin, sway), Arch (hyprland) or Ubuntu (gnome).
# Usage: tools/e2e/setup.sh DESKTOP
set -euo pipefail

desktop="${1:?usage: setup.sh DESKTOP}"
# shellcheck source=/dev/null
. /etc/os-release
case "$ID" in
  fedora)
    case "$desktop" in
      gnome) packages=(gnome-shell gnome-control-center) ;;
      kwin) packages=(kwin-wayland libglvnd-gles python3-pywayland plasma-wayland-protocols-devel) ;;
      sway) packages=(sway wtype grim python3-pywayland) ;;
      *) echo "no packages for $desktop on Fedora" >&2; exit 1 ;;
    esac
    # minrate and timeout: leave a slow mirror for another one; one has taken 10 minutes.
    dnf install -y --setopt=install_weak_deps=False --setopt=keepcache=True --setopt=minrate=100k --setopt=timeout=10 \
      git gcc rustup gtk4-devel libadwaita-devel gtk4-layer-shell-devel wayland-devel \
      gjs dbus-daemon python3 procps-ng adwaita-icon-theme adwaita-sans-fonts \
      google-noto-sans-cjk-vf-fonts "${packages[@]}"
    ;;
  arch)
    [[ "$desktop" == hyprland ]] || { echo "no packages for $desktop on Arch" >&2; exit 1; }
    pacman -Syu --noconfirm --needed git gcc pkgconf rustup gtk4 libadwaita gtk4-layer-shell \
      wayland gjs dbus python python-pywayland adwaita-icon-theme adwaita-fonts mesa \
      hyprland wtype grim
    ;;
  ubuntu)
    [[ "$desktop" == gnome ]] || { echo "no packages for $desktop on Ubuntu" >&2; exit 1; }
    apt-get update
    DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
      gnome-shell gnome-control-center gjs dbus-daemon libglib2.0-bin python3 procps \
      adwaita-icon-theme fonts-adwaita-sans fonts-noto-cjk
    ;;
  *) echo "unknown distribution: $ID" >&2; exit 1 ;;
esac
