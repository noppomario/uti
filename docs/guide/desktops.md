# Desktops

What differs between the desktops. How to install: [README](../../README.md#-quick-start).

## GNOME

The extension "uti for GNOME" opens the popup at the cursor, keeps the pinned window on top and adds
the [panel menu](usage.md#panel-menu-gnome). Without it, the popup opens at the center of the screen.

## KDE Plasma, Hyprland and Sway

Install `uti` and `uti-daemon` as in the README (the GNOME extension is not needed). On a Wayland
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

Limits:

- Without the layer shell (and on GNOME without uti for GNOME), the window appears at screen center and in the task list.
- On Sway, the item palette opened from Settings takes keys only after Settings is closed and it is clicked; the mouse works at once.

## Hyprland and Omarchy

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

## Windows

- Double Ctrl toggles the popup; the tray icon toggles it on click and has Show, Settings and Quit.
- If security software blocks the keyboard hook, set `"hotkey": "Ctrl+Shift+V"` (any modifiers
  plus a key) in `config.json` in the settings folder and restart uti.
- Power actions run at once (no confirmation dialog as on GNOME).
