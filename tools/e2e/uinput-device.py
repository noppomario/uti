#!/usr/bin/env python3
"""A virtual keyboard and mouse on /dev/uinput for uti-daemon to watch.

Each line of stdin is a sequence of `CODE:VALUE` (an evdev key or button and 1
for down, 0 for up) and milliseconds to wait; answers each with "ok". The
device nodes go to $E2E_INPUT, the daemon's /dev/input."""

import fcntl
import os
import pathlib
import stat
import struct
import sys
import time

UI_SET_EVBIT, UI_SET_KEYBIT, UI_SET_RELBIT = 0x40045564, 0x40045565, 0x40045566
UI_DEV_SETUP, UI_DEV_CREATE = 0x405C5503, 0x5501
UI_GET_SYSNAME = 0x8040552C  # 64 bytes
EV_SYN, EV_KEY, EV_REL = 0, 1, 2
BUTTONS = (0x110, 0x111)
# The daemon takes devices with an A key for keyboards; letters for the
# shortcuts, and both Ctrl keys.
KEYS = (30, 46, 47, 29, 97)


def create(name, product, keys, axes=()):
    device = open("/dev/uinput", "wb", buffering=0)  # noqa: SIM115 (open for as long as the device exists)
    fcntl.ioctl(device, UI_SET_EVBIT, EV_KEY)
    for key in keys:
        fcntl.ioctl(device, UI_SET_KEYBIT, key)
    if axes:
        fcntl.ioctl(device, UI_SET_EVBIT, EV_REL)
    for axis in axes:
        fcntl.ioctl(device, UI_SET_RELBIT, axis)
    fcntl.ioctl(device, UI_DEV_SETUP, struct.pack("4H80sI", 3, 1, product, 1, name, 0))
    fcntl.ioctl(device, UI_DEV_CREATE)
    sysname = fcntl.ioctl(device, UI_GET_SYSNAME, bytes(64)).rstrip(b"\0").decode()
    for event in pathlib.Path("/sys/devices/virtual/input", sysname).glob("event*"):
        major, minor = map(int, (event / "dev").read_text().split(":"))
        node = pathlib.Path(os.environ["E2E_INPUT"], event.name)
        os.mknod(node, stat.S_IFCHR | 0o600, os.makedev(major, minor))
    return device


def emit(device, kind, code, value):
    device.write(struct.pack("qqHHi", 0, 0, kind, code, value))


keyboard = create(b"uti e2e keyboard", 1, KEYS)
mouse = create(b"uti e2e mouse", 2, BUTTONS, axes=(0, 1))
time.sleep(1.5)  # the daemon opens new devices as they appear
print("ok", flush=True)

for line in sys.stdin:
    for word in line.split():
        if ":" not in word:
            time.sleep(int(word) / 1000)
            continue
        code, value = map(int, word.split(":"))
        device = mouse if code in BUTTONS else keyboard
        emit(device, EV_KEY, code, value)
        emit(device, EV_SYN, 0, 0)
    print("ok", flush=True)
