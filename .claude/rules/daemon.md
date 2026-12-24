---
paths:
  - "daemon/**"
  - "core/**"
---

# uti-daemon and uti-core

The daemon sees every key and click of the user, on all devices.

- Never log, keep or send a key: only that a double Ctrl or click happened. The same for text that goes
  through `Paste`.
- A grabbed mouse has to be released on every way out, also when the app goes away: the user has no
  other pointer.
- Decisions (what counts as a double press) belong in `core/`, with tests: Windows uses them too, and
  `just mutants` breaks each line to see a test fail. `daemon/` only connects devices and D-Bus.
- Time comes in as a parameter, so that tests do not wait.
- The app and the daemon are updated separately: a changed method of `Daemon1` has to work with the
  other side as it was. Each one goes through the check of the caller.
