#!/usr/bin/env bash
# Makes displays of the kernel (vkms) for desktops that need a DRM device, as
# only one can use each at a time. Needs root; prints their devices.
# Usage: tools/e2e/displays.sh NUMBER
set -euo pipefail

number="${1:?usage: displays.sh NUMBER}"
modprobe vkms
mountpoint -q /sys/kernel/config || mount -t configfs none /sys/kernel/config
mkdir -p /dev/dri
cards() { find /sys/class/drm -name 'card*' -regex '.*/card[0-9]+' -printf '%f\n' | sort; }
devices=()
for ((i = 0; i < number; i++)); do
  display="/sys/kernel/config/vkms/uti$i"
  before="$(cards)"
  mkdir "$display" "$display"/{planes/plane,crtcs/crtc,encoders/encoder,connectors/connector}
  echo 1 >"$display/planes/plane/type" # the primary one
  ln -s "$display/crtcs/crtc" "$display/planes/plane/possible_crtcs/"
  ln -s "$display/crtcs/crtc" "$display/encoders/encoder/possible_crtcs/"
  ln -s "$display/encoders/encoder" "$display/connectors/connector/possible_encoders/"
  echo 1 >"$display/enabled"
  card="$(cards | grep -vxF "$before")"
  # A container's /dev does not follow the kernel.
  [[ -e "/dev/dri/$card" ]] || mknod "/dev/dri/$card" c 226 "$(cut -d: -f2 "/sys/class/drm/$card/dev")"
  devices+=("/dev/dri/$card")
done
echo "${devices[@]}"
