#!/bin/bash
# Installs or updates uti on Fedora (from COPR) and Ubuntu / Debian (the .deb
# files of the latest release), then runs `uti --setup`.
#
# Env: UTI_VERSION (default: the latest release; Ubuntu / Debian only),
# UTI_DOWNLOAD (where its files are).
set -euo pipefail

REPO="https://github.com/noppomario/uti"

die() {
    echo "Error: $*" >&2
    exit 1
}

install_fedora() {
    local pkgs=(uti uti-daemon)
    # Other desktops need no extension.
    ! rpm -q gnome-shell > /dev/null 2>&1 || pkgs+=(gnome-shell-extension-uti)
    echo "Installing ${pkgs[*]} from COPR (sudo)."
    sudo dnf -y copr enable noppomario/uti
    # dnf5 `install` leaves already installed packages as they are.
    sudo dnf -y install "${pkgs[@]}"
    sudo dnf -y upgrade "${pkgs[@]}"
}

install_debian() {
    local version=${UTI_VERSION:-} names name dir files=()
    if [ -z "$version" ]; then
        # releases/latest redirects to releases/tag/vX.Y.Z.
        version=$(curl -fsSLI -o /dev/null -w '%{url_effective}' "$REPO/releases/latest")
        version=${version##*/v}
    fi
    names=("uti_${version}_amd64.deb" "uti-daemon_${version}_amd64.deb")
    if [ "$(dpkg-query -W -f '${db:Status-Status}' gnome-shell 2> /dev/null)" = installed ]; then
        names+=("gnome-shell-extension-uti_${version}_all.deb")
    fi
    dir=$(mktemp -d)
    # shellcheck disable=SC2064 # the folder of now
    trap "rm -rf '$dir'" EXIT
    chmod 755 "$dir" # apt reads the files as another user
    echo "Downloading uti $version."
    for name in "${names[@]}"; do
        curl -fsSL -o "$dir/$name" "${UTI_DOWNLOAD:-$REPO/releases/download/v$version}/$name"
        files+=("$dir/$name")
    done
    echo "Installing ${names[*]} (sudo)."
    sudo apt-get update
    sudo apt-get install -y "${files[@]}"
}

# A function, so that an incomplete download runs nothing.
main() {
    local ID="" VERSION_ID="" tool
    [ "$(id -u)" != 0 ] || die "run this as yourself, without sudo; it asks for sudo itself"
    [ "$(uname -m)" = x86_64 ] || die "uti is built for x86_64 only"
    for tool in sudo systemctl; do
        command -v "$tool" > /dev/null || die "$tool not found"
    done
    # shellcheck source=/dev/null
    [ ! -r /etc/os-release ] || . /etc/os-release

    if [ -e /run/ostree-booted ]; then
        die "on Fedora Atomic, follow $REPO#-quick-start"
    elif command -v dnf > /dev/null; then
        install_fedora
    elif command -v apt-get > /dev/null; then
        if [ "$ID" = ubuntu ] && dpkg --compare-versions "$VERSION_ID" lt 26.04; then
            die "uti needs Ubuntu 26.04 or later (this is $VERSION_ID)"
        fi
        install_debian
    elif command -v pacman > /dev/null; then
        die "there is no package for Arch Linux and Omarchy yet: $REPO#-quick-start"
    else
        die "this Linux distribution is not supported: $REPO#-quick-start"
    fi
    echo
    uti --setup
}

main "$@"
