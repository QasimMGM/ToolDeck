# ToolDeck

A set of tools for files and the system on Windows, in one program with one interface. Arabic and English.

**Version 0.2.1** contains the file manager. The other tools are shown in the program as "Soon".

## File manager

- Tabs, and two panes side by side inside a tab
- Details with folder sizes, icons and thumbnails; sorting, grouping, hidden files, and one search box
- Search in the open folder, below it, or inside the files (text, Word, Excel, PowerPoint, PDF); from This PC in all drives
- The names on the fixed drives are kept in an index that follows the NTFS change journal, without administrator rights and without a service
- Favourite folders, sending files to them, and folder colours (also in File Explorer when wanted)
- Own copy engine: queue, progress, pause, cancel, name conflicts, errors, undo and redo
- Copy, cut, paste and drag work with File Explorer in both directions
- Preview panel and quick look (Space) for pictures, PDF, Office files (through the installed Office), video, sound, text and fonts
- Every shortcut can be changed, and works with any keyboard language
- Light and dark, in four colours

## Build

Every push builds on GitHub Actions. Open the newest run and download **ToolDeck-Windows**:

- `ToolDeck_0.2.0_x64-setup.exe` installs to `C:\Program Files\QasimMGM\ToolDeck`
- `ToolDeck-portable.exe` runs without installing

Requires Windows 10 or 11 with the WebView2 runtime (already part of Windows 11).

## Layout

- `ui` the interface
- `src-tauri/src` the window and the parts that talk to Windows
- `src-tauri/core` the file engine, with its tests

## Open source parts

Tauri, windows-rs, trash-rs, encoding_rs, memchr, zip, png (MIT / Apache 2.0), PDF.js (Apache 2.0), IBM Plex Sans Arabic (OFL 1.1).

Several Windows details were learned from the source of [Octopolis](https://github.com/giran03/Octopolis) (MIT, © 2026 GuillanP).
