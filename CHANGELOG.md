# Changelog

## 0.8.0
Windows and Mac fill in much of what only Linux had. Built and tested on GitHub's machines; still to be tried by hand.
- Mac: files open; Delete uses the real Trash with undo; drives, eject and cloud folders; Terminal; one window.
- Windows: undo and restore from the Recycle Bin; eject; connect to shared folders; Windows' "Open with"; cloud folders.
- Windows and Mac: copy, paste and drag files to and from Explorer and Finder; Chinese, Japanese and Korean names.
- Everywhere: 7z, .tar.xz, .tar.zst and .tar.bz2 open without extra tools, as do PDF previews and checksums.

## 0.7.2
- Linux: .rpm (Fedora, openSUSE) and Arch packages.
- A welcome on first start: hello in your system's language, your name and what you do, a suggested look, then a
  five-stop tour. Skip is on every screen. People who already use Ri Files do not see it; Settings can show it again.
- Settings has "Check for updates".
- The GitHub link in About opens now.
- Mac: a .dmg download (experimental, never tried on a real Mac).

## 0.7.1
- Windows: a setup installer, and the Ri Files icon inside the .exe.

## 0.7.0
- New Ri Files icon.
- Folder emblems no longer show as empty boxes.
- The Frost and Edge bending sliders now make a visible difference on any background.
- "Open terminal here" also in the More menu and when right-clicking a file.
- Menus show a real tick for the option that is on.
- Search reads folders on several threads: 1,000,000 files in 0.08 s (was 0.35 s), a whole drive in 0.3 s instead of 1.9 s with a warm cache. It now skips /proc, /sys and /dev.
- Trashing many files uses several threads (20,000 in 0.15 s, was 0.27 s).
- About 10 MB less memory in big folders, with no loss of speed.
- Folder tree in the sidebar; a folder is read only when opened; folders take colours.
- The system disk is listed once in the sidebar, under its own name.
- Disk images attached as loop devices now show up within a few seconds (it took up to 30).

## Unreleased

## 0.6.0

- **Colour mixes**: seven ready-made backgrounds or your own two colours, any accent colour, and an optional slow fade
  from one colour to the next. Changing mix or theme now cross-fades.
- **Opacity** sliders for the window and for the panels.
- **Liquid glass** (off by default): panels, dialogs and Quick Look frost and bend what is behind them, with a lit rim.
  The optics are ported to OpenGL from `liquid-rust` by al1h3n (see THIRD-PARTY.md).

- **Faster big folders.** The first folder is read while the window opens, names are sorted once from precomputed keys
  on several threads, and spare memory is handed back after listing.
- **Faster still.** A big folder's names are read straight from the kernel and shown sorted, with sizes and dates filled in
  a moment later.
- **Fixed:** compressing a folder with a link back to itself never ended, and a dead link made it fail; two open windows
  overwrote each other's settings; a failed permanent delete from the Trash said nothing.
- **Fixed, could lose files:** "Overwrite" could delete the source (when it sat inside the item being replaced, or was
  reached through a link); undo after merging folders or "Extract to" an existing folder trashed or moved files that were
  already there; extracting overwrote existing files; a failed batch rename could overwrite an item or leave hidden
  `.ri-rename-*` files behind; undoing a move could overwrite a newer file of the same name.
- **Fixed:** a name containing `/` in Rename moved the file elsewhere; crashes on `%` followed by a non-ASCII letter in
  trash or recent-file records, and on absurd spreadsheet columns in the preview; an unreadable settings file is now kept
  as `config.json.bad`.
- **Windows build (experimental, builds but not yet tested on a real machine).** The Unix-only code (libc, Wayland drag-out, D-Bus, `/proc`, `gio`, `udisksctl`, `lsblk`,
  desktop entries) now sits behind `cfg(unix)` / `cfg(windows)` with a Windows counterpart written against `windows-sys`: logical drives
  (`GetLogicalDrives`), Recycle Bin (`SHFileOperationW`, `SHEmptyRecycleBinW`), open (`ShellExecuteW`), local time and free space (Win32 time and disk APIs),
  hidden-file attribute, and single-instance through a per-user named pipe. `libc`, `wayland-*` and `zbus` are now Unix-only dependencies.
  Not implemented on Windows yet: listing/restoring from the Recycle Bin (so undo of a delete), dragging files out to other apps, the system files
  clipboard, "Open with" application lists, default-app changes, mounting/ejecting, MTP/network/rclone mounts, permission editing, other programs asking
  to "show in folder", and hiding the console window of helper programs (`ffmpeg`, `7z`). Many path displays still assume `/` separators.
  **Nothing Windows-side has been built or run**: the only check is the new `windows` CI job. Linux behaviour is unchanged; its tests and self-test pass.

## 0.5.0

- **New look**: warm-black default theme with an amber glow behind the window; Settings → "Theme and color" with Light / Dark / System tiles and seven named
  accents; a Favorites grid of coloured icons in the sidebar; a quick-action row (Cut, Copy, Rename, Delete) at the top of the item context menu.
  The design is original work inspired by modern Windows file managers; no code or assets were taken from other projects.
- **Right-to-left names are fitted properly**: a name too wide for its row loses the *end* ("…" at the far left), never its first words; wrapped names in the
  grid break in reading order; a repeated extension (`x.pdf.pdf`) is hidden too.

- **Opening a file or image no longer pops up a Ri Files window.** Programs such as Gwenview ask the file manager's D-Bus service for a folder's sort
  order; the system started Ri Files to answer and a window opened. The service now starts in a windowless `--daemon` mode that answers, exits after
  ~10 idle seconds, and only opens a window (with the file selected, via `--select=`) for a real "Show in folder" request.

- **One font family for every script**: IBM Plex Sans (Medium, SemiBold for emphasis) is bundled for Latin, Cyrillic, Greek, Hebrew, Arabic, Thai and
  Devanagari, so mixed-script names share one weight and size; other scripts load a regular-weight system font on demand (variable fonts whose
  default is Thin, such as Noto Sans Hebrew, are no longer picked). Bricolage Grotesque is gone.
- **Text direction follows the first letter, like KDE**: a name that starts with Hebrew or Arabic flows right to left from the right edge (its extension, when shown, ends up at the far left); names that start with Latin letters stay left to right. A dot inside a name no longer counts as an extension (Type column, badges, hiding).
- **Hebrew/Arabic names hide their extension** by default (View menu or Settings turns it back on); a dot inside a name is not mistaken for an extension.
- **Details columns** (Date modified, Type, Size) can be switched on and off from the View menu and Settings.

- **Fixed constant redrawing while idle.** A drag-and-drop thread woke the UI after every Wayland read, so the window redrew ~60 times a second
  doing nothing (~15% of a core). Idle CPU is now ~0.3%.
- **Keyboard selection** no longer jumps: the cursor stays on the same *file* after a reload or a re-sort, and the arrow keys continue from the selected
  file instead of the top of the folder.
- **"Show in folder"** from other programs reuses the tab that already shows the folder, selects the file and scrolls to it; locations are parsed
  robustly (`file://host/…`, plain paths, percent-escapes, non-UTF-8 names) and several folders at once are supported.
- **Document previews**: Word/Writer files as pages, PowerPoint/Impress as slide cards, Excel/Calc as a grid, in the preview pane and in Quick Look.
- **Photos view** (`Ctrl+5`): uncropped pictures grouped under month headings.
- **Right-to-left text**: Unicode bidi ordering for names everywhere (egui shapes each Hebrew/Arabic run itself, so runs are handed over in reading order; an earlier approach that reversed them a second time printed letters backwards), and a bidi-aware editor for rename, new folder, filter, search and
  batch-rename fields.
- **Settings → Layout**: show/hide toolbar buttons and sidebar sections.
- **Faster Trash**: a native freedesktop-trash path (20,000 files in ~0.65 s instead of ~4.2 s through `gio`); `gio` remains the fallback.
- Light, frosted theme by default; slimmer toolbar (one View menu, undo/redo only when available); File-system row and collapsible Tags in the sidebar.
- Coloured file badges for DOCX, XLSX, PPTX, PDF, ZIP/TAR, Markdown and text files.
- Status bar shows the distro, desktop and session; `install.sh` works on any distro and installs the newest build.
- Fixed a crash when opening Properties with nothing selected.

## 0.1.0

First working version.
