# Security

## Reporting a vulnerability

Use [Report a vulnerability](https://github.com/noppomario/uti/security/advisories/new) (private),
not a public issue. Fixes go into the latest release only.

## What uti reads, stores and sends

uti watches input and the clipboard, so this is what it does with them:

- **Keyboard and mouse**: `uti-daemon` (Linux) reads the devices in `/dev/input`; on Windows the app
  uses low-level hooks, or none for the keyboard with `hotkey` set. Both look for double Ctrl and the
  mouse triggers only. Keys are neither stored nor logged.
- **Clipboard**: copied text is kept in the history, **unencrypted**, in a file only your user can
  read on Linux (`~/.local/share/uti/clipboard.json`; on Windows in the `data` folder or
  `%APPDATA%\uti`). Text that password managers mark as secret is skipped; a password copied from
  an app that does not mark it is recorded. Delete it from the history with **Delete**. A history
  file that uti cannot read is kept beside it as `clipboard.json.broken` (`.broken-2` and so on),
  until you delete that.
- **Network**: uti makes no connections. Links and "Check for Updates" open in your browser.

## What to know on Linux

`uti-daemon` needs your user in the `input` group. That lets **every** program you run read all
keyboards and mice, and type and click as you through `/dev/uinput`, not only uti
([why it is needed](docs/DEVELOPMENT.md#why-input-group)). Without the daemon and the group, open the
popup from a key binding with `uti --toggle`.

## Threat model

What a change to uti, or a review of one, has to keep in mind.

**Worth protecting**: what the user types, copies and keeps as snippets, and control of the keyboard
and mouse.

**Not trusted**: copied text, what other apps drop on uti, names of files and apps, and other
programs on the session bus. So uti

- shows such text as plain text, never as markup, and never runs it. Only an item that the user put in
  the Launcher or picks there is started or opened.
- grabs the mouse, places the window and tells where the pointer is for the app only (`Daemon1`,
  `Shell1`). Any program of the user may open or hide the popup, open Settings or quit uti.
- writes no typed key and no copied text to a log, except with the variables for debugging
  (`UTI_DEBUG_KEYS`).

**Trusted**: the user's account and the files in it. Who can change `launcher.json` or the environment
of uti can already run programs as the user.

**Accepted**, so not a finding:

- The history is not encrypted: a key that uti can read without asking is one for every program of the
  user.
- On GNOME, uti for GNOME announces a copy on the session bus (`ClipboardChanged`), where every program
  of the user can listen: it tells them what the history does. What is marked as secret is not announced.
- The `input` group on Linux, as above. The alternative, a daemon as root, would put more at risk.
- On KDE Plasma any program can answer uti's question where the pointer is. At worst the popup opens
  in another place.
- The Windows files are not signed; the checksums only show a broken download.

## Downloads

Release files are built by GitHub Actions from the tagged commit. The Windows zips come with
`.sha256` files and are not code-signed.
