# The menus of files and folders on the desktop

Code: `crates/shell/src/desktop/icons.rs` (`Desk::item_lines`, `Desk::desktop_lines`),
`desktop/file_types.rs` (types and the programs that open them), `desktop/file_actions.rs`
(clipboard, shortcuts, Send to), `desktop/properties.rs` and `desktop/open_with.rs` (the two
windows). The menu's layer and placement: [desktop-menu.md](desktop-menu.md).

## Purpose

The transfer list belongs to the session. Track desktop copies, moves,
archives and downloads started here, not another application's private queue.
Keep at most 32 finished operations and never evict a running one. A disabled
history stops tracking and forgets finished rows without cancelling file work.
Download to a private temporary file in Downloads. Publish only a complete
file and refuse to replace any existing name, including a symbolic link.

The right-click menu of a file or a folder on the desktop is Windows 7's, so that a user of that
system finds every command where it was:

- a file: **Open** (bold: what a double click does), Open with ▸, Send to ▸, Cut, Copy, Create
  shortcut, Delete, Rename, Properties;
- a folder: the same without Open with;
- several icons: each command acts on all of them; Open with lists only the programs that open
  every one; Rename is off;
- the empty desktop: Paste and Paste shortcut after Refresh, on only when the clipboard holds
  files;
- the keys: Ctrl+X, Ctrl+C and Ctrl+V on the desktop cut, copy and paste (the pasted icons take
  the first free cells).

No text the user sees names the system the look comes from.

## Design

- **The type of each file is known before the menu opens.** The folder's reading (a worker,
  `files::scan`) guesses each file's MIME type with the shared-mime-info database (`xdg-mime`
  crate: the name's globs, then the content's magic) and keeps the type, its parents and their
  aliases (`FileType::types`) and its description. The menu then needs no disk: it opens at once,
  with its submenus full.
- **"Can open" is matched on the UI thread from memory**: a program opens a file when its
  `MimeType=` (AntiWebUI's `Application::mime_types`) names one of the file's `types`, or a
  `type/*` over it, or `mimeapps.list` adds it there; a `[Removed Associations]` entry takes it
  out. The default program goes first: the first installed one of `[Default Applications]` for
  the most exact type that has one.
- **`mimeapps.list` is watched, never polled.** A worker reads the files of the spec's search
  path (`$XDG_CONFIG_HOME`, `$XDG_CONFIG_DIRS`, `$XDG_DATA_HOME/applications`,
  `$XDG_DATA_DIRS/applications`) and reads them again when inotify sees one change. A choice
  made by `xdg-mime default` (the Open with window, the Control Panel's Default Programs) or by
  another program shows in the next menu.
- **Open runs `gio open`**, which takes the same default. **Open with a program** runs the
  program's own `Exec=` with the files (`Application::open_files_in`, in its own scope as every
  program the shell starts).
- **The Open with window** ("Choose default program…" and the Properties' Change…) lists the
  programs that open the type, then the others, with "Always use the selected program to open
  this kind of file" ticked. OK opens the files with the program, and when the box is ticked
  makes it the default of the files' types (`xdg-mime default`, on a worker).
- **Cut and Copy put the files on the clipboard of the whole desktop** (`wlr_data_control`, so
  it works with no window focused) in three types: `x-special/gnome-copied-files` (`copy` or
  `cut`, then the URLs: GTK and Qt file managers paste it and know a cut),
  `text/uri-list`, and the paths as text.
- **Paste reads `x-special/gnome-copied-files`, else `text/uri-list`** (a copy), on a worker. A
  copy into the folder the file is in, or onto a name taken, becomes "name - Copy.ext", then
  "name - Copy (2).ext". A cut moves the files (a rename, or a copy then a delete across disks),
  a name taken becomes "name (2).ext", and the clipboard is emptied. The pasted icons go where
  the menu was opened.
- **A shortcut is a symbolic link**, named "name - Shortcut.ext" (the extension kept, so that the
  link opens as its target does). The desktop shows the shortcut arrow on any link; its menu
  adds Open file location (the target's folder).
- **Send to** has Compressed (zipped) folder when `zip` is on `PATH` (looked up once on a
  worker), and Documents (`XDG_DOCUMENTS_DIR`), which copies.
- **Properties is a window per opening** (`open_window`): the icon, the name, the type and its
  description, the program it opens with and Change…, the folder, the size and the size on disk,
  and the three dates. A worker reads them before the window opens; a folder's size and count
  are summed by a second worker and show when ready.

## Subtleties

- **An empty file has no content to sniff**: the database would call it
  `application/x-zerosize`. The guess gets the name and the first bytes, not the metadata, so an
  empty `New Text Document.txt` is `text/plain` by its name.
- **The `xdg-mime` crate's `get_parents` answers only for aliases**: the shell reads the
  `subclasses` and `aliases` files of each `mime` folder itself, and adds `text/plain` over
  every `text/*` as the spec says. `application/octet-stream` is not added over every type: a hex
  editor would then open everything.
- **Desktop shortcuts (`.desktop` files) have no Open with**: their program is what they open.

## Refused

- **`xdg-mime query filetype` per file**: a shell script and a process for each file of the
  folder, and it gives no parents.
- **Reading the defaults when the menu opens** (`xdg-mime query default` on a worker): the menu
  would open before its Open with list, and change under the pointer.
- **"Desktop (create shortcut)" in Send to**: on the desktop it is Create shortcut again.
- **"Open in new window" for a folder**: the file manager opens a new window for Open already.
