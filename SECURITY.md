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
  an app that does not mark it is recorded. Delete it from the history with **Delete**.
- **Network**: uti makes no connections. Links and "Check for Updates" open in your browser.

## What to know on Linux

`uti-daemon` needs your user in the `input` group. That lets **every** program you run read all
keyboards, not only uti ([why it is needed](docs/DEVELOPMENT.md#why-input-group)). Without the
daemon and the group, open the popup from a key binding with `uti --toggle`.

## Downloads

Release files are built by GitHub Actions from the tagged commit. The Windows zips come with
`.sha256` files and are not code-signed.
