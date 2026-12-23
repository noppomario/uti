#!/usr/bin/env bash
# Checks install.sh on Arch Linux with packages of this commit in a signed
# repository like the Open Build Service's. `uti --setup` needs a session and
# is checked by first-setup.sh.
# Usage: tools/e2e/install-arch.sh PKG_DIR (as root in an archlinux:base-devel
# container; packages from packaging/obs/publish.sh --check)
set -euo pipefail

root="$(cd "$(dirname "$0")/../.." && pwd)"
pkgs="$(realpath "${1:?usage: install-arch.sh PKG_DIR}")"
name=home_noppomario_uti_Arch
fail() { echo "FAIL $*" >&2; exit 1; }

repo="$(mktemp -d)"
chmod 755 "$repo"
GNUPGHOME="$(mktemp -d)"
export GNUPGHOME
gpg --batch --quiet --passphrase '' --quick-gen-key 'uti test <test@example.com>' default default 1d
gpg --batch --quiet --armor --export >"$repo/$name.key"
cp "$pkgs"/uti-[0-9]*.pkg.tar.* "$pkgs"/uti-daemon-*.pkg.tar.* "$pkgs"/gnome-shell-extension-uti-*.pkg.tar.* "$repo/"
for file in "$repo"/*.pkg.tar.*; do gpg --batch --quiet --detach-sign "$file"; done
repo-add --quiet --sign "$repo/$name.db.tar.gz" "$repo"/*.pkg.tar.*[!g]
unset GNUPGHOME

pacman-key --init
pacman-key --populate archlinux
id tester >/dev/null 2>&1 || useradd -m tester
echo 'tester ALL=(ALL) NOPASSWD: ALL' >/etc/sudoers.d/tester
chmod 440 /etc/sudoers.d/tester
install_sh() { su tester -c "UTI_PACMAN='$1' setsid -w bash" <"$root/install.sh" 2>&1; }

rm -rf /run/systemd/system
out="$(install_sh "file://$repo")" && fail "runs without systemd"
[[ $out == *"does not use systemd"* ]] || fail "without systemd: $out"
! grep -q "$name" /etc/pacman.conf || fail "changes pacman.conf without systemd"
echo "ok   a system without systemd is refused"

mkdir -p /run/systemd/system
for run in first second; do
  out="$(install_sh "file://$repo")" || true
  pacman -Q uti uti-daemon || fail "$run run: $out"
  [[ "$(grep -cxF "[$name]" /etc/pacman.conf)" == 1 ]] || fail "$run run: repository entries"
done
! pacman -Q gnome-shell-extension-uti 2>/dev/null || fail "extension installed without GNOME"
uti --version || fail "uti does not start"
echo "ok   the repository, its key and the packages; again without changes"

pacman -R --noconfirm uti-daemon uti
rm -rf /var/cache/pacman/pkg/uti-*
for file in "$repo"/uti-[0-9]*.pkg.tar.*[!g]; do printf x >>"$file"; done
out="$(install_sh "file://$repo")" && fail "installs a changed package"
! pacman -Q uti 2>/dev/null || fail "installs a changed package"
echo "ok   a changed package is refused"
