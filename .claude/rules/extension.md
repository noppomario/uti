---
paths:
  - "gnome-extension/**"
---

# uti for GNOME

It runs inside GNOME Shell: an exception, a leak or a blocking call hits the user's whole desktop.

- `disable()` undoes everything `enable()` did, also what is pending: signals, timeouts, bus names,
  filters, widgets. GNOME's [review guidelines](https://gjs.guide/extensions/review-guidelines/review-guidelines.html)
  apply.
- Only asynchronous D-Bus calls. Each method of `Shell1` goes through `_checkCaller`.
- Never log what was copied or typed, and do not announce what a password manager copied.
- The app and the extension are updated separately, and a running Shell keeps the old one until the next
  login: a changed method has to work with the other side as it was.
- `just lint-js` checks names and arguments against the types of the newest GNOME Shell only. An older
  one in `metadata.json` may not have them: `just e2e` and the gate run each version.
- For a new GNOME: `shell-version`, `@girs/gnome-shell` in `tools/types`, and the Fedora releases of the
  desktops in `tools/ci/jobs.py`.
