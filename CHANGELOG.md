# Changelog

Notes for users, newest first. Older versions: [releases](https://github.com/noppomario/uti/releases).

## 0.12.0

uti now comes from the package service of each system: **one command installs it, and it is updated with everything else**. On Windows, commands and links in the Launcher start again, and many bugs are gone on every system.

### New

- **Linux, one command**: the [installer](https://github.com/noppomario/uti#-quick-start) adds the repository for your system (COPR on Fedora, a PPA on Ubuntu 26.04+, the Open Build Service on Omarchy and Arch Linux), installs uti and sets it up. If you installed the `.deb` files, run it once: later versions then come with your system's updates.
- **Windows, winget**: `winget install noppomario.uti`, once Microsoft has accepted uti, which can take weeks. The portable zip and Scoop work as before.
- **`uti --setup`** (Linux) does the last step of the installation: the `input` group, the service for double Ctrl and the GNOME extension. Run it again when something of this is missing.
- **Settings > About** shows the update command of your system.
- **uti tells what failed**: something that cannot start, open or be saved is named in the window, and the popup or the editor stays open.

### Fixed

Bugs that 0.11.1 has, too.

Windows:

- No command of the Launcher started, and no file or link that opens in an ordinary program.
- uti did not start on a PC without the Visual C++ runtime. The zips have it now.
- A click right after a menu or "Add Items" opened could be lost.
- History, settings or snippets could be lost if a virus scanner or backup had the file open while uti started.
- A slow app could hold up the keyboard and the mouse.

Linux:

- GNOME: a touch outside hides the popup, it opens on the monitor of the pointer, and choosing a candidate of an input method no longer hides it. A pinned popup stays in front after the lock screen.
- KDE Plasma, Hyprland and Sway: power actions work with the services of these desktops.
- Omarchy, Arch Linux and Ubuntu: updates restart the service for double Ctrl.

Everywhere:

- Ctrl with a click, the wheel or another held key in between no longer counts as double Ctrl.
- Files edited by hand: uti reads them again before it saves, keeps what it does not know, and keeps every file that it cannot read as `.broken`. "Reload Configuration" no longer drops anything when a file has an error.
- Launcher: apps installed while uti runs show up, Space starts the selected item, deleted recent files are not listed, and search finds different items of the same name.
- A pinned popup dragged to the edge of the screen no longer takes half of it, and the last row is no longer cut.
- Names of opened files no longer go to the log.
- Several fixes for privacy. Please update.

### Known issues

- Sway: uti opens at the center of the screen, because Sway does not tell where the pointer is.
- Windows: quit uti before you update it. The files are not code-signed, so Windows may warn at the first start.
- Not tested: COSMIC, typing with input methods such as Japanese, and several or scaled screens on Windows.

**Update**: Fedora `sudo dnf upgrade --refresh`; Ubuntu the installer, once; Scoop `scoop update uti`. On Linux, log out and back in afterwards.

**All changes**: [v0.11.1...v0.12.0](https://github.com/noppomario/uti/compare/v0.11.1...v0.12.0)

## 0.11.1

uti now runs on **Windows 11**, **KDE Plasma**, **Hyprland (Omarchy)** and **Sway**, and installs on **Ubuntu 26.04+**. On GNOME it is mostly a bug fix release.

This is the first release since 0.10.0; 0.11.0 was never published.

### New

- **Windows 11 (x64)**: the same popup, with double Ctrl, clipboard history, snippets, launcher, tray icon and paste. Take `uti-0.11.1-windows-x64-portable.zip`, extract it and run `uti\uti.exe`, or use [Scoop](https://github.com/noppomario/uti#-windows). If a security tool blocks the keyboard hook, a normal shortcut can replace double Ctrl (`hotkey`). The files are not code-signed, so Windows may warn at the first start.
- **KDE Plasma 6.5+, Hyprland and Sway** on Wayland: the popup opens above other windows, at the pointer (on Sway in the center of the screen), with clipboard history and a tray icon. No GNOME extension needed.
- **Omarchy**: the popup follows the accent color of the theme.
- **Ubuntu 26.04+ and Debian testing**: `.deb` files below ([how to install](https://github.com/noppomario/uti#-quick-start)).
- **Fedora KDE and other spins**: the installer and the packages add the GNOME extension only where GNOME Shell is installed.
- **`uti --toggle`** opens and closes the popup from a key binding or a script, `uti --settings` opens the settings.

### Fixed

Bugs that 0.10.0 has, too:

- Text that a password manager marks as secret could end up in the clipboard history once the password manager was closed. Look through your history if you use one, and delete what does not belong there.
- A deleted copy could come back, and copying the same text again was not always recorded.
- With the search bar shown, typing on a list did not start a search.
- "Add Items" opened from Settings stayed invisible while the popup was hidden.
- The previous search was still there when the popup opened again.
- Settings, snippets or history files that uti cannot read were overwritten. They are now kept as `.broken`.
- A file removed from Recent Files stayed in the list.
- On a busy computer the popup could open away from the pointer and without the keyboard, slow Ctrl presses could count as a double Ctrl, and the popup could hide after its file chooser closed.

### Known issues

- Windows: a click right after a menu or "Add Items" opens is rarely lost; click again. Fixed in the next release.
- Sway: uti cannot open at the pointer, because Sway does not tell where it is.
- Not tested: COSMIC, input methods such as Japanese, and several or scaled screens on Windows.

**Update**: on Fedora with `sudo dnf upgrade --refresh`; on GNOME, log out and back in afterwards so the extension is updated too.

**All changes**: [v0.10.0...v0.11.1](https://github.com/noppomario/uti/compare/v0.10.0...v0.11.1)
