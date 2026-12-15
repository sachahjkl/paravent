# Sticky notes

Code: `crates/shell/src/desktop/notes.rs`, drawn by each screen's desktop layer
(`desktop/mod.rs`); the note's menu goes through the desktop's menu layer (`desktop/icons.rs`,
`MenuAt::note`).

## Purpose

Windows 7's Sticky Notes on the desktop: paper sheets the user types on, which stay where they
were put, on the screen they were put on, through a restart of the shell or of the session.

## Design

- **A note is a text file** in `~/Notes`: its text and nothing else, so any editor, search or
  backup reads it. The file name is the note's id, made from the local time of its creation:
  `2026-12-01 17.45.12.txt`, then ` (2)`, ` (3)` on a clash. The folder is made with the first
  note.
- **Where the notes are is a second file**, `$XDG_STATE_HOME/paravent/notes-layout`, plain
  text: one line per note, its fields split by tabs (file name, screen, x, y, width, height,
  colour name). The order of the lines is the z-order, the last on top. A connector name or a
  note file name never holds a tab, and a file name with one is not a note.
- **The two files meet when they are read.** A line whose file is gone is dropped. A file with
  no line is a note in a cascade at the top left of the main screen, in yellow. A malformed line
  is dropped, the others are kept.
- **One store for every screen** (`Store`, a root of its own): the list of notes, in z-order
  (the last is on top). Every read and write runs on a worker (`off_thread_in`). Each desktop
  layer shows the notes whose home screen is its own.
- **`~/Notes` is watched** (inotify, `background::watch_folder`). Each change reads the folder
  again on a worker: a file changed by another program changes its note, a new `.txt` file is a
  new note, a file removed removes its note. Hidden files, names that do not end in `.txt` and
  editor temporaries (`#name#`, `name~`) are not notes.
- **The home screen** of a note is its saved screen when that screen is connected, else the
  main screen (`primary_output_name`). A note of an unplugged monitor or a renamed connector
  shows on the main screen and keeps its saved screen until the user moves it. It is shown inside
  the screen it is on, without a change to what is saved.
- **Typed text lives in the store, not in the view** (`Store::drafts`). Each change of the text
  goes into the drafts at once; a writing folds the drafts into the notes first. The writing comes
  600 ms after the last change, on a timer of the store's own, or at once when the editor loses
  the keyboard, on Escape, and with any other change of the notes (move, size, colour, order,
  removal, new note). A writing writes the file of each note whose text is not what the store
  last wrote or read (`known`), and the layout file when the layout changed.
- **A note moves and resizes as a window does.** The band (the top strip, but its + and ×)
  moves it. Each edge (a strip of 6 px inside it) and each corner (a square of 12 px) resizes
  it, with the resize cursor of its direction (`NsResize`, `EwResize`, `NwseResize`,
  `NeswResize`). A drag of the left or the top edge moves that edge; the opposite edge stays.
  The note keeps 140 × 100 at least and stays inside its screen while it is resized
  (`resized`). The place and the size go to the layout file at the release.
- **The editor's box is all of the sheet under the band, inside the resize strips**
  (`text_area`); the margin round the text is its padding, and the corner's grip lets presses
  through. A press anywhere there places the caret or starts a selection. Before, a press in the
  margin landed on the sheet, which took the keyboard from the editor while a drag from there
  still selected text: what was typed next went nowhere.
- **A drag takes a note to another screen.** While the band is dragged, the note follows the
  pointer, kept inside the box round all the screens, not inside its own. On release it goes to
  the screen that holds the most of it (if none holds any, the nearest), its place turned into
  that screen's coordinates through the outputs' logical positions, then kept inside that screen.
  The menu's "Move to screen" does the same at once, at the same place on the other screen.
- **The menu of a note** opens in the desktop's menu layer (`features/desktop-menu.md`), as the
  desktop's own menu: Cut,
  Copy, Paste, Select all, the six colours of Windows 7 (Blue, Green, Pink, Purple, White,
  Yellow; Yellow for a new note and for a note saved without one), "Move to screen", "New note",
  "Delete note". The store keeps a handle per note to reach its editor (`EditorRef` and the
  owner of its view): the menu's layer is another window, and an edit must run in the editor's
  window.
- **Delete** removes an empty note at once. For a note with text it asks first ("Are you sure
  you want to delete this note?", Yes / No) on the note itself, as Windows 7 does. The file of a
  note with text goes to the Recycle Bin (`files::trash_paths`, `gio trash`); the file of an
  empty note is removed. Its line leaves the layout.
- **A press on a note brings it to the front**: it moves to the end of the list, which is saved.
- **Ctrl+N** in a note makes a new note beside it.

## Subtleties

- **A drag cannot hand the note to the other screen's layer while it goes on.** The pointer stays
  with the layer it was pressed on (the implicit grab), and a note that changed layer would lose
  its drag. So past the edge of its screen a dragged note is cut off until release.
- **The editor is `text_editor`, not `text_area`.** `text_area` keeps its selection to itself,
  so a menu could not cut or copy. `text_editor` gives the selection and edits as steps of undo
  through `EditorRef`.
- **The desktop clipboard** (`clipboard()`, wlr data control) gives the text to paste. Its first
  use waits for a Wayland round trip, so the store starts it on a worker. Until it is there, or
  when the compositor has no data control, Paste is greyed out, and Cut and Copy use the
  window's clipboard.
- **Nothing is written before the files were read** (`loaded`): a writing asked for earlier
  waits (`changed_early`), and the notes made meanwhile come after those read.
- **A folder that cannot be read is not an empty folder.** If `~/Notes` exists and cannot be
  listed, the store stays not loaded and writes nothing: dropping every line would lose every
  place. The next change of the folder reads it again.
- **The shell's own writings are not changes from outside.** The store keeps the text it last
  wrote or read per file (`known`). A file that reads as that text changed nothing. A reading of
  the folder is only trusted for a note that had no writing in flight when the reading started
  and none asked for since (`pending`, `asked`): such a reading can hold the text from before
  the shell's own writing.
- **The editor wins only while it holds unsaved typing** (`keeps_own_text`): the note has the
  keyboard and a draft that differs from the text the shell last wrote. Then a file changed
  outside does not change the note; the store takes the file's text as `known`, so the next
  writing replaces it with the editor's text. Otherwise the file wins: the note takes its text,
  and a draft of it is dropped, since it would write the older text back.
- **Only the desktop of the screen that shows the edited note asks for the keyboard**
  (`editing_on`). Each screen has its own desktop layer; when all of them asked for the
  exclusive keyboard while a note was edited, the compositor gave it to one of them, which could
  be another screen's, and the typing was lost. An icon's rename holds the keyboard on its own
  desktop only, in the same way.
- **Losing the keyboard ends the typing.** The editor's blur clears `editing` and writes the
  draft; a press on the empty desktop or an icon also clears it, as the note can be on another
  screen's layer, which that press does not blur. Before, `editing` stayed set after a click on
  the wallpaper, and every change from outside was written back over at once.
- **A draft that equals what was written is no draft** (`forget_saved_drafts`): it would later
  take the place of a newer text from outside.
- **A note changed outside reaches its editor** through its handle (`EditorRef`): the view keeps
  its own text, so a new text in the store alone would not show. The editor's change event from
  that push is no typing (`pushing`): it makes no draft.
- **A deleted note's file does not come back.** `gio trash` runs later, as a process: until a
  reading no longer finds the file, the store ignores it (`trashing`).
- **A writing that comes after a newer one of the same file is dropped** (`WRITTEN`, per file):
  writings run on workers, in any order. The removal of a file takes its number in the same count,
  so a writing of the note asked before its removal cannot make the file again, and a file
  restored from the Recycle Bin is written again as any note. Each file is written whole: a
  hidden partial file (`.name.partial`), synced, then renamed over it.
- **The old `notes.json` is converted once**, when it exists and the layout does not: one file
  per note (its name from its id when the id is a hex count of nanoseconds since 1970, the shell's
  former ids, else from the time now), then the layout. `notes.json` is removed only when all of
  them were written.
- **No writing at exit.** The shell has no exit hook, and the compositor ends it with a signal.
  At most the last 600 ms of typing in a note that still has the keyboard can be lost.

## Refused

- **The save timer in the note's view:** a timer is cancelled with the owner it was set in, so
  the text typed in the last moment before the view went (a move to another screen, a screen
  unplugged, a rebuilt layer) was lost.
- **Writing at each key:** a whole file per key, for nothing the user sees.
- **Rich text:** `text_editor` styles text through decorations that are not kept with the text;
  the notes stay plain text.
- **One JSON file for everything** (`notes.json`, before): the text was out of reach of every
  other program, and a single broken file lost every note.
- **The layout in the note file** (a header line): the file is then no longer only the user's
  text, and an editor that saves it changes the place of the note.
- **Polling `~/Notes`:** inotify tells each change, without a timer.
