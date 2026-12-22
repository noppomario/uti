#!/usr/bin/env python3
"""Pointer and keyboard input for e2e checks through Wayland protocols:
KWin's fake input, or the wlroots virtual pointer (no keyboard: wtype).

Reads commands from stdin and answers each with "ok":
  move X Y | button CODE 0|1 | key CODE 0|1   (evdev codes)
KWin needs KWIN_WAYLAND_NO_PERMISSION_CHECKS=1.
Usage: wayland-input.py PROTOCOLS WIDTH HEIGHT   (folder "protocols" of generated
modules, screen size)
"""

import os
import sys
import time

protocols, width, height = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
# The modules import each other relatively: their folder is a package.
sys.path.insert(0, os.path.dirname(protocols))
from pywayland.client import Display  # noqa: E402

try:
    from protocols.fake_input import OrgKdeKwinFakeInput as Manager
except ModuleNotFoundError:
    from protocols.wlr_virtual_pointer_unstable_v1 import ZwlrVirtualPointerManagerV1 as Manager

display = Display()
display.connect()
registry = display.get_registry()
found = []


def on_global(reg, name, interface, version):
    if interface == Manager.name:
        found.append(reg.bind(name, Manager, min(version, Manager.version)))


registry.dispatcher["global"] = on_global
display.roundtrip()
if not found:
    sys.exit(f"the compositor has no {Manager.name}")
manager = found[0]


class KWin:
    def __init__(self):
        manager.authenticate("uti e2e", "tests")

    def move(self, x, y):
        manager.pointer_motion_absolute(x, y)

    def button(self, code, down):
        manager.button(int(code), int(down))

    def key(self, code, down):
        manager.keyboard_key(int(code), int(down))


class Wlroots:
    def __init__(self):
        self.pointer = manager.create_virtual_pointer(None)

    def now(self):
        return int(time.monotonic() * 1000) & 0xFFFFFFFF

    def move(self, x, y):
        self.pointer.motion_absolute(self.now(), round(x), round(y), width, height)
        self.pointer.frame()

    def button(self, code, down):
        self.pointer.button(self.now(), int(code), int(down))
        self.pointer.frame()


device = KWin() if Manager.name.startswith("org_kde") else Wlroots()
display.roundtrip()
print("ok", flush=True)
for line in sys.stdin:
    command, *args = line.split()
    getattr(device, command)(*map(float, args))
    display.roundtrip()
    print("ok", flush=True)
