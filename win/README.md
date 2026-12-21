# uti for Windows (prototype)

Portable Windows build of the popup in [Slint](https://slint.dev): a single
`uti.exe`, no installer and no extra DLLs. A separate Cargo workspace, so the
Linux build is unaffected.

Status: the popup shows placeholder items; double Ctrl (low-level keyboard
hook) toggles it at the mouse cursor. Clipboard history, snippets, launcher,
paste and settings are not ported yet.

Shared with the Linux build (read from their source files):

- `app/src/state/list.rs`: tabs, filtering and list keys
- `daemon/src/detector.rs`: double Ctrl timing

## Build

```bash
cd win
cargo test
cargo run                                                 # Linux: popup only, no hook
cargo build --release --target x86_64-pc-windows-gnu      # cross build (needs mingw-w64)
```

CI (`.github/workflows/windows.yml`) builds the MSVC exe with a static C
runtime and uploads it as the `uti-windows-prototype` artifact.

## Keys

Double Ctrl toggles the popup, `Esc` clears the search and then hides it,
`Ctrl+Q` quits. List keys are the same as on Linux.

## License note

Icons in `ui/icons/` are from
[Fluent UI System Icons](https://github.com/microsoft/fluentui-system-icons)
(MIT, see `ui/icons/LICENSE`).

Slint is used under its royalty-free license, which requires the `AboutSlint`
widget in an About screen or the Slint badge on the download page before the
app is distributed.
