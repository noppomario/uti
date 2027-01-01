<div align="center">

<p><img src="docs/assets/hero.png" alt="Copy. Find. Launch. uti: clipboard history and app launcher in one"></p>

**Everything you copied and everything you open, in one small popup.**\
Clipboard history, snippets and an app launcher for Linux and Windows.

[![Release](https://img.shields.io/github/v/release/noppomario/uti)](https://github.com/noppomario/uti/releases)
[![CI](https://github.com/noppomario/uti/actions/workflows/ci.yml/badge.svg)](https://github.com/noppomario/uti/actions/workflows/ci.yml)
[![Code scanning](https://github.com/noppomario/uti/actions/workflows/codeql.yml/badge.svg)](https://github.com/noppomario/uti/actions/workflows/codeql.yml)
[![License](https://img.shields.io/badge/license-MIT-blue)](LICENSE)
[![Telemetry: none](https://img.shields.io/badge/telemetry-none-brightgreen)](docs/PRODUCT.md)
[![Last commit](https://img.shields.io/github/last-commit/noppomario/uti)](https://github.com/noppomario/uti/commits/main)

[![Fedora](https://img.shields.io/badge/Fedora-51A2DA?logo=fedora&logoColor=white)](#-system-requirements)
[![Ubuntu](https://img.shields.io/badge/Ubuntu-E95420?logo=ubuntu&logoColor=white)](#-system-requirements)
[![Arch Linux](https://img.shields.io/badge/Arch%20Linux-1793D1?logo=archlinux&logoColor=white)](#-system-requirements)
[![Omarchy](https://img.shields.io/badge/Omarchy-1A1B26?logo=omarchy&logoColor=white)](#-system-requirements)
[![Windows 11](https://img.shields.io/badge/Windows%2011-0078D4)](#-windows)

[![Wayland](https://img.shields.io/badge/Wayland-FFBC00?logo=wayland&logoColor=black)](#-system-requirements)
[![GNOME](https://img.shields.io/badge/GNOME-4A86CF?logo=gnome&logoColor=white)](#-system-requirements)
[![KDE Plasma](https://img.shields.io/badge/KDE%20Plasma-1D99F3?logo=kdeplasma&logoColor=white)](#-kde-plasma-hyprland-and-sway)
[![Hyprland](https://img.shields.io/badge/Hyprland-58E1FF?logo=hyprland&logoColor=black)](#hyprland-and-omarchy)
[![Sway](https://img.shields.io/badge/Sway-68751C?logo=sway&logoColor=white)](#-kde-plasma-hyprland-and-sway)

[![Rust](https://img.shields.io/badge/Rust-000000?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![GTK4](https://img.shields.io/badge/GTK4-4A86CF?logo=gtk&logoColor=white)](https://gtk-rs.org/)
[![libadwaita](https://img.shields.io/badge/libadwaita-4A86CF?logo=gnome&logoColor=white)](https://gnome.pages.gitlab.gnome.org/libadwaita/)
[![SQLite](https://img.shields.io/badge/SQLite-003B57?logo=sqlite&logoColor=white)](https://sqlite.org/)
[![GJS](https://img.shields.io/badge/GJS-F7DF1E?logo=javascript&logoColor=black)](https://gjs.guide/)
[![Biome](https://img.shields.io/badge/Biome-60A5FA?logo=biome&logoColor=white)](https://biomejs.dev/)
[![Conventional Commits](https://img.shields.io/badge/Conventional%20Commits-FE5196?logo=conventionalcommits&logoColor=white)](https://www.conventionalcommits.org/)

</div>

## ✨ Features

- 📋 **Clipboard History**: Stores copied texts for quick access
- ⭐ **Snippets**: Keep frequently used text; add from clipboard history, manage in Settings
- 🚀 **App Launcher**: Cascading menu of installed apps by category, power actions, folders, files, links and your own commands, with recent files for each app
- 🔍 **Search**: Filter clipboard history or search system applications in real-time
- 🎹 **Quick to Open**: Press Ctrl twice quickly (within 300ms) to show/hide the window; mouse triggers and key bindings work too
- 📌 **Window Pinning**: Pin button keeps the window always-on-top with auto-hide disabled
- 🖥️ **Panel Menu**: Show/Hide, Settings and more from the GNOME panel (uti for GNOME) or the tray (KDE Plasma, Hyprland, Windows)
- 📍 **Cursor Positioning**: Window appears at cursor location on GNOME, KDE Plasma, Hyprland and Windows
- 🎨 **Native Look**: GTK4 / libadwaita; follows the system light/dark style (or your choice) and accent color, with frosted glass where the desktop can blur
- 🔄 **Auto-start**: Optional auto-start on login (Settings)

## 📋 System Requirements

- **OS**: Linux with libadwaita 1.9+ (Fedora 44+, Ubuntu 26.04+, Omarchy / Arch Linux)
- **systemd**: runs the service that detects double Ctrl. Distributions without it
  (Alpine, Artix, Void, ...) are not supported
- **Desktop**: GNOME 50 or 51 on Wayland (recommended), KDE Plasma 6.5+, Hyprland
  (Omarchy) and Sway on Wayland; other Wayland/X11 environments (limited)
- **Architecture**: x86_64
- **Windows**: Windows 11 x64

## 🚀 Quick Start

### Linux

In a terminal:

```bash
curl -fsSL https://github.com/noppomario/uti/releases/latest/download/install.sh | bash
```

Then **log out and back in**, start uti and press **Ctrl twice**.

[The script](install.sh) adds the repository for your system, installs uti from it and runs
[`uti --setup`](#what-uti---setup-does-linux). Updates then come with your system's updates.

| System | Repository |
| ------ | ---------- |
| Fedora 44+ | [COPR](https://copr.fedorainfracloud.org/coprs/noppomario/uti/) |
| Ubuntu 26.04+ | [PPA](https://launchpad.net/~noppomario/+archive/ubuntu/uti) |
| Omarchy, Arch Linux | [Open Build Service](https://build.opensuse.org/package/show/home:noppomario:uti/uti) |

Without the script:

<details>
<summary>Fedora</summary>

```bash
sudo dnf copr enable noppomario/uti
sudo dnf install uti uti-daemon gnome-shell-extension-uti  # leave out the extension outside GNOME
uti --setup
```

On Fedora Atomic (Silverblue, Kinoite, ...), run these commands, reboot, run `uti --setup`, then
log out and back in:

```bash
sudo curl -fsSLo /etc/yum.repos.d/noppomario-uti.repo \
  "https://copr.fedorainfracloud.org/coprs/noppomario/uti/repo/fedora-$(rpm -E %fedora)/noppomario-uti-fedora-$(rpm -E %fedora).repo"
rpm-ostree install uti uti-daemon  # add gnome-shell-extension-uti on Silverblue
```

</details>

<details>
<summary>Ubuntu</summary>

```bash
sudo add-apt-repository ppa:noppomario/uti
sudo apt install uti uti-daemon gnome-shell-extension-uti  # leave out the extension outside GNOME
uti --setup
```

</details>

<details>
<summary>Omarchy and Arch Linux</summary>

```bash
repo=https://download.opensuse.org/repositories/home:/noppomario:/uti/Arch/x86_64
curl -fsSLO $repo/home_noppomario_uti_Arch.key
sudo pacman-key --add home_noppomario_uti_Arch.key
sudo pacman-key --lsign-key "$(gpg --show-keys --with-colons home_noppomario_uti_Arch.key | awk -F: '/^fpr/ { print $10; exit }')"
printf '\n[home_noppomario_uti_Arch]\nSigLevel = Required\nServer = %s\n' $repo | sudo tee -a /etc/pacman.conf
sudo pacman -Syu uti uti-daemon  # add gnome-shell-extension-uti on GNOME
uti --setup
```

If updates stop with a key error, or Omarchy reset `/etc/pacman.conf` (it does when you change
its channel), run the script above.

</details>

### Windows 11

**Portable zip**: download `uti-<version>-windows-x64-portable.zip` from the
[latest release](https://github.com/noppomario/uti/releases/latest), extract it anywhere and run
`uti\uti.exe`. Nothing is installed: settings and history stay in `uti\data` (delete that folder
to use `%APPDATA%\uti` instead).

**[Scoop](https://scoop.sh/)**, which can also update uti:

```powershell
scoop install https://github.com/noppomario/uti/releases/latest/download/uti.json
scoop update uti  # later; quit uti first
```

Then start `uti` and press **Ctrl twice**. Settings > Launch at Login starts uti with Windows.

### What `uti --setup` does (Linux)

The last step of the installation. It tells you what it does and asks for your password if needed:

- adds you to the `input` group, which the keyboard daemon needs ([why](#about-the-input-group))
- enables the daemon (`uti-daemon.service`) for your user
- on GNOME, enables the "uti for GNOME" extension: panel icon with menu, and the popup at the
  cursor. Without it, the popup opens at the center of the screen

It is safe to run again, for example after installing a missing package.

<details>
<summary>Hide the panel button?</summary>

The panel button belongs to uti for GNOME (the app itself shows no tray icon). To hide it and use double Ctrl only:

```bash
gsettings set org.gnome.shell.extensions.uti enable-tray-icon false
```

</details>

## 🔷 KDE Plasma, Hyprland and Sway

Install `uti` and `uti-daemon` as above (the GNOME extension is not needed). On a Wayland
session with Plasma 6.5 or later, uti shows the popup as a layer-shell overlay at the pointer
(found through a short KWin script), watches the clipboard over the data-control protocol, and
puts a tray icon with Show, Settings and Quit in the system tray (left click toggles).
Hyprland (Omarchy) gets the same, with the pointer position from Hyprland's IPC. Sway and
COSMIC open the popup at the center of the screen; a pick, a click elsewhere
or double Ctrl hides it. Power actions ask first on KDE Plasma, and run at once on the others.

The service that detects double Ctrl starts with the session's `graphical-session.target`. Plain
Sway and Hyprland setups may not start that; `uti --setup` tells so. Then have the compositor start
the service: `exec systemctl --user start uti-daemon.service` (Sway) or
`exec-once = systemctl --user start uti-daemon.service` (Hyprland).

### Hyprland and Omarchy

Double Ctrl works as everywhere; to toggle the popup with a key binding too, bind `uti --toggle` (it toggles the
running uti, or starts it shown). Hyprland 0.55 and later read `~/.config/hypr/hyprland.lua`:

```lua
hl.bind("SUPER + CTRL + V", hl.dsp.exec_cmd("uti --toggle"))
-- Optional: open and close the popup without animation
hl.layer_rule({ match = { namespace = "^uti$" }, no_anim = true })
```

With `hyprland.conf`: `bind = SUPER CTRL, V, exec, uti --toggle`. On Omarchy, put the binding
in `~/.config/hypr/bindings.lua`; this one takes over Omarchy's clipboard manager key:

```lua
o.rebind("SUPER + CTRL + V", "Clipboard (uti)", "uti --toggle")
```

On Omarchy the popup also follows the theme's accent color (Omarchy sets light / dark), the
tray icon sits in the bar's tray, and Settings > Launch at Login works through the session's
XDG autostart.

## 🪟 Windows

- Double Ctrl toggles the popup; the tray icon toggles it on click and has Show, Settings and Quit.
- If security software blocks the keyboard hook, set `"hotkey": "Ctrl+Shift+V"` (any modifiers
  plus a key) in `config.json` in the settings folder and restart uti.
- Power actions run at once (no confirmation dialog as on GNOME).

## 🎯 Why uti?

**Solving the challenges of Wayland environments with modern tooling.**

- 🔒 **Wayland Limitations**: Wayland restricts global keyboard shortcuts. Launching apps with double Ctrl press cannot be achieved through standard desktop settings. Additionally, Wayland prevents apps from querying global cursor position or setting their own window position, requiring compositor (GNOME Shell) integration for cursor-relative window positioning.

- 🔍 **No Existing Tools**: No clipboard manager was found that works natively on Wayland and can be triggered by double Ctrl press.

- ⚡ **Daemon Architecture**: A dedicated Rust daemon monitors keyboard input via evdev, enabling flexible shortcuts independent of the desktop environment.

- 🦀 **Native Stack**: Written entirely in Rust with GTK4 / libadwaita, so it looks and behaves like a GNOME app.

- 🧩 **GNOME Integration**: Custom extension displays window at cursor position and provides native panel icon—features impossible for regular Wayland apps.

## 🛠️ Tech Stack

| Layer | Technology |
| ----- | ---------- |
| 🦀 App | Rust + gtk4-rs + libadwaita |
| 🎹 Daemon | Rust + evdev + uinput + D-Bus |
| 🧩 GNOME extension | GJS |
| 🔧 Tooling | mise, just, lefthook, clippy, cargo-deny, Biome (extension), rumdl |

## 📖 Usage

<div align="center">

<img src="docs/assets/screenshot_1.png" alt="Clipboard tab" width="200">
<img src="docs/assets/screenshot_2.png" alt="Launcher tab" width="200">
<img src="docs/assets/screenshot_3.png" alt="Folder open in the launcher" width="294">

</div>

### Basic Operation

1. Press **Ctrl twice quickly** to toggle window visibility; it opens on the Clipboard tab. Optional mouse triggers (Settings > Mouse) open the Launcher tab. `uti --toggle` toggles it from a key binding or script
2. Use **←/→** to switch between Clipboard, Snippets, and Launcher tabs
3. Use **↑/↓** to navigate items, **Enter** to select: a clipboard entry or snippet is copied and
   the popup hides, then **Ctrl+V** pastes it
4. Press **1-9** to quickly select an item by its number
5. Press **Ctrl+F** to focus the search bar
6. **Type to search**: Filter items or search system applications
7. **Escape** clears search and returns focus to the list. **Ctrl+?** (or Settings > General) lists the keys
8. **Right-click** a row (on a touchscreen hold it) or press **Menu** / **Shift+F10** for its actions:
   - Clipboard: Add to Snippets (**Ctrl+D**; the item stays in history), Delete from History (**Delete**)
   - Snippets: Edit (**F2**), New Snippet, Move Up / Down, Delete (**Delete**)
   - Launcher: Edit (**F2**), Add Folder / Separator / Command / File / Folder Link / URL,
     All Items, Move Up / Down, Delete (**Delete**). New items go before the row
   - **Ctrl+Z** or **Undo** puts back what was just deleted (not a recent file), or takes an added snippet
     out again, for a few seconds
   - Edit and the add entries open an editor beside the popup: **Enter** saves (**Ctrl+Enter**
     in a snippet's text), **Escape** cancels
9. Press **Ctrl+,** to open the settings; **Ctrl+W** closes them, or hides the popup
10. In **Launcher tab**, hover a row with **›** or press **→** to open its folder or recent files
11. Click **📌** (pin button) to keep window always-on-top and disable auto-hide; double Ctrl does
    not hide it either
    - While pinned, drag rows to reorder snippets and organize the Launcher: drop on the
      middle of a folder to move into it, or rest on it to open it. Rows inside generated
      menus (apps, power actions) are copied. Files, folders and links dragged from other
      apps are added as launcher items
    - **All Items…** (or Settings > Launcher > Add Items) opens the item palette beside the
      popup, pinning it while open: drag items onto the Launcher, or pick a category with
      **←/→** and add the selected item before the row with **Enter**
    - While pinned, drag the window's edges to resize it. Each `theme.size` keeps its own
      size; Settings > Appearance resets the current one. Outside GNOME and Windows, only the
      right and bottom edges can be dragged
    - **Note**: Always-on-top requires the "uti for GNOME" extension on GNOME/Wayland. Without the extension, only auto-hide is disabled. On KDE Plasma the popup is always on top.

### Panel Menu (GNOME)

Click the uti panel icon for options:

- **Show/Hide**: Toggle window visibility
- **Settings**: Open settings window (includes auto-start)
- **Check for Updates**: Open the Updates page of GNOME Software
- **GitHub**: Open project page
- **Quit**: Exit application

### Updating

On Linux, updates come with your system's updates, from the repository added at installation:

- **GNOME Software** (Check for Updates in the panel menu or settings): it downloads updates and notifies you; Restart & Update installs them.
- **Terminal**: Settings > About shows the command for your system, on Windows too if a package manager installed uti.

On Linux, log out and back in afterwards. The daemon restarts itself, but the running app and the extension keep the old version until the next login.

## ⚙️ Configuration

Configuration file: `~/.config/uti/config.json`

```json
{
  "theme": {
    "colorScheme": "system",
    "glass": true,
    "size": "normal",
    "scrollbar": "overlay"
  },
  "clipboardHistoryLimit": 50,
  "language": "en",
  "mouse": {
    "desktopDoubleClick": false,
    "leftRightClick": false
  }
}
```

| Option | Type | Default | Description |
| ------ | ---- | ------- | ----------- |
| `theme.colorScheme` | string | `system` | `system` (follow its light/dark style), `light`, `dark` |
| `theme.glass` | boolean | `true` | Frosted glass: the blurred background shows through the window. GNOME 51, KDE Plasma 6.7 and Hyprland 0.56 or later, with GTK 4.24; elsewhere, and with high contrast, the window is opaque |
| `theme.size` | string | `normal` | `minimal` (dense; key hints hidden, search bar shown while searching), `normal`, `wide` |
| `theme.windowSizes` | object | none | Window `[width, height]` by `theme.size`, saved when the pinned window is resized |
| `theme.scrollbar` | string | `overlay` | List scrollbar: `overlay` (shown while scrolling), `always`, `hidden` (still scrolls) |
| `clipboardHistoryLimit` | number | `50` | Max clipboard items to store |
| `language` | string | `en` | Language of the app: `en` (English), `ja` (日本語) |
| `mouse.desktopDoubleClick` | boolean | `false` | Show the window on a left double click on the desktop background (GNOME with uti for GNOME, KDE Plasma, Hyprland, Windows; touchpad taps are not detected on Linux) |
| `mouse.leftRightClick` | boolean | `false` | Show the window on a right click while holding left, anywhere. Mice with real buttons only; uti-daemon grabs them and re-emits their events (left is the left button, also when the desktop swaps them), and the desktop's left long-press menu is disabled |
| `hotkey` | string | none | Windows only: a shortcut such as `Ctrl+Shift+V` that replaces double Ctrl (read at start); Shift alone is not enough for a letter, digit or Space |

The accent color is the system's (on Omarchy, the theme's); `theme.color` and `theme.accentColor` are ignored.

A `config.json` or `snippets.json` that cannot be read is kept beside as `.broken` (`.broken-2` and
so on if there is one already) when uti writes a new one.

### Snippets Data

Snippets are stored in `~/.config/uti/snippets.json`:

```json
{
  "items": [
    { "id": "my-email", "label": "My Email", "value": "user@example.com" }
  ]
}
```

- `id`: Optional unique identifier (any string; uti gives one to snippets without)
- `label`: Optional display name (shows `value` if omitted)
- `value`: The actual text to copy

To add snippets manually, edit this file.

### Launcher Configuration

Launcher items: `~/.config/uti/launcher.json`. Without it, the Launcher shows installed apps
by category and power actions. Right-click an item (or press F2 / Del) to edit it from the popup.

```json
{
  "commands": [
    {
      "id": "nautilus",
      "name": "Files",
      "command": "nautilus",
      "historySource": { "type": "recently-used", "appName": "org.gnome.Nautilus" }
    },
    {
      "id": "vscode",
      "name": "VSCode",
      "command": "code",
      "historySource": { "type": "vscode", "path": "~/.config/Code/User/globalStorage/state.vscdb" }
    }
  ]
}
```

For detailed configuration options, see [Launcher Configuration Guide](docs/launcher-config.md).

## 🔧 Troubleshooting

<details>
<summary><strong>Daemon Won't Start</strong></summary>

Run `uti --setup` again, then log out and back in. Afterwards `groups` should include `input`.

Check daemon status:

```bash
systemctl --user status uti-daemon.service
journalctl --user -u uti-daemon.service -n 50
```

</details>

<details>
<summary><strong>Panel Icon Not Visible (GNOME)</strong></summary>

Run `uti --setup`, then log out and back in: GNOME Shell only finds new extensions at login.

</details>

## 🗑️ Uninstallation

On Linux, first disable the daemon (removing its package cannot do that for you), then remove the
packages and their repository.

Fedora:

```bash
systemctl --user disable --now uti-daemon.service
sudo dnf remove uti uti-daemon gnome-shell-extension-uti
sudo dnf copr remove noppomario/uti
```

Ubuntu:

```bash
systemctl --user disable --now uti-daemon.service
sudo apt remove uti uti-daemon gnome-shell-extension-uti
sudo add-apt-repository --remove ppa:noppomario/uti
```

Omarchy and Arch Linux:

```bash
systemctl --user disable --now uti-daemon.service
sudo pacman -Rs uti uti-daemon  # add gnome-shell-extension-uti on GNOME
sudo sed -i '/^\[home_noppomario_uti_Arch\]$/,/^Server/d' /etc/pacman.conf
```

To leave the input group too:

```bash
sudo gpasswd -d $USER input
```

Your settings and history stay in `~/.config/uti` and `~/.local/share/uti`, and
`~/.config/autostart/uti.desktop` if uti started at login. Delete them to leave nothing.

On Windows, turn off Settings > Launch at Login, quit uti, then run
`scoop uninstall uti`, or delete the `uti` folder.
`%APPDATA%\uti` has the settings, if the zip was not the portable one.

## ⚠️ Known Limitations

- **Window position (no layer shell)**: Without uti for GNOME (GNOME) or the layer shell (KDE Plasma, Sway, Hyprland, COSMIC), the window appears at screen center and in the task list.
- **Window position (Sway, COSMIC)**: The popup opens at the center of the screen; only KWin and Hyprland tell uti where the pointer is.
- **Clipboard history on GNOME without uti for GNOME**: Only the text that is on the clipboard when the popup opens is recorded.
- **Item palette (Sway)**: Opened from Settings, it takes keys only after Settings is closed and it is clicked; the mouse works at once.
- **Recent files support**: Only apps that write to `recently-used.xbel` (GTK/GNOME apps) and VSCode are supported. KDE apps and most Electron apps are not supported.

## 🏗️ Architecture

| Component | Role |
| --------- | ---- |
| **uti-daemon** | Detects double Ctrl press via evdev |
| **uti** | Clipboard manager + App launcher UI (GTK4 / libadwaita) |
| **uti for GNOME** | GNOME Shell extension for panel menu, cursor positioning, and always-on-top control (optional) |

For details, see [Architecture Documentation](docs/ARCHITECTURE.md).

## 📦 What Gets Installed

When you install uti, the following changes are made to your system:

| Component | Location | Description |
| --------- | -------- | ----------- |
| **uti** | `/usr/bin/uti` | Main application (`uti` package) |
| **uti-daemon** | `/usr/bin/uti-daemon` | Keyboard daemon (`uti-daemon` package) |
| **User service** | `/usr/lib/systemd/user/uti-daemon.service` | Daemon autostart service (enabled per user) |
| **Config** | `~/.config/uti/` | User configuration, snippets, launcher config |
| **Data** | `~/.local/share/uti/` | Clipboard history |
| **Input group** | `/etc/group` | Your user is added to the `input` group |
| **udev rule** | `/usr/lib/udev/rules.d/99-uti-uinput.rules` | Enables uinput access for the right-click trigger |
| **uti for GNOME** | `/usr/share/gnome-shell/extensions/uti@noppomario.github.io/` | GNOME Shell extension, system-wide (`gnome-shell-extension-uti` package) |
| **Repository** | `/etc/yum.repos.d/`, `/etc/apt/sources.list.d/` or `/etc/pacman.conf` | COPR, PPA or Open Build Service, for updates |

### About the Input Group

The daemon needs to read keyboard events from `/dev/input/*` devices and write to `/dev/uinput` for the trigger "Right-Click While Holding Left to Show". This requires membership in the **input group**. `uti --setup` adds your user to this group.

**Security note**: Members of the input group can read all input devices (keyboard, mouse) and create virtual input devices. This is necessary for double-Ctrl detection and the mouse triggers to work.

## 👨‍💻 Development

For development setup, see [DEVELOPMENT.md](docs/DEVELOPMENT.md).

## 📄 License

[MIT](LICENSE)
