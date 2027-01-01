# Configuration

Most of this is in Settings (**Ctrl+,**) too. On Windows the files are in `uti\data` (portable zip) or
`%APPDATA%\uti`. All pages: [README](../README.md#-documentation).

## Settings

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

## Snippets Data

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

## Launcher Configuration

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

For detailed configuration options, see [Launcher Configuration Guide](launcher-config.md).

## What Gets Installed

On Linux:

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
