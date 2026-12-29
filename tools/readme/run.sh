#!/usr/bin/env bash
# Does what README.md says, as a new user: installs uti with the script,
# removes it, installs it by hand. The commands come from README.md as they
# stand (blocks.toml); the hosts they use are replaced by Caddy, with the
# packages in PKG_DIR (repository.sh).
# Usage: tools/readme/run.sh fedora|ubuntu|arch IMAGE PKG_DIR (needs docker)
set -euo pipefail

usage="usage: run.sh fedora|ubuntu|arch IMAGE PKG_DIR"
system=${1:?$usage}
image=${2:?$usage}
pkgs=$(realpath "${3:?$usage}")
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
box="uti-readme-$$"
tools=(cargo run -q --manifest-path "$root/Cargo.toml" -p uti-tools --locked --)
! command -v uti-tools >/dev/null || tools=(uti-tools)
# GNOME, except on Arch, where Omarchy is the one that counts.
desktop=GNOME
[[ $system != arch ]] || desktop=Hyprland

fail() {
  echo "FAIL $*" >&2
  as_user 'systemctl --user status uti-daemon.service; journalctl --user -n 30' >&2 || true
  docker exec "$box" cat /tmp/caddy.log >&2 || true
  exit 1
}
in_box() { docker exec "$box" "$@"; }
# As the user in their session, like a terminal there.
as_user() {
  docker exec -i -u tester -w /home/tester -e HOME=/home/tester -e USER=tester -e "XDG_CURRENT_DESKTOP=${session:-$desktop}" \
    -e XDG_RUNTIME_DIR=/run/user/1500 -e DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1500/bus "$box" bash -c "$1"
}
# The commands of a step as in README.md. Questions are answered with yes, on
# Fedora with yes or 1 in turn: `dnf copr enable` asks for a number too, and
# dnf asks again after a wrong answer.
answers=y
[[ $system != fedora ]] || answers=$'y\n1'
step() {
  local commands
  commands=$("${tools[@]}" readme show "$system" "$1")
  [[ -n $commands ]] || fail "$1: no commands in README.md"
  echo "-- $1" >&2
  echo "$commands" >&2
  as_user "yes $(printf '%q' "$answers") 2>/dev/null | timeout 180 bash -ec $(printf '%q' "$commands")" 2>&1 |
    tail -c 5000 || fail "$1"
}
# shellcheck disable=SC2016
installed() {
  case "$system" in
    fedora) in_box rpm -q "$1" ;;
    ubuntu) [[ "$(in_box dpkg-query -W -f '${db:Status-Status}' "$1" 2>/dev/null)" == installed ]] ;;
    arch) in_box pacman -Q "$1" ;;
  esac >/dev/null 2>&1
}
in_group() { [[ " $(as_user 'id -nG tester') " == *" input "* ]]; }
enabled() { [[ "$(as_user 'systemctl --user is-enabled uti-daemon.service' 2>/dev/null)" == enabled ]]; }
setting() { as_user "gsettings get org.gnome.shell $1"; }
login() {
  in_box systemctl restart user@1500.service || {
    in_box journalctl -n 40 --no-pager >&2
    fail "no session for the user"
  }
  # What the desktop starts at login.
  as_user 'systemctl --user start e2e-session.target'
}
ok() { echo "ok   $*"; }

check_installed() {
  for package in uti uti-daemon; do installed "$package" || fail "$1: $package is missing"; done
  in_group || fail "$1: not in the group"
  enabled || fail "$1: service not enabled"
  if [[ $desktop == GNOME ]]; then
    installed gnome-shell-extension-uti || fail "$1: extension missing"
    [[ "$(setting enabled-extensions)" == *"'uti@noppomario.github.io'"* ]] || fail "$1: extension not enabled"
  else
    ! installed gnome-shell-extension-uti || fail "$1: extension installed without GNOME"
  fi
  # Containers have the host's devices, with the host's groups.
  in_box bash -c 'chgrp input /dev/input/event* /dev/uinput; chmod 660 /dev/input/event* /dev/uinput' 2>/dev/null || true
  login
  for _ in $(seq 20); do
    [[ "$(as_user "gdbus call --session -d org.freedesktop.DBus -o /org/freedesktop/DBus \
      -m org.freedesktop.DBus.NameHasOwner io.github.noppomario.uti.Daemon")" != *true* ]] || break
    sleep 0.5
  done
  [[ "$(as_user 'systemctl --user is-active uti-daemon.service')" == active ]] || fail "$1: daemon not running after login"
  as_user 'uti --version' >/dev/null || fail "$1: uti does not start"
  ok "$1: packages, group, service, extension, and the daemon runs after the next login"
}

# A ready one (tools/src/images.rs) comes from the Dockerfile, too.
if [[ $image == ghcr.io/* ]]; then
  docker pull -q "$image" >/dev/null
  docker tag "$image" "uti-readme-$system"
else
  # A mirror that sends next to nothing: start again, with new connections.
  build() {
    timeout "$1" docker build --progress plain -t "uti-readme-$system" --build-arg "BASE=$image" \
      --build-arg "SYSTEM=$system" - <"$here/Dockerfile" >&2
  }
  build 240 || build 300
fi
trap 'docker rm -f "$box" >/dev/null' EXIT
docker run -d --name "$box" --privileged --cgroupns=private --tmpfs /run --tmpfs /tmp:exec \
  -v "$(mise which caddy):/usr/local/bin/caddy:ro" -v "$pkgs:/pkgs:ro" -v "$root:/src:ro" "uti-readme-$system" >/dev/null
for _ in $(seq 60); do
  state=$(in_box systemctl is-system-running 2>/dev/null || true)
  [[ $state != running && $state != degraded ]] || break
  sleep 0.5
done
in_box /src/tools/readme/repository.sh "$system" || fail "the stand-in does not start"
# Without a login, systemd ends the user's services some seconds after a
# package has restarted the daemon.
in_box systemd-run -q --unit=tester-login -p User=tester -p PAMName=login sleep infinity || fail "no login"
login

script=$("${tools[@]}" readme show "$system" script)
if out=$(in_box bash -c "$script" 2>&1); then fail "the script runs as root: $out"; fi
ok "root is refused"

[[ $desktop != GNOME ]] || as_user "gsettings set org.gnome.shell enabled-extensions \"['other@example.com']\"
  gsettings set org.gnome.shell disabled-extensions \"['uti@noppomario.github.io']\""
out=$(step script) || fail "script: $out"
tail -5 <<<"$out"
[[ $out == *"Log out and back in"* ]] || fail "setup does not ask for a new login: $out"
if [[ $desktop == GNOME ]]; then
  [[ "$(setting enabled-extensions)" == "['other@example.com', 'uti@noppomario.github.io']" ]] || fail "extensions"
  [[ "$(setting disabled-extensions)" == "@as []" ]] || fail "extension still disabled"
  as_user 'gsettings reset org.gnome.shell enabled-extensions'
  session=KDE as_user 'uti --setup' >/dev/null || fail "setup on KDE"
  [[ "$(setting enabled-extensions)" == "@as []" ]] || fail "setup on KDE changes GNOME"
  as_user 'uti --setup' >/dev/null
fi
check_installed script

# What the packages do not see: a copy that the script put there long ago.
old=/home/tester/.local/share/gnome-shell/extensions/uti@noppomario.github.io
as_user "mkdir -p $old"
daemon() { as_user 'systemctl --user show -p MainPID --value uti-daemon.service'; }
before=$(daemon)
case "$system" in
  fedora) in_box dnf -y reinstall uti-daemon ;;
  ubuntu) in_box apt-get install -y --reinstall uti-daemon ;;
  arch) in_box pacman -S --noconfirm uti-daemon ;;
esac >/dev/null 2>&1 || fail "reinstalling uti-daemon"
for _ in $(seq 20); do
  [[ "$(daemon)" == "$before" || "$(daemon)" == 0 ]] || break
  sleep 0.5
done
[[ "$(daemon)" != "$before" && "$(daemon)" != 0 ]] || fail "an update does not restart the daemon"
ok "an update restarts the daemon"

out=$(step script) || fail "script again: $out"
[[ $out == *"Start uti and press Ctrl twice"* && $out != *"Adding tester"* ]] || fail "script again: $out"
[[ $desktop != GNOME ]] || ! in_box test -e "$old" || fail "the old copy of the extension is still there: $out"
ok "the script again changes nothing"

for name in $("${tools[@]}" readme list "$system"); do
  case "$name" in
    script) ;;
    remove)
      out=$(step remove) || fail "$out"
      for package in uti uti-daemon gnome-shell-extension-uti; do
        ! installed "$package" || fail "$package is still installed: $out"
      done
      ! enabled || fail "the service is still enabled"
      ! in_box grep -rqi noppomario /etc/yum.repos.d /etc/apt/sources.list.d /etc/pacman.conf 2>/dev/null ||
        fail "the repository is still there"
      ok "remove: packages, service and repository are gone"
      ;;
    leave-group)
      out=$(step leave-group) || fail "$out"
      ! in_group || fail "still in the group"
      ok "leave-group"
      ;;
    manual)
      out=$(step manual) || fail "$out"
      check_installed manual
      ;;
    *)
      out=$(step "$name") || fail "$out"
      ok "$name"
      ;;
  esac
done

# What README.md does not say.
remove_package() {
  case "$system" in
    fedora) in_box dnf -y remove "$@" ;;
    ubuntu) in_box apt-get remove -y "$@" ;;
    arch) in_box pacman -R --noconfirm "$@" ;;
  esac >/dev/null
}
in_box gpasswd -d tester input >/dev/null
remove_package uti-daemon
! as_user 'uti --setup' 2>/dev/null || fail "setup without uti-daemon succeeds"
! in_group || fail "setup without uti-daemon adds the group"
ok "an incomplete installation is refused"

remove_package uti
if [[ $system == ubuntu ]]; then
  remove_package gnome-shell-extension-uti
  # The files of the release, where the PPA has nothing.
  files() {
    in_box bash -c "rm -f /etc/apt/sources.list.d/noppomario-*; $2"
    out=$(step script) || fail "script on $1: $out"
    for package in uti uti-daemon gnome-shell-extension-uti; do installed "$package" || fail "$1: $package is missing: $out"; done
    ! in_box grep -rqi noppomario /etc/apt/sources.list.d || fail "the PPA is added on $1"
    ok "$1 gets the files of the release"
  }
  files "an Ubuntu newer than uti, with dnf" 'sed -i "s/^\(VERSION\|UBUNTU\)_CODENAME=.*/\1_CODENAME=zany/" /etc/os-release
    ln -s /bin/false /usr/local/bin/dnf'
  remove_package uti uti-daemon gnome-shell-extension-uti
  files Debian 'sed -i "s/^ID=.*/ID=debian/; /^ID_LIKE=/d" /etc/os-release'
else
  in_box bash -c 'rm -rf /var/cache/pacman/pkg/uti-* /var/cache/libdnf5/*'
  in_box find /standin \( -name 'uti-[0-9]*.rpm' -o -name 'uti-[0-9]*.pkg.tar.*' ! -name '*.sig' \) -exec truncate -s +1 {} +
  if out=$(step script 2>&1) || installed uti; then fail "a changed package is installed"; fi
  # For that reason, not because something else went wrong.
  grep -Eqi 'checksum|signature|corrupted|invalid|size' <<<"$out" || fail "a changed package: $out"
  ok "a changed package is refused"
fi

if out=$(docker run --rm -v "$root:/src:ro" "uti-readme-$system" su tester -c 'bash /src/install.sh' 2>&1); then
  fail "runs without systemd"
fi
[[ $out == *"does not use systemd"* ]] || fail "without systemd: $out"
ok "a system without systemd is refused"
echo "All of README.md works on $system"
