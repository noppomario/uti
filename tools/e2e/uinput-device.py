#!/usr/bin/env python3
"""A virtual keyboard on /dev/uinput that taps Ctrl twice per line of stdin,
for uti-daemon to detect. Answers each with "ok"."""

import fcntl
import struct
import sys
import time

UI_SET_EVBIT, UI_SET_KEYBIT = 0x40045564, 0x40045565
UI_DEV_SETUP, UI_DEV_CREATE = 0x405C5503, 0x5501
EV_SYN, EV_KEY = 0, 1
KEY_A, KEY_LEFTCTRL = 30, 29

device = open("/dev/uinput", "wb", buffering=0)
fcntl.ioctl(device, UI_SET_EVBIT, EV_KEY)
# The daemon takes devices with an A key for keyboards.
for key in (KEY_A, KEY_LEFTCTRL):
    fcntl.ioctl(device, UI_SET_KEYBIT, key)
fcntl.ioctl(device, UI_DEV_SETUP, struct.pack("4H80sI", 3, 1, 1, 1, b"uti e2e keyboard", 0))
fcntl.ioctl(device, UI_DEV_CREATE)
time.sleep(1.5)  # the daemon opens new devices as they appear
print("ok", flush=True)


def emit(kind, code, value):
    device.write(struct.pack("qqHHi", 0, 0, kind, code, value))


for _ in sys.stdin:
    for value in (1, 0, 1, 0):
        emit(EV_KEY, KEY_LEFTCTRL, value)
        emit(EV_SYN, 0, 0)
        time.sleep(0.05)
    print("ok", flush=True)
