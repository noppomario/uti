<div align="center">

<p><img src="docs/assets/hero.png" alt="Copy. Find. Launch. uti: clipboard history and app launcher in one"></p>

**Clipboard manager and app launcher in one, for Linux and Windows.**\
Find what you copied, paste snippets, open apps.

[![Release](https://img.shields.io/github/v/release/noppomario/uti)](https://github.com/noppomario/uti/releases)
[![CI](https://github.com/noppomario/uti/actions/workflows/ci.yml/badge.svg)](https://github.com/noppomario/uti/actions/workflows/ci.yml)
[![Code scanning](https://github.com/noppomario/uti/actions/workflows/codeql.yml/badge.svg)](https://github.com/noppomario/uti/actions/workflows/codeql.yml)
[![License](https://img.shields.io/badge/license-MIT-blue)](LICENSE)
[![Telemetry: none](https://img.shields.io/badge/telemetry-none-brightgreen)](#-privacy)
[![Last commit](https://img.shields.io/github/last-commit/noppomario/uti)](https://github.com/noppomario/uti/commits/main)

[![Fedora](https://img.shields.io/badge/Fedora-51A2DA?logo=fedora&logoColor=white)](#-linux)
[![Ubuntu](https://img.shields.io/badge/Ubuntu-E95420?logo=ubuntu&logoColor=white)](#-linux)
[![Arch Linux](https://img.shields.io/badge/Arch%20Linux-1793D1?logo=archlinux&logoColor=white)](#-linux)
[![Omarchy](https://img.shields.io/badge/Omarchy-1A1B26?logo=omarchy&logoColor=white)](#-linux)
[![Windows 11](https://img.shields.io/badge/Windows%2011-0078D4)](#-windows)

[![Wayland](https://img.shields.io/badge/Wayland-FFBC00?logo=wayland&logoColor=black)](docs/guide/desktops.md)
[![GNOME](https://img.shields.io/badge/GNOME-4A86CF?logo=gnome&logoColor=white)](docs/guide/desktops.md)
[![KDE Plasma](https://img.shields.io/badge/KDE%20Plasma-1D99F3?logo=kdeplasma&logoColor=white)](docs/guide/desktops.md)
[![Hyprland](https://img.shields.io/badge/Hyprland-58E1FF?logo=hyprland&logoColor=black)](docs/guide/desktops.md#hyprland-and-omarchy)
[![Sway](https://img.shields.io/badge/Sway-68751C?logo=sway&logoColor=white)](docs/guide/desktops.md)

[![Rust](https://img.shields.io/badge/Rust-000000?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![GTK4](https://img.shields.io/badge/GTK4-4A86CF?logo=gtk&logoColor=white)](https://gtk-rs.org/)
[![libadwaita](https://img.shields.io/badge/libadwaita-4A86CF?logo=gnome&logoColor=white)](https://gnome.pages.gitlab.gnome.org/libadwaita/)
[![GJS](https://img.shields.io/badge/GJS-F7DF1E?logo=javascript&logoColor=black)](https://gjs.guide/)
[![Biome](https://img.shields.io/badge/Biome-60A5FA?logo=biome&logoColor=white)](https://biomejs.dev/)
[![Conventional Commits](https://img.shields.io/badge/Conventional%20Commits-FE5196?logo=conventionalcommits&logoColor=white)](https://www.conventionalcommits.org/)

</div>

## ✨ Features

- 📋 **Clipboard history**: what you copied, newest first. Pick an entry to copy it again
- ⭐ **Snippets**: texts you use often, added from the history or written by you
- 🚀 **App launcher**: your apps by category, many with their recent files, and your own folders, files, links and commands

<p align="center"><img src="docs/assets/demo.webp" alt="Finding a copied text and pasting it, pasting a snippet, and opening an app from a folder, with the keys that do it" width="800"></p>

Also:

- 🔍 Type to search the history, the snippets or your apps
- 📍 Opens at the mouse pointer on GNOME, KDE Plasma, Hyprland and Windows: press **Ctrl twice**, or use a key binding or the mouse
- 📌 Pin it to keep it open and on top, and drag items into place
- 🎨 Looks native: GTK4 / libadwaita, with your light or dark style and accent color, and frosted glass where the desktop can blur
- 🌐 English and Japanese

## 🚀 Quick Start

### 🐧 Linux

Fedora 44+, Ubuntu 26.04+, Omarchy and Arch Linux, on x86_64. In a terminal:

```bash
curl -fsSL https://github.com/noppomario/uti/releases/latest/download/install.sh | bash
```

Then **log out and back in**, start uti and press **Ctrl twice**.

[The script](install.sh) adds the repository for your system, installs uti from it and runs
[`uti --setup`](#what-uti---setup-does). Updates then come with your system's updates.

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

#### What `uti --setup` does

The last step of the installation. It tells you what it does and asks for your password if needed:

- adds you to the `input` group, which the keyboard daemon needs ([why](#-privacy))
- enables the daemon (`uti-daemon.service`) for your user
- on GNOME, enables the "uti for GNOME" extension: panel icon with menu, and the popup at the
  cursor. Without it, the popup opens at the center of the screen

It is safe to run again, for example after installing a missing package.

#### Desktops

GNOME 50 or 51 on Wayland (recommended), KDE Plasma 6.5+, Hyprland and Sway. What differs between
them, and key bindings for Hyprland and Omarchy: [Desktops](docs/guide/desktops.md). Other systems need
libadwaita 1.9+ and systemd, which runs the service that detects double Ctrl (so not Alpine, Artix
or Void); other Wayland and X11 desktops work with limits.

### 🪟 Windows

Windows 11, x64.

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

If security software blocks double Ctrl, [use another shortcut](docs/guide/desktops.md#windows).

## 📖 Usage

| Key | Does |
| --- | ---- |
| **Ctrl** twice | Opens and closes uti |
| **←** / **→** | Switches between clipboard, snippets and launcher |
| **↑** / **↓** and **Enter**, or **1-9** | Copies the entry, to paste with **Ctrl+V**, or opens the app |
| Just type | Searches |
| Right-click, or **Menu** | What you can do with the entry: edit, delete, add to snippets, ... |
| **Ctrl+?** | Lists all keys |
| **Ctrl+,** | Opens the settings |

All operations: [Usage](docs/guide/usage.md). Settings files and more: [Documentation](#-documentation).

### Updating

On Linux, updates come with your system's updates, from the repository added at installation:

- **GNOME Software** (Check for Updates in the panel menu or settings): it downloads updates and notifies you; Restart & Update installs them.
- **Terminal**: Settings > About shows the command for your system, on Windows too if a package manager installed uti.

On Linux, log out and back in afterwards. The daemon restarts itself, but the running app and the extension keep the old version until the next login.

<div id="privacy"></div>

## 🔒 Privacy

- **Nothing leaves your computer**: no account, no sync, no telemetry, no connections at all.
- **The history is a file that is not encrypted**, which on Linux only your user can read. Text that password
  managers mark as secret is skipped.
- **On Linux, uti needs your user in the `input` group** to notice double Ctrl and the mouse triggers.
  Every program you run can then read all keyboards and mice, and type and click as you, not only uti. Without the group and
  `uti-daemon`, open uti from a key binding with `uti --toggle`.

Details: [SECURITY](SECURITY.md).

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

<details>
<summary><strong>Hide the panel button?</strong></summary>

The panel button belongs to uti for GNOME (the app itself shows no tray icon). To hide it and use double Ctrl only:

```bash
gsettings set org.gnome.shell.extensions.uti enable-tray-icon false
```

</details>

## ⚠️ Known Limitations

- **Text only**: pictures and files that you copy are not kept in the history.
- **GNOME without uti for GNOME**: only the text on the clipboard when the popup opens is recorded.
- **Sway and COSMIC**: the popup opens at the center of the screen, as they do not tell where the pointer is.
- **Recent files**: only apps that write to `recently-used.xbel` (GTK/GNOME apps) and VSCode are supported. KDE apps and most Electron apps are not supported.

## 🗑️ Uninstallation

On Linux, first disable the daemon (removing its package cannot do that for you), then remove the
packages and their repository.

<details>
<summary>Remove from Fedora</summary>

```bash
systemctl --user disable --now uti-daemon.service
sudo dnf remove uti uti-daemon gnome-shell-extension-uti
sudo dnf copr remove noppomario/uti
```

</details>

<details>
<summary>Remove from Ubuntu</summary>

```bash
systemctl --user disable --now uti-daemon.service
sudo apt remove uti uti-daemon gnome-shell-extension-uti
sudo add-apt-repository --remove ppa:noppomario/uti
```

</details>

<details>
<summary>Remove from Omarchy and Arch Linux</summary>

```bash
systemctl --user disable --now uti-daemon.service
sudo pacman -Rs uti uti-daemon  # add gnome-shell-extension-uti on GNOME
sudo sed -i '/^\[home_noppomario_uti_Arch\]$/,/^Server/d' /etc/pacman.conf
```

</details>

To leave the `input` group too:

```bash
sudo gpasswd -d $USER input
```

Your settings and history stay in `~/.config/uti` and `~/.local/share/uti`, and
`~/.config/autostart/uti.desktop` if uti started at login. Delete them to leave nothing.

On Windows, turn off Settings > Launch at Login, quit uti, then run
`scoop uninstall uti`, or delete the `uti` folder.
`%APPDATA%\uti` has the settings, if the zip was not the portable one.

## 📚 Documentation

Using uti:

| Page | What is in it |
| ---- | ------------- |
| [Usage](docs/guide/usage.md) | Every operation: keys, menus, editing, dragging, pinning |
| [Desktops](docs/guide/desktops.md) | What differs on GNOME, KDE Plasma, Hyprland, Sway and Windows; key bindings |
| [Configuration](docs/guide/configuration.md) | The settings files, and what an installation changes on your system |
| [Launcher](docs/guide/launcher-config.md) | Your own launcher menu, written by hand |
| [Security](SECURITY.md) | What uti reads and stores, and how to report a problem |
| [Changelog](CHANGELOG.md) | What is new in each version |

Working on uti:

| Page | What is in it |
| ---- | ------------- |
| [Product](docs/PRODUCT.md) | What uti wants to be, and what stays out |
| [Architecture](docs/ARCHITECTURE.md) | The parts of uti and how they talk to each other |
| [Development](docs/DEVELOPMENT.md) | Setup, checks, releases and packaging |
| [Decisions](docs/adr/README.md) | Why things are the way they are |

## 📄 License

[MIT](LICENSE). The icons are GNOME's: [LGPL 3 or CC BY-SA 3.0](app/packaging/LICENSE-icons).
