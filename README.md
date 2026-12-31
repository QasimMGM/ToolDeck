# ToolDeck

A set of tools for files and the system on Windows, in one program with one interface. Arabic and English.

**Version 0.3.1** contains the file manager and archives. The other tools are shown in the program as "Soon".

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

## Archives

- Unpacks ZIP, 7z, RAR, TAR, GZ, BZ2, XZ and ZST, with passwords and split volumes (RAR, 7z)
- Makes ZIP and 7z, with AES-256 passwords; in 7z the names are hidden too
- The preview panel shows what is inside, without unpacking
- Unpacks here or in a place you choose, each as it is or in a folder with the name of the archive
- Nothing is written outside the chosen folder, links are left out, and files from the internet stay marked as such

### Self-extracting files

An `.exe` that unpacks itself on any 64-bit Windows 10 or 11, without ToolDeck. The program in front is our own (`src-tauri/sfx`). It can

- unpack to a fixed place, with `%Desktop%`, `%Documents%`, `%ProgramFiles%`, `%LocalAppData%`, `%HERE%` (its own folder) and other variables, or to a temporary folder that is deleted after
- run a file from inside the archive before unpacking the rest, and another one after. They find the destination in the variable `SFX_TARGET`, and the file itself in `SFX_FILE`
- show a title, a text and a logo, or hide its windows; Windows' own questions always stay
- replace, skip or ask about files that exist, ask for administrator rights, and put a shortcut on the desktop

With the variable `SFX_QUIET` set, a file with hidden windows shows no error messages either; its exit code is 0 (done), 1 (stopped) or 2 (failed).

## Build

Every push builds on GitHub Actions. Open the newest run and download **ToolDeck-Windows**:

- `ToolDeck_0.3.1_x64-setup.exe` installs to `C:\Program Files\QasimMGM\ToolDeck`
- `ToolDeck-portable.exe` runs without installing

Requires Windows 10 or 11 with the WebView2 runtime (already part of Windows 11).

## Layout

- `ui` the interface
- `src-tauri/src` the window and the parts that talk to Windows
- `src-tauri/core` the file engine, with its tests

## Open source parts

Tauri, windows-rs, trash-rs, encoding_rs, memchr, zip, png, sevenz-rust2, lzma-rust2, tar, flate2, bzip2, zstd, unrar_sys (MIT / Apache 2.0 / BSD), PDF.js (Apache 2.0), IBM Plex Sans Arabic (OFL 1.1).

RAR archives are read with the UnRAR source code, © Alexander Roshal, under its own licence:

> UnRAR source code may be used in any software to handle RAR archives without limitations free of charge, but cannot be used to develop RAR (WinRAR) compatible archiver and to re-create RAR compression algorithm, which is proprietary. Distribution of modified UnRAR source code in separate form or as a part of other software is permitted, provided that full text of this paragraph, starting from "UnRAR source code" words, is included in license, or in documentation if license is not available, and in source code comments of resulting package.

Several Windows details were learned from the source of [Octopolis](https://github.com/giran03/Octopolis) (MIT, © 2026 GuillanP).
