# Usage

Everything uti does, in detail. The start is in the [README](../../README.md#-usage).
What differs between the desktops: [Desktops](desktops.md).

## Operation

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

## Panel Menu (GNOME)

Click the uti panel icon for options:

- **Show/Hide**: Toggle window visibility
- **Settings**: Open settings window (includes auto-start)
- **Check for Updates**: Open the Updates page of GNOME Software
- **GitHub**: Open project page
- **Quit**: Exit application
