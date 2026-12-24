#!/usr/bin/env bash
# Checks install.sh and `uti --setup` as a new user has them: the .deb files in
# a container with systemd, a user with sudo, a new login, and a running
# uti-daemon.
# Usage: tools/e2e/first-setup.sh DEB_DIR [IMAGE] (needs docker; IMAGE: default
# ubuntu:26.04)
set -euo pipefail

root="$(cd "$(dirname "$0")/../.." && pwd)"
debs="$(realpath "${1:?usage: first-setup.sh DEB_DIR [IMAGE]}")"
version="$(basename "$debs"/uti_*_amd64.deb _amd64.deb)"
version="${version#uti_}"
name="uti-first-setup-$$"

fail() {
  echo "FAIL $*" >&2
  as_user 'systemctl --user status uti-daemon.service; journalctl --user -n 30' >&2 || true
  exit 1
}
in_box() { docker exec "$name" "$@"; }
# As the user in their session, like a terminal in GNOME.
as_user() {
  docker exec -u tester -w /home/tester -e HOME=/home/tester -e XDG_CURRENT_DESKTOP="${session:-ubuntu:GNOME}" \
    -e XDG_RUNTIME_DIR=/run/user/1500 -e DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1500/bus "$name" bash -c "$1"
}
in_group() { [[ " $(as_user 'id -nG tester') " == *" input "* ]]; }
# As in the README, with the files of this commit.
install_sh() {
  as_user "curl -fsSL file:///install.sh | UTI_VERSION=$version UTI_DOWNLOAD=file:///debs bash" 2>&1
}
login() {
  in_box systemctl restart user@1500.service
  # What the desktop starts at login.
  as_user 'systemctl --user start e2e-session.target'
}
setting() { as_user "gsettings get org.gnome.shell $1"; }

docker build -q -t uti-first-setup --build-arg IMAGE="${2:-ubuntu:26.04}" - >/dev/null <<'EOF'
ARG IMAGE
FROM $IMAGE
# archive.ubuntu.com can be very slow; the first mirror is next to GitHub's runners.
RUN printf 'http://azure.archive.ubuntu.com/ubuntu/\tpriority:1\nhttp://archive.ubuntu.com/ubuntu/\tpriority:2\n' > /etc/apt/mirrors.txt && \
  sed -i 's|^URIs: .*|URIs: mirror+file:/etc/apt/mirrors.txt|' /etc/apt/sources.list.d/ubuntu.sources
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
  curl systemd systemd-sysv dbus-user-session libpam-systemd sudo dconf-gsettings-backend dconf-service \
  libglib2.0-bin gnome-shell
EOF
trap 'docker rm -f "$name" >/dev/null' EXIT
docker run -d --name "$name" --privileged --cgroupns=private --tmpfs /run -v "$debs:/debs:ro" -v "$root/install.sh:/install.sh:ro" \
  uti-first-setup /sbin/init >/dev/null
for _ in $(seq 60); do
  state="$(in_box systemctl is-system-running 2>/dev/null || true)"
  [[ $state != running && $state != degraded ]] || break
  sleep 0.5
done
in_box bash -ec '
  umask 022
  useradd -m -u 1500 -s /bin/bash tester
  echo "tester ALL=(ALL) NOPASSWD: ALL" >/etc/sudoers.d/tester
  printf "[Unit]\nBindsTo=graphical-session.target\n" >/etc/systemd/user/e2e-session.target'
login

in_box bash -c 'DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends /debs/uti_*.deb' >/dev/null
! as_user 'uti --setup' || fail "setup without uti-daemon succeeds"
! in_group || fail "setup without uti-daemon adds the group"
echo "ok   an incomplete installation is refused"

! in_box bash /install.sh || fail "install.sh runs as root"
! in_box uti --setup || fail "setup runs as root"
echo "ok   root is refused"

as_user "gsettings set org.gnome.shell enabled-extensions \"['other@example.com']\"
  gsettings set org.gnome.shell disabled-extensions \"['uti@noppomario.github.io']\""
out="$(install_sh)" || fail "install.sh: $out"
tail -12 <<<"$out"
[[ $out == *"Log out and back in"* ]] || fail "setup does not ask for a new login"
in_box dpkg -s uti-daemon gnome-shell-extension-uti >/dev/null || fail "packages missing"
in_group || fail "not in the group"
[[ "$(as_user 'systemctl --user is-enabled uti-daemon.service')" == enabled ]] || fail "service not enabled"
[[ "$(setting enabled-extensions)" == "['other@example.com', 'uti@noppomario.github.io']" ]] || fail "extension not enabled"
[[ "$(setting disabled-extensions)" == "@as []" ]] || fail "extension still disabled"
echo "ok   packages, group, service and extension"

as_user 'gsettings reset org.gnome.shell enabled-extensions'
session=KDE as_user 'uti --setup' || fail "setup on KDE"
[[ "$(setting enabled-extensions)" == "@as []" ]] || fail "setup on KDE changes GNOME"
echo "ok   GNOME's settings are left alone elsewhere"

# Containers have the host's devices, with the host's groups.
in_box bash -c 'chgrp input /dev/input/event* /dev/uinput; chmod 660 /dev/input/event* /dev/uinput' 2>/dev/null || true
login
sleep 2
[[ "$(as_user 'systemctl --user is-active uti-daemon.service')" == active ]] || fail "daemon not running after login"
[[ "$(as_user 'gdbus call --session -d org.freedesktop.DBus -o /org/freedesktop/DBus -m org.freedesktop.DBus.NameHasOwner io.github.noppomario.uti.Daemon')" == *true* ]] ||
  fail "daemon not on the bus"
echo "ok   the daemon runs after the next login"

as_user 'uti --setup' >/dev/null || fail "setup after login"
out="$(install_sh)" || fail "install.sh again: $out"
[[ $out == *"Start uti and press Ctrl twice"* && $out != *"Adding tester"* ]] || fail "install.sh again: $out"
echo "ok   running it again changes nothing"
