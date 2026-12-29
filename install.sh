#!/bin/bash
# Installs or updates uti, then runs `uti --setup`. It adds the package
# repository of the system, which later brings updates: COPR (Fedora), the PPA
# (Ubuntu) or the Open Build Service (Arch Linux, Omarchy). Debian gets the
# .deb files of the latest release.
set -euo pipefail

REPO="https://github.com/noppomario/uti"
EXTENSION="uti@noppomario.github.io"
PPA="ppa:noppomario/uti"
PPA_URL="https://ppa.launchpadcontent.net/noppomario/uti/ubuntu"
# The Open Build Service names the pacman repository after its project.
PACMAN_NAME="home_noppomario_uti_Arch"
PACMAN_URL="https://download.opensuse.org/repositories/home:/noppomario:/uti/Arch/x86_64"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
chmod 755 "$work" # apt reads the files as another user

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

# Whether the PPA has uti for the Ubuntu release $1: not for one that came out
# after uti, and adding it would break every later `apt-get update`.
ppa_has() {
    local status
    status=$(curl -sSL -o "$work/Packages.gz" -w '%{http_code}' "$PPA_URL/dists/$1/main/binary-amd64/Packages.gz") ||
        die "cannot reach $PPA_URL"
    case "$status" in
        200) gzip -dc "$work/Packages.gz" | grep -x 'Package: uti' > /dev/null ;;
        403 | 404) return 1 ;;
        *) die "$PPA_URL answers $status" ;;
    esac
}

# Ubuntu, Debian and what is based on them: ID and ID_LIKE are $1, the name of
# the Ubuntu release is $2.
install_debian() {
    local pkgs=(uti uti-daemon) adwaita version pkg arch files=()
    [ "$(dpkg-query -W -f '${db:Status-Status}' gnome-shell 2> /dev/null)" != installed ] ||
        pkgs+=(gnome-shell-extension-uti)
    echo "Reading the package lists (sudo)."
    sudo apt-get update
    adwaita=$(apt-cache show --no-all-versions libadwaita-1-0 2> /dev/null | sed -n 's/^Version: //p') || true
    dpkg --compare-versions "${adwaita:-0}" ge 1.9~ ||
        die "uti needs libadwaita 1.9: Ubuntu 26.04 or later"

    if [[ " $1 " == *" ubuntu "* ]] && ppa_has "$2"; then
        echo "Installing ${pkgs[*]} from $PPA (sudo)."
        command -v add-apt-repository > /dev/null || sudo apt-get install -y software-properties-common
        sudo add-apt-repository -y "$PPA"
        sudo apt-get install -y "${pkgs[@]}"
        return
    fi
    # releases/latest redirects to releases/tag/vX.Y.Z.
    version=$(curl -fsSLI -o /dev/null -w '%{url_effective}' "$REPO/releases/latest")
    version=${version##*/v}
    for pkg in "${pkgs[@]}"; do
        arch=amd64
        [ "$pkg" != gnome-shell-extension-uti ] || arch=all
        files+=("$work/${pkg}_${version}_$arch.deb")
        curl -fsSL -o "${files[-1]}" "$REPO/releases/download/v$version/${files[-1]##*/}"
    done
    echo "Installing ${pkgs[*]} $version (sudo)."
    sudo apt-get install -y "${files[@]}"
}

# Arch Linux, Omarchy and what is based on them.
install_arch() {
    local pkgs=(uti uti-daemon) key
    ! pacman -Q gnome-shell > /dev/null 2>&1 || pkgs+=(gnome-shell-extension-uti)
    echo "Adding the repository $PACMAN_NAME to /etc/pacman.conf (sudo)."
    # Every time: the key gets a new expiry date now and then.
    curl -fsSL -o "$work/uti.key" "$PACMAN_URL/$PACMAN_NAME.key"
    key=$(gpg --homedir "$work" --batch --show-keys --with-colons "$work/uti.key" |
        awk -F: '$1 == "fpr" && !n++ { print $10 }') || true
    [ -n "$key" ] || die "no key in $PACMAN_URL/$PACMAN_NAME.key"
    sudo pacman-key --add "$work/uti.key"
    sudo pacman-key --lsign-key "$key"
    if ! grep -qxF "[$PACMAN_NAME]" /etc/pacman.conf; then
        printf '\n[%s]\nSigLevel = Required\nServer = %s\n' "$PACMAN_NAME" "$PACMAN_URL" |
            sudo tee -a /etc/pacman.conf > /dev/null
    fi
    # Arch supports new packages only together with a full update. pacman asks
    # on the terminal, as stdin is this script.
    echo "Updating the system and installing ${pkgs[*]} (sudo)."
    if { : < /dev/tty; } 2> /dev/null; then
        # shellcheck disable=SC2024 # the user may read their terminal
        sudo pacman -Syu --needed "${pkgs[@]}" < /dev/tty
    else
        sudo pacman -Syu --needed --noconfirm "${pkgs[@]}"
    fi
}

# A function, so that an incomplete download runs nothing.
main() {
    local ID="" ID_LIKE="" VERSION_CODENAME="" UBUNTU_CODENAME=""
    [ "$(id -u)" != 0 ] || die "run this as yourself, without sudo; it asks for sudo itself"
    [ "$(uname -m)" = x86_64 ] || die "uti is built for x86_64 only"
    [ -d /run/systemd/system ] ||
        die "this system does not use systemd, which uti needs to run its double Ctrl and paste service"
    command -v sudo > /dev/null || die "sudo not found"
    # shellcheck source=/dev/null
    [ ! -r /etc/os-release ] || . /etc/os-release

    if [ -e /run/ostree-booted ]; then
        die "on Fedora Atomic, follow $REPO#-quick-start"
    # The distribution first: any of them may have the tool of another one.
    elif [[ " $ID $ID_LIKE " =~ \ (debian|ubuntu)\  ]] && command -v apt-get > /dev/null; then
        install_debian "$ID $ID_LIKE" "${UBUNTU_CODENAME:-$VERSION_CODENAME}"
    elif [[ " $ID $ID_LIKE " == *" arch "* ]] && command -v pacman > /dev/null; then
        install_arch
    elif command -v dnf > /dev/null; then
        install_fedora
    elif command -v apt-get > /dev/null; then
        install_debian "$ID $ID_LIKE" "${UBUNTU_CODENAME:-$VERSION_CODENAME}"
    elif command -v pacman > /dev/null; then
        install_arch
    else
        die "there are no uti packages for this Linux distribution: $REPO#-quick-start"
    fi
    # The one that this script put there before there were packages: GNOME
    # prefers it, so it would stay in use without updates.
    local old=~/.local/share/gnome-shell/extensions/$EXTENSION
    if [ -d "/usr/share/gnome-shell/extensions/$EXTENSION" ] && [ -d "$old" ] && [ ! -L "$old" ]; then
        echo "Removing the old copy of uti for GNOME in $old."
        rm -r "$old"
    fi
    echo
    uti --setup
}

main "$@"
