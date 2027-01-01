# Architecture

This document describes the architecture of uti across different platforms and configurations.

## Overview

uti is a clipboard manager and app launcher that is invoked by pressing Ctrl twice quickly. Due to platform security restrictions (especially on Wayland), a multi-component architecture is required on Linux.

```mermaid
flowchart LR
    KB[Keyboard] -->|evdev read| DAEMON[uti-daemon]
    DAEMON -->|Daemon1.Triggered| APP[uti]
    APP -->|Shell1 methods| EXT[uti for GNOME]
    EXT -->|ActivateAction| APP
    EXT -->|position / above| WIN[Window]
    APP --> WIN

    style KB fill:#e0e0e0,stroke:#666
    style WIN fill:#e0e0e0,stroke:#666
    style DAEMON fill:#4a9eff,stroke:#2171c7,color:#fff
    style APP fill:#4a9eff,stroke:#2171c7,color:#fff
    style EXT fill:#4a9eff,stroke:#2171c7,color:#fff
```

The app owns state; the daemon and the extension are services it calls.

## Requirements

- **Linux** with D-Bus session bus and glibc
- **systemd** for daemon service management
- User in `input` group for keyboard and mouse access

**KDE Plasma 6.5+ and other layer-shell compositors**: gtk4-layer-shell and
data control give the popup, clipboard watch and tray icon without an extension.

**Optional**: "uti for GNOME" extension enables the panel menu, cursor positioning, always-on-top, and hiding from dash / Alt+Tab on **GNOME/Wayland**. Without it, window appears at screen center and pin button only disables auto-hide.

---

## Components

### uti-daemon

Rust daemon that monitors keyboards and mice and detects double Ctrl presses, left
double clicks and right clicks while left is held.

| Property | Value |
| -------- | ----- |
| Language | Rust |
| Input | evdev (`/dev/input/event*`, hotplug via inotify) |
| Output | `Daemon1` signals, uinput (`/dev/uinput`: mouse mirrors) |
| Permissions | `input` group membership |
| Service | `uti-daemon.service` (systemd user) |

A tap is a short Ctrl press with no other key in between; two taps within
300 ms trigger (`core/src/detector.rs`), unless another key is held then. Two left presses within 400 ms are a
double click (`core/src/click.rs`), wherever the pointer is. Both live in
`uti-core` (`core/`), which the Windows app shares.

While the app enables `SetMouseGrab`, mice with buttons and relative motion (not
touchpads) are grabbed (`EVIOCGRAB`) and re-emitted through a uinput mirror
("uti Virtual Mouse", same ids), minus the right press/release of a left-held +
right click (`daemon/src/mouse.rs`). The grab is released when the app leaves
the bus or a mirror write fails.

### uti (GTK App)

Main application with Clipboard, Snippets and Launcher tabs, plus a settings window.

| Property | Value |
| -------- | ----- |
| Toolkit | Rust + gtk4-rs 0.11 + libadwaita 0.9 (`app/`) |
| Structure | `app.rs` controller (`Msg` loop), `ui.rs`, `editor.rs`, `settings.rs`, `state/` (pure UI logic), `config/` `clipboard/` `snippets/` `launcher/` (data files), `desktop/` (placement, focus, clipboard watch, global triggers), `sys/` (autostart, paths, files, power) |
| IPC | D-Bus: owns `io.github.noppomario.uti`, serves `ActivateAction`, calls `Shell1` / `Daemon1` |
| Config | `~/.config/uti/config.json` |
| Launcher | `~/.config/uti/launcher.json` |
| Clipboard | `~/.local/share/uti/clipboard.json` (moved from `~/.config/uti/` on first start) |
| Snippets | `~/.config/uti/snippets.json` |

**Snippets Feature:**

- Added from Clipboard rows (context menu or `S`); history items stay, duplicates allowed
- Row context menus: one `gtk::PopoverMenu` parented to the stack, items from `state/menu.rs`,
  actions in the window's `row` group. While it is open, the window's key and focus handlers
  leave it alone (it lives in the window's widget tree), and focus loss does not hide (ADR-036)
- Edited in the item editor beside the popup (`editor.rs`, targets in `state/editor.rs`,
  ADR-043); the main window owns the store. Manual editing via JSON file supported

**Launcher Features:**

- `launcher.json` tree (folders, commands, separators) shown as cascading levels; navigation
  in `state/tree.rs`, levels are non-grabbing popovers (ADR-037)
- Commands with `historySource` open their recent files (recently-used.xbel, VSCode SQLite)
- Search covers the whole tree and installed apps (`gio::AppInfo`)
- Drag-and-drop organizing while pinned: drop positions in `state/drop.rs`, places in
  `launcher/entry.rs`, applied once the drag ends (ADR-039)
- Item palette: catalog in `launcher/palette.rs`, keys in `state/palette.rs`, a
  non-grabbing popover left of the popup (ADR-040); items are edited in the same place
  (`editor.rs`, ADR-043)
- Main window texts: `i18n::t` with `main.*` keys (ADR-042)
- Files, folders (listed when opened, `launcher/places.rs`) and links; drops from other apps
  map to items in `launcher/external.rs` (ADR-041)

### uti for GNOME

GNOME Shell extension that provides:

1. **Panel menu** - Show/Hide, Settings, Check for Updates, GitHub, Quit (calls the app's `ActivateAction`; starts the app if it does not run)
2. **Cursor positioning** - Moves the main window to the pointer on its first frame
3. **Always-on-top** - `Meta.Window.make_above()` (Mutter ignores app-level requests on Wayland)
4. **Hide from dash / Alt+Tab** - `Meta.Window.hide_from_window_list()`
5. **Clipboard watch** - `Meta.Selection` owner changes, emitted as `ClipboardChanged`
6. **Shell clicks** - presses on the desktop background or panel (which do not move focus), emitted as `ShellPressed` while the main window is shown
7. **Desktop hit test** - `PointerOnDesktop`: whether the pointer is over the background or a desktop-type window
8. **Background press blocking** - `SetBlockBackgroundPress`: stops left presses on the background (GNOME's long-press menu) until the app leaves the bus

| Property | Value |
| -------- | ----- |
| UUID | `uti@noppomario.github.io` |
| Settings | GSettings (`org.gnome.shell.extensions.uti`) |
| Shell versions | 50, 51 |

---

## Linux: GNOME + Wayland (Primary)

The recommended configuration for GNOME desktop.

### Toggle Window Sequence

```mermaid
sequenceDiagram
    box rgb(74, 158, 255) uti components
        participant Daemon as uti-daemon
        participant App as uti
        participant Ext as GNOME Extension
    end
    participant Mutter

    Daemon->>App: Daemon1.Triggered
    App->>Ext: Shell1.PositionAtPointer
    Ext->>Ext: Keep request pending
    App->>App: Show window
    Mutter->>Ext: first-frame of main window
    Ext->>Mutter: move_frame + hide_from_window_list
```

---

## Desktop integration and OS services

`desktop::Desktop` is everything the window needs beyond GTK: show at the
pointer, keep above, hide from the task list, focus, clipboard watch, double
Ctrl and mouse triggers, reported to the app as `DesktopEvent`s.
`desktop/gnome.rs` gets them from the extension and the daemon (D-Bus below),
`desktop/wayland/` from Wayland protocols, the compositor and the daemon,
`desktop/windows/` from Win32. On Linux, `desktop::connect` picks `wayland/`
when the compositor has the layer shell and `XDG_CURRENT_DESKTOP` does not
name GNOME, else `gnome.rs`. Both use `desktop/daemon.rs` for `Daemon1`. `sys/<service>/` holds `linux.rs` and
`windows.rs` behind one API, so `#[cfg]` stays at file level.

---

## Linux: KDE Plasma and other layer-shell compositors

No extension: the app does in-process what uti for GNOME does in the Shell.

| Function | How |
| -------- | --- |
| Double Ctrl, mouse triggers | uti-daemon, as on GNOME |
| Placement, above, task lists | gtk4-layer-shell: overlay layer (`uti-layer` class restores the outline), anchored top-left with margins from the pointer's monitor (`state/place.rs`); no anchors (centered) without a pointer position |
| Focus | KWin activates a layer surface when it starts accepting focus and keeps an on-demand one focused until a click elsewhere; Hyprland activates an on-demand one when mapped; Sway (1.11) drops an on-demand surface's focus on every layer rearrange, so elsewhere the unpinned popup is exclusive. Except on KWin, invisible surfaces under the unpinned popup (`catcher.rs`) take outside clicks, which hide it. A pinned popup is on demand |
| Pointer position, desktop hit test | `CursorLocator`; KWin: a one-shot script (`workspace.cursorPos`, topmost window under it) loaded through `org.kde.KWin /Scripting`, which reports to `KWinScript1.Report` on the app's bus name; Hyprland: `j/cursorpos`, `j/clients`, `j/layers` and `j/monitors` on its IPC socket (desktop = no window of a shown workspace and no panel); others (Sway, COSMIC): none |
| Clipboard watch | `ext-data-control-v1` (else `wlr-data-control-unstable-v1`) on a second Wayland connection in a thread; skips selections marked `x-kde-passwordManagerHint` |
| Frosted glass (GNOME too) | `data/glass.css`, loaded over `style.css` only while the compositor can blur; its `backdrop-filter` makes GTK (4.23.3 or later) ask through `ext-background-effect-v1`. `blur.rs` reads the protocol's capability on a connection of its own before each show, and on Hyprland `decoration:blur:enabled`, which the capability leaves out |
| Panel menu | StatusNotifierItem (`/StatusNotifierItem`) with a dbusmenu (`/MenuBar`), registered with `org.kde.StatusNotifierWatcher` by object path: left click toggles, menu has Show, Settings, Quit |
| Accent (Omarchy) | `accent` of `~/.local/state/omarchy/current/theme/colors.toml` (or `~/.config/omarchy/current/...`) as `--accent-bg-color` in a CSS provider (`state/accent.rs`); a directory monitor on `current` reloads it when a theme switch replaces `theme` |

The app links gtk4-layer-shell before GTK, as that library requires; its own
Wayland connection uses wayland-rs's pure-Rust backend.

---

## Windows (portable)

One process, no daemon and no extension. A thread of `desktop/windows/` owns a
hidden window and its message loop:

| Function | Win32 |
| -------- | ----- |
| Double Ctrl | `WH_KEYBOARD_LL` hook (observes only) fed to `uti-core`; or `RegisterHotKey` with `hotkey` set |
| Mouse triggers | `WH_MOUSE_LL`, installed only while one is on; swallows the right click of left-held + right click |
| Clipboard watch | `AddClipboardFormatListener`; skips content marked private (`ExcludeClipboardContentFromMonitorProcessing`, `CanIncludeInClipboardHistory` = 0) |
| Placement, above, focus | the GTK window's HWND (`gdk_win32_surface_get_handle`): `SetWindowPos`, `WS_EX_TOOLWINDOW`, `SetForegroundWindow`; focus goes back to the previous window on hide |
| Desktop hit test | `WindowFromPoint`: Explorer's `Progman` / `WorkerW` |
| Frosted glass | acrylic of the Desktop Window Manager (`DWMWA_SYSTEMBACKDROP_TYPE`, `glass.rs`) behind the popup and its popovers, unless "Transparency effects" are off. It fills the whole HWND: `data/glass-windows.css` leaves the shadow and the corners to Windows |
| Panel menu | tray icon (`Shell_NotifyIconW`): left click toggles, menu has Show, Settings, Quit |
| Single instance | a second start finds the hidden window and posts "show" (`NON_UNIQUE` GApplication: no session bus) |
| Autostart | `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` value `uti` |
| Power | `LockWorkStation`, `SetSuspendState`, `ExitWindowsEx`, `shutdown.exe` (no confirmation) |

The launcher lists GIO's registered Windows apps. As on Linux, choosing an
item copies it, and the user pastes. The zip is built from gvsbuild's GTK by
`packaging/windows/bundle.ps1`; Adwaita's icons ship as one GResource file
(`sys/icons`), since every extra file slows unpacking under security software.
The UI font is Noto Sans JP (else Yu Gothic UI) at 10.5 pt: Pango on Windows
uses only the first family, so the face must cover Japanese. Text colors
follow the Windows 11 Settings app (`sys/fonts`, `data/windows.css`).
Installed apps are the Start menu's (the shell's Apps folder, desktop and
packaged apps), started through the shell (`sys/apps`); GIO's Windows list
holds file handlers instead.
`uti.exe --settings` opens Settings, also in a running uti.

---

## D-Bus Interfaces

| Owner | Bus name | Object path | Interface | Members |
| ----- | -------- | ----------- | --------- | ------- |
| uti-daemon | `io.github.noppomario.uti.Daemon` | `/io/github/noppomario/uti/Daemon` | `io.github.noppomario.uti.Daemon1` | signals `Triggered()`, `DoubleClicked()`, `LeftRightClicked()`, method `SetMouseGrab(b)` |
| uti | `io.github.noppomario.uti` | `/io/github/noppomario/uti` | `org.freedesktop.Application` | `ActivateAction(s, av, a{sv})`: `toggle`, `show`, `hide`, `settings`, `check-updates`, `quit` |
| uti (layer shell, KWin) | `io.github.noppomario.uti` | `/io/github/noppomario/uti/KWin` | `io.github.noppomario.uti.KWinScript1` | `Report(s "x y desktop")`, called by uti's KWin script |
| uti (layer shell) | `io.github.noppomario.uti` | `/StatusNotifierItem`, `/MenuBar` | `org.kde.StatusNotifierItem`, `com.canonical.dbusmenu` | tray icon and its menu |
| GNOME Extension | `io.github.noppomario.uti.Shell` | `/io/github/noppomario/uti/Shell` | `io.github.noppomario.uti.Shell1` | `PositionAtPointer(b activate)`, `SetAbove(b)`, `PointerOnDesktop() -> b`, `SetBlockBackgroundPress(b)`, signals `ClipboardChanged(s)`, `ShellPressed()` |

All `Daemon1` and `Shell1` methods reject callers that do not own
`io.github.noppomario.uti` (`AccessDenied`).

The popup hides on outside clicks unless pinned: clicks on app windows arrive
as focus loss, clicks on the Shell itself as `ShellPressed` (ADR-035).
With `mouse.desktopDoubleClick`, a hidden app answers `DoubleClicked` by asking
`PointerOnDesktop` and shows if true; `ShellPressed` within 500 ms of showing is
ignored. With `mouse.leftRightClick`, the app calls `SetMouseGrab` and
`SetBlockBackgroundPress` whenever either service appears, and opens the
Launcher at the pointer on `LeftRightClicked`. Mouse triggers open the Launcher
tab, everything else the Clipboard tab.

---

## File Locations

| File | Purpose |
| ---- | ------- |
| `/usr/bin/uti` | Main application |
| `/usr/bin/uti-daemon` | Keyboard daemon |
| `/usr/lib/udev/rules.d/99-uti-uinput.rules` | uinput access for the mouse mirrors |
| `/usr/lib/systemd/user/uti-daemon.service` | Daemon service (enabled per user) |
| `~/.config/uti/config.json` | User configuration |
| `~/.config/uti/launcher.json` | Launcher commands |
| `~/.local/share/uti/clipboard.json` | Clipboard history |
| `~/.config/uti/snippets.json` | Pinned snippets |
| `/usr/share/gnome-shell/extensions/uti@noppomario.github.io/` | GNOME extension |
| `/usr/share/glib-2.0/schemas/org.gnome.shell.extensions.uti.gschema.xml` | Extension settings schema |

On Windows, the files above under `~/.config/uti` and `~/.local/share/uti` are
in the `data` folder next to `uti.exe` while it exists (portable zip), else in
`%APPDATA%\uti`.
