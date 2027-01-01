#!/usr/bin/env bash
# End-to-end checks of the GTK app in a headless desktop on a private session
# bus: a scenario of e2e/ moves the pointer and types through the compositor
# and asserts on the app's `debug-state`.
# Each scenario gets its own desktop, app, output folder and
# `fixtures/<scenario>.launcher.json` (else `fixtures/launcher.json`); one that
# fails is run again alone, as a busy machine misses hover delays.
# Usage: tools/e2e/run.sh [scenario..] (default: those spec.toml has for the desktop)
# Env: E2E_DESKTOP (gnome, kwin, sway, hyprland; default gnome), E2E_JOBS
# (scenarios at once, default 1), E2E_ONCE (1: do not run failed ones again),
# E2E_REPEAT (how often each has to pass, default 1), E2E_OUT (output folder, default target/e2e), E2E_SIZE
# (theme.size, default normal), E2E_LANG (language, default en; scenarios
# check English texts), E2E_BIN (an installed uti to check, default a debug
# build), E2E_TEST (the built scenarios of e2e/, needed with E2E_BIN),
# E2E_DAEMON (a uti-daemon to detect double Ctrl on /dev/uinput; default its
# signal; needs root), E2E_CARDS (DRM devices for Hyprland, one for each of
# E2E_JOBS: displays.sh), E2E_OLD (the uti to upgrade from, for the scenario
# upgrade), E2E_ANY_SHELL (true: load uti for GNOME in a GNOME
# Shell its metadata.json does not list).
set -euo pipefail

root="$(cd "$(dirname "$0")/../.." && pwd)"
here="$root/tools/e2e"
work="$(realpath -m "${E2E_OUT:-$root/target/e2e}")"
desktop="${E2E_DESKTOP:-gnome}"
case "$desktop" in
  gnome) needs=(gnome-shell) current=GNOME ;;
  kwin) needs=(kwin_wayland) current=KDE ;;
  sway) needs=(sway wtype grim) current=sway ;;
  hyprland) needs=(Hyprland hyprctl wtype grim) current=Hyprland ;;
  *) echo "unknown E2E_DESKTOP: $desktop" >&2; exit 1 ;;
esac

if [[ -z "${E2E_INNER:-}" ]]; then
  for tool in gjs "${needs[@]}"; do
    command -v "$tool" >/dev/null || { echo "$tool is required" >&2; exit 1; }
  done
  [[ -n "${E2E_BIN:-}" ]] || cargo build -p uti --locked
  if [[ -z "${E2E_TEST:-}" ]]; then
    built="$(cd "$root" && cargo test -p uti-e2e --test scenarios --no-run --locked 2>&1)" || { echo "$built" >&2; exit 1; }
    E2E_TEST="$(cd "$root" && realpath "$(sed -n 's/.*Executable.*(\(.*\))/\1/p' <<<"$built")")"
    export E2E_TEST
  fi
  scenarios=()
  for scenario in "$@"; do scenarios+=("$(basename "${scenario%.*}")"); done
  if [[ ${#scenarios[@]} -eq 0 ]]; then
    names="$(cargo run -q -p uti-tools --locked -- scenarios "$desktop")"
    mapfile -t scenarios <<<"$names"
  fi
  # Emptied each time: only what is one of its folders.
  if [[ $work != "$root/target/e2e" && ! -e $work/.uti-e2e && -n "$(ls -A "$work" 2>/dev/null)" ]]; then
    echo "E2E_OUT=$work has files that are not from here" >&2
    exit 1
  fi
  rm -rf "$work"
  mkdir -p "$work"
  touch "$work/.uti-e2e"
  # One scenario in a desktop of its own; its checks go to <scenario>.txt.
  # In a subshell, whose end makes its card free again.
  run_one() (
    local name=$1 out started=$SECONDS card own=()
    while [[ -n "${E2E_CARDS:-}" ]]; do
      for card in $E2E_CARDS; do
        mkdir "$work/.${card##*/}" 2>/dev/null || continue
        # shellcheck disable=SC2064  # this card
        trap "rmdir '$work/.${card##*/}'" EXIT
        export AQ_DRM_DEVICES=$card
        # The only one it sees: who looks at a card first, as Mesa does at all
        # of them, takes it away from the Hyprland that is to draw on it.
        # shellcheck disable=SC2016  # expanded by the inner shell
        own=(unshare --mount sh -ec 'minor=$((0x$(stat -c %T "$AQ_DRM_DEVICES")))
          mount -t tmpfs none /dev/dri
          mknod "$AQ_DRM_DEVICES" c 226 "$minor"
          exec "$@"' sh)
        break 2
      done
      sleep 0.2
    done
    out="$work/$name"
    rm -rf "$out"
    mkdir -p "$out"
    : >"$work/$name.txt"
    # The config folder also holds the settings of the desktop (dconf), not the user's.
    # The longest takes a minute: one that hangs must not stop the others.
    XDG_RUNTIME_DIR="$(mktemp -d)" XDG_CONFIG_HOME="$out/config" E2E_INNER=1 E2E_OUT="$out" timeout -k 20 300 "${own[@]}" dbus-run-session -- "$0" "$1" \
      >>"$work/$name.txt" 2>"$out/stderr.log" || echo "FAIL $name did not pass" >>"$work/$name.txt"
    # `cargo test` is content with a name that no test has.
    [[ -s "$work/$name.txt" ]] || echo "FAIL $name checked nothing" >"$work/$name.txt"
    echo "$((SECONDS - started)) s" >"$out/duration"
    ! grep -q '^FAIL' "$work/$name.txt"
  )
  # Runs a scenario as often as it has to pass, or until it fails.
  run_all() {
    local n
    for ((n = 0; n < ${E2E_REPEAT:-1}; n++)); do run_one "$1" || return; done
  }
  # What a failed scenario ($1) logged.
  report() {
    for log in stderr shell uti text-app drag-source; do
      [[ -f "$work/$1/$log.log" ]] || continue
      echo "-- $1: $log.log"
      grep -vE "msg=DebugState|^> |xkbcomp|xdg-desktop-portal|dbus-daemon|^$" "$work/$1/$log.log" | grep -vE "^\[[ 0-9.]+\]" | tail -150 || true
    done
    grep -E "wl_keyboard|xdg_popup|keyboard_interactivity|wl_pointer.*(enter|leave|button)|^DEBUG" "$work/$1/uti.log" | grep -v "msg=DebugState" | tail -1500 || true
  }
  status=0
  for scenario in "${scenarios[@]}"; do
    while (($(jobs -rp | wc -l) >= ${E2E_JOBS:-1})); do wait -n || true; done
    run_all "$scenario" &
  done
  wait
  for name in "${scenarios[@]}"; do
    if [[ -z "${E2E_ONCE:-}" ]] && grep -q '^FAIL' "$work/$name.txt"; then
      mv "$work/$name.txt" "$work/first-try-$name.log"
      sed 's/^/first try: /' "$work/first-try-$name.log"
      report "$name"
      rm -rf "$work/first-try-$name"
      mv "$work/$name" "$work/first-try-$name"
      run_one "$name" || true
      sed -n 's/^FAIL/retry/p' "$work/first-try-$name.log" >>"$work/$name.txt"
    fi
    ! grep -qE '^(FAIL|retry)' "$work/$name.txt" || status=1
    echo "== $name ($(<"$work/$name/duration"))"
    cat "$work/$name.txt"
    if grep -q '^FAIL' "$work/$name.txt"; then
      report "$name"
    fi
  done
  exit $status
fi

name="$1"
mkdir -p "$work/config/uti" "$work/data"
cp -r "$here/fixtures/recently-used.xbel" "$here/fixtures/files.xbel" "$here/fixtures/applications" \
  "$work/data/"
sed -i "s|@DATA@|$work/data|g" "$work/data/applications/"*.desktop
# The files of the histories: only those that are there are listed.
mkdir -p /tmp/e2e
touch /tmp/e2e/{notes.txt,report.odt,draft.txt}
rm -f /tmp/e2e/gone.txt # opening it would create it
printf '{"theme": {"size": "%s"}, "language": "%s"}\n' "${E2E_SIZE:-normal}" "${E2E_LANG:-en}" \
  >"$work/config/uti/config.json"
# Folders for directory levels: hidden and backup files, a subfolder, and
# more files than a level lists.
tree="$work/data/tree"
mkdir -p "$tree/Docs/Sub" "$tree/Big"
touch "$tree/Docs/.hidden" "$tree/Docs/notes~" "$tree/Docs/b.txt" "$tree/Docs/a.pdf" "$tree/Docs/Sub/c.txt"
for i in $(seq -w 1 205); do touch "$tree/Big/f$i.txt"; done

# Monitors of 1400x900 (logical size), side by side, and their scale.
outputs=1 scale=1 size=1400x900 monitor=1400x900
case "$name" in
  screens) outputs=2 ;;
  # A runner's DRM device has no larger mode for Hyprland.
  scaled) if [[ $desktop == hyprland ]]; then scale=1.25 monitor=1120x720; else scale=1.5 size=2100x1350; fi ;;
esac

display=wayland-uti-e2e
start_gnome() {
  # The Shell gets its own settings and only uti for GNOME, whatever the user has.
  shell_home="$work/shell"
  extension="$shell_home/data/gnome-shell/extensions/uti@noppomario.github.io"
  mkdir -p "$extension" "$shell_home/config/glib-2.0/settings"
  # What the panel button starts once uti has ended.
  mkdir -p "$shell_home/data/applications"
  cat >"$shell_home/data/applications/io.github.noppomario.uti.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=uti
Exec=touch "$work/data/started by the panel"
EOF
  cp -r "$root/gnome-extension/"{extension.js,metadata.json,schemas} "$extension/"
  glib-compile-schemas "$extension/schemas"
  cat >"$shell_home/config/glib-2.0/settings/keyfile" <<EOF
[org/gnome/shell]
enabled-extensions=['uti@noppomario.github.io']
welcome-dialog-last-shown-version='999'
disable-extension-version-validation=${E2E_ANY_SHELL:-false}
[org/gnome/mutter]
experimental-features=['scale-monitor-framebuffer']
[org/gnome/desktop/notifications]
show-banners=false
EOF

  # The Shell does not start without a system bus (containers have none).
  if [[ ! -S /run/dbus/system_bus_socket ]]; then
    { read -r DBUS_SYSTEM_BUS_ADDRESS && read -r system_bus; } \
      < <(dbus-daemon --session --fork --print-address=1 --print-pid=1)
    export DBUS_SYSTEM_BUS_ADDRESS
  fi
  local monitors=()
  for _ in $(seq "$outputs"); do monitors+=(--virtual-monitor "$size"); done
  XDG_CONFIG_HOME="$shell_home/config" XDG_DATA_HOME="$shell_home/data" GSETTINGS_BACKEND=keyfile \
    gnome-shell --headless --wayland --unsafe-mode "${monitors[@]}" --wayland-display="$display" \
    >"$work/shell.log" 2>&1 &
  shell=$!
  wait_for_display
  # The Shell starts in the overview: wait for that, then leave it.
  local ready='Main.layoutManager._startingUp ? false : (Main.overview.hide(), !Main.overview.visible)'
  for _ in $(seq 120); do
    [[ "$(gdbus call --session -d org.gnome.Shell -o /org/gnome/Shell -m org.gnome.Shell.Eval "$ready" 2>/dev/null)" != "(true, 'true')" ]] || break
    sleep 0.5
  done
  [[ $scale == 1 ]] || gjs -m "$here/gnome-scale.js" "$scale"
  sleep 1
}

start_kwin() {
  # Plasma gives GTK its own icon theme, which lacks some of GNOME's icons.
  mkdir -p "$work/config/gtk-4.0"
  printf '[Settings]\ngtk-icon-theme-name=breeze\n' >"$work/config/gtk-4.0/settings.ini"
  XDG_CURRENT_DESKTOP=KDE KWIN_WAYLAND_NO_PERMISSION_CHECKS=1 XDG_CONFIG_HOME="$work/shell" \
    kwin_wayland --virtual --width "${size%x*}" --height "${size#*x}" --scale "$scale" \
    --output-count "$outputs" --no-lockscreen --socket "$display" >"$work/shell.log" 2>&1 &
  shell=$!
  wait_for_display
  sleep 2
}

start_sway() {
  # A virtual keyboard that stays: wtype's own come and go with each call.
  cat >"$work/sway.conf" <<EOF
output HEADLESS-1 resolution $size position 0 0 scale $scale
output HEADLESS-2 resolution $size position 1400 0 scale $scale
default_border none
exec wtype -s 100000000
EOF
  export SWAYSOCK="$work/sway.sock"
  WLR_BACKENDS=headless WLR_HEADLESS_OUTPUTS="$outputs" WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman XDG_CURRENT_DESKTOP=sway \
    sway -c "$work/sway.conf" >"$work/shell.log" 2>&1 &
  shell=$!
  find_display || no_display
  sleep 2
}

# Needs a DRM device, drawn by the CPU.
start_hyprland() {
  cat >"$work/hyprland.lua" <<EOF
hl.monitor({ output = "", mode = "$size@60", position = "0x0", scale = $scale })
hl.monitor({ output = "HEADLESS-2", mode = "$size@60", position = "1400x0", scale = $scale })
hl.config({
    general = { gaps_in = 0, gaps_out = 0, border_size = 0 },
    animations = { enabled = false },
    misc = { disable_hyprland_logo = true, disable_splash_rendering = true },
    debug = { disable_logs = false },
    ecosystem = { no_update_news = true, no_donation_nag = true },
})
EOF
  # Hyprland's flag for running as root (containers).
  local root_flag=()
  [[ $EUID -ne 0 ]] || root_flag=(--i-am-really-stupid)
  LIBSEAT_BACKEND=noop Hyprland "${root_flag[@]}" -c "$work/hyprland.lua" >"$work/shell.log" 2>&1 &
  shell=$!
  find_display || no_display
  sleep 2
  HYPRLAND_INSTANCE_SIGNATURE="$(find "$XDG_RUNTIME_DIR/hypr" -mindepth 1 -maxdepth 1 -printf "%f\n" -quit)"
  export HYPRLAND_INSTANCE_SIGNATURE
  # A virtual keyboard that stays: wtype's own come and go with each call.
  WAYLAND_DISPLAY="$display" wtype -s 100000000 &
  keyboard=$!
  hyprctl configerrors >&2
  [[ $outputs == 1 ]] || hyprctl output create headless HEADLESS-2 >&2
}

# Compositors that name their own socket.
find_display() {
  for _ in $(seq 60); do
    display="$(cd "$XDG_RUNTIME_DIR" && find . -name 'wayland-*' ! -name '*.lock' -printf '%f')"
    [[ -n "$display" ]] && return
    kill -0 "$shell" 2>/dev/null || break
    sleep 0.5
  done
  return 1
}

wait_for_display() {
  for _ in $(seq 60); do
    [[ -S "$XDG_RUNTIME_DIR/$display" ]] && return
    sleep 0.5
  done
  no_display
}

no_display() {
  echo "the compositor did not start:" >&2
  tail -20 "$work/shell.log" >&2
  ls -l /dev/dri >&2 || true
  tail -n 60 "$XDG_RUNTIME_DIR"/hypr/*/hyprland.log >&2 2>/dev/null || true
  exit 1
}

app='' shell='' system_bus='' daemon='' keyboard=''
finish() {
  cp "$XDG_RUNTIME_DIR"/hypr/*/hyprland.log "$work/" 2>/dev/null || true
  # shellcheck disable=SC2086  # empty for what did not start
  kill $app $daemon $keyboard $shell $system_bus 2>/dev/null || true
  # Nothing else in a container collects its exit, and until then it keeps two
  # of the 50 X11 displays that GNOME Shell tries.
  if [[ -n $shell ]]; then
    timeout 10 tail --pid="$shell" -f /dev/null || kill -9 "$shell" 2>/dev/null || true
    wait "$shell" 2>/dev/null || true
  fi
}
trap finish EXIT
case "$desktop" in
  gnome) start_gnome ;;
  kwin) start_kwin ;;
  sway) start_sway ;;
  hyprland) start_hyprland ;;
esac
export WAYLAND_DISPLAY="$display"

# Runs "$@" with its output in $work/$1.log, again whenever it ends after a
# scenario created $work/restart-$1, with the arguments there added.
keep() {
  local name="$1"
  shift
  local more=()
  [[ $name != uti ]] || more=(--minimized)
  trap 'kill "$child" 2>/dev/null || true' EXIT
  while :; do
    "$@" "${more[@]}" >>"$work/$name.log" 2>&1 &
    child=$!
    echo "$child" >"$work/$name.pid"
    ended=0
    wait "$child" || ended=$?
    echo "$ended" >"$work/$name.status"
    [[ -e "$work/restart-$name" ]] || break
    read -ra more <"$work/restart-$name" || true
    rm "$work/restart-$name"
  done
}

if [[ -n "${E2E_DAEMON:-}" ]]; then
  # Only this scenario's devices, not those of others running at the same time.
  export E2E_INPUT="$XDG_RUNTIME_DIR/input"
  mkdir "$E2E_INPUT"
  # shellcheck disable=SC2016  # expanded by the inner shell
  RUST_LOG=debug keep daemon unshare --mount \
    sh -c 'mount --bind "$E2E_INPUT" /dev/input && exec "$0"' "$E2E_DAEMON" &
  daemon=$!
fi
fixture="$here/fixtures/$name.launcher.json"
[[ -f "$fixture" ]] || fixture="$here/fixtures/launcher.json"
sed "s|@DATA@|$work/data|g" "$fixture" >"$work/config/uti/launcher.json"
cp "$here/fixtures/snippets.json" "$work/config/uti/"
# Also what uti gets when a scenario starts it once more
# (no portal: dark and light then come from dconf).
uti_env=(XDG_CURRENT_DESKTOP="$current" GDK_BACKEND=wayland GTK_A11Y=none ADW_DISABLE_PORTAL=1 UTI_DEV_SANDBOX=1
  UTI_DEBUG_KEYS=1 UTI_DRY_POWER=1 UTI_DRY_OPEN=1 UTI_DEBUG_FAIL="$work/fail" UTI_DEBUG_SNAPSHOT="$work/last.png"
  WAYLAND_DEBUG="$([[ $desktop != hyprland ]] || echo client)"
  XDG_CONFIG_HOME="$work/config" XDG_DATA_HOME="$work/data")
# A link, which a scenario can have lead to another uti (E2E_OLD).
ln -s "${E2E_BIN:-$root/target/debug/uti}" "$work/uti"
uti=("$work/uti")
keep uti env "${uti_env[@]}" "${uti[@]}" &
app=$!
E2E_DESKTOP=$desktop E2E_MONITOR="$monitor" E2E_SCREEN="$((${monitor%x*} * outputs))x${monitor#*x}" E2E_WORK="$work" \
  E2E_CONFIG="$work/config/uti" E2E_HISTORY="$work/data/uti/clipboard.json" E2E_EDITOR=uti-e2e-editor.desktop \
  E2E_DISPLAY=$display E2E_LOG="$work/uti.log" E2E_RESULTS="$work.txt" E2E_SCRIPTS="$here" \
  E2E_UTI="env $(printf '%q ' "${uti_env[@]}" "${uti[@]}")" \
  "$E2E_TEST" --ignored --exact "${name//-/_}::${name//-/_}" --nocapture >&2
