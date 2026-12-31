# Privacy policy

This is about uti on every system, also the version in the Microsoft Store.

**uti sends nothing.** It makes no connections, has no account and no telemetry, and its developer gets
no data from it. Links and "Check for Updates" open in your browser or the store of your system, which
have policies of their own.

uti watches input and the clipboard, so this is what it does with them:

- **Clipboard**: copied text is kept in the history, **unencrypted**, in a file that stays on your
  computer. Text that password managers mark as secret is skipped; a password copied from an app that
  does not mark it is recorded.
- **Keyboard and mouse**: `uti-daemon` (Linux) reads the devices in `/dev/input`; on Windows the app
  uses low-level hooks, or none for the keyboard with `hotkey` set. Both look for double Ctrl and the
  mouse triggers only. Keys are neither stored nor logged.
- **Your snippets, launcher and settings** are files on your computer too. To list recent files, uti
  reads the lists that your system and VS Code keep. It stores no copy of them.

## Where it is, and how to delete it

| System | Clipboard history |
| --- | --- |
| Linux | `~/.local/share/uti/clipboard.json`, which only your user can read |
| Windows, portable zip | the `data` folder beside `uti.exe` |
| Windows, winget and Scoop | `%APPDATA%\uti` |
| Windows, Microsoft Store | the folder that Settings > Open Config Folder opens |

**Delete** removes an entry from the history. A history file that uti cannot read is kept beside it as
`clipboard.json.broken` (`.broken-2` and so on), until you delete that. Uninstalling the version from the
Microsoft Store deletes all of these files; [the README](README.md) says what stays elsewhere.

## Questions and changes

Ask in an [issue](https://github.com/noppomario/uti/issues), which everyone can read.
The [history of this file](https://github.com/noppomario/uti/commits/main/PRIVACY.md) shows every change.
