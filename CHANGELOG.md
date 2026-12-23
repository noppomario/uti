# Changelog

Notes for users, newest first. Older versions: [releases](https://github.com/noppomario/uti/releases).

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
