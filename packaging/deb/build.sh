#!/bin/bash
# Builds the Debian / Ubuntu packages uti, uti-daemon and
# gnome-shell-extension-uti (the counterparts of packaging/uti.spec) from
# release binaries. Run on the oldest target release (Ubuntu 26.04) after
# `cargo build --release --locked -p uti -p uti-daemon`; needs dpkg-dev.
#
# Usage: packaging/deb/build.sh VERSION OUT_DIR
set -euo pipefail

version=${1:?usage: build.sh VERSION OUT_DIR}
out=${2:?usage: build.sh VERSION OUT_DIR}
for tool in dpkg-deb dpkg-shlibdeps; do
    command -v "$tool" > /dev/null || { echo "Error: $tool not found (apt install dpkg-dev)"; exit 1; }
done
cd "$(dirname "$0")/../.."
for bin in uti uti-daemon; do
    [ -x "target/release/$bin" ] || { echo "Error: target/release/$bin missing (cargo build --release first)"; exit 1; }
done

arch=$(dpkg --print-architecture)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$out" "$work/shlibs/debian"
printf 'Source: uti\n\nPackage: uti\nArchitecture: any\n' > "$work/shlibs/debian/control"
ext_uuid=uti@noppomario.github.io
homepage=https://github.com/noppomario/uti

# Prints the shared library dependencies of binary $1.
shlib_depends() {
    (cd "$work/shlibs" && dpkg-shlibdeps -O -e"$1" 2> /dev/null) | sed -n 's/^shlibs:Depends=//p'
}

# Writes DEBIAN/control for package $1 (architecture $2, depends $3,
# summary $4, description $5) into $work/$1.
control() {
    mkdir -p "$work/$1/DEBIAN"
    cat > "$work/$1/DEBIAN/control" << CONTROL
Package: $1
Version: $version
Architecture: $2
Maintainer: uti <$homepage/issues>
Depends: $3
Section: utils
Priority: optional
Homepage: $homepage
Description: $4
$(printf '%s\n' "$5" | fold -s -w 72 | sed 's/^/ /; s/ *$//')
CONTROL
}

license() {
    install -Dm644 LICENSE "$work/$1/usr/share/doc/$1/copyright"
}

# uti
p="$work/uti"
install -Dm755 target/release/uti -t "$p/usr/bin"
install -Dm644 app/packaging/io.github.noppomario.uti.desktop -t "$p/usr/share/applications"
install -Dm644 app/packaging/io.github.noppomario.uti.metainfo.xml -t "$p/usr/share/metainfo"
cp -R app/packaging/icons "$p/usr/share/"
license uti
# The minimum versions match the gtk4-rs / libadwaita-rs features (gnome_50, v1_9).
control uti "$arch" "$(shlib_depends "$p/usr/bin/uti"), libgtk-4-1 (>= 4.22), libadwaita-1-0 (>= 1.9)" \
    "Clipboard history, snippets and launcher popup on double Ctrl" \
    "GTK4 / libadwaita popup with clipboard history, snippets and an app launcher. Opened by uti-daemon on double Ctrl; positioned by the \"uti for GNOME\" extension on GNOME and by the layer shell on KDE Plasma and other Wayland compositors."
sed -i '/^Depends:/a Recommends: uti-daemon\nSuggests: gnome-shell-extension-uti' "$p/DEBIAN/control"

# uti-daemon
p="$work/uti-daemon"
install -Dm755 target/release/uti-daemon -t "$p/usr/bin"
install -Dm644 daemon/systemd/uti-daemon.service -t "$p/usr/lib/systemd/user"
install -Dm644 daemon/udev/99-uti-uinput.rules -t "$p/usr/lib/udev/rules.d"
license uti-daemon
control uti-daemon "$arch" "$(shlib_depends "$p/usr/bin/uti-daemon"), uti (= $version), systemd" \
    "uti keyboard daemon for double Ctrl detection" \
    "Monitors keyboards via evdev and notifies uti over D-Bus on double Ctrl. Also provides the virtual keyboard used for auto-paste. Requires membership in the input group."
cat > "$p/DEBIAN/postinst" << 'POSTINST'
#!/bin/sh
set -e
# Apply the uinput group/mode to the existing device node.
udevadm trigger --subsystem-match=misc --sysname-match=uinput 2> /dev/null || true
if [ "$1" = configure ] && [ -z "$2" ]; then
    echo "uti-daemon reads keyboards and creates a virtual one: add yourself to the"
    echo "input group, log out and back in, then run:"
    echo "  sudo usermod -aG input \$USER"
    echo "  systemctl --user enable --now uti-daemon.service"
fi
POSTINST
chmod 755 "$p/DEBIAN/postinst"

# gnome-shell-extension-uti (schemas are compiled by GLib's dpkg trigger)
p="$work/gnome-shell-extension-uti"
install -Dm644 gnome-extension/metadata.json gnome-extension/extension.js \
    -t "$p/usr/share/gnome-shell/extensions/$ext_uuid"
install -Dm644 gnome-extension/schemas/*.gschema.xml -t "$p/usr/share/glib-2.0/schemas"
license gnome-shell-extension-uti
control gnome-shell-extension-uti all "uti (= $version), gnome-shell (>= 50)" \
    "uti for GNOME (panel menu and window positioning)" \
    "GNOME Shell extension for uti: panel menu, cursor-relative positioning, always-on-top, hiding from the dash, paste and clipboard watch."

for name in uti uti-daemon gnome-shell-extension-uti; do
    a=$arch
    [ "$name" = gnome-shell-extension-uti ] && a=all
    dpkg-deb --root-owner-group --build "$work/$name" "$out/${name}_${version}_${a}.deb"
done
ls -l "$out"
