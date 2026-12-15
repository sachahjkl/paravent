# The Run dialog

Code: `crates/shell/src/dialogs/run.rs`, `dialogs/run/completion.rs`; opened and closed from
`dialogs/mod.rs` (`run_open_on`, `run_close`, `run_toggle_on`).

## Purpose

Windows 7's Run (Super+R): a small window to type a program, a folder, a file or an address,
with the history and suggestions under the field.

## Design

- **A normal window** (`open_window`, toplevel, title "Run"), as the Control Panel: the
  compositor draws its frame, moves it by its title bar, resizes it from its edges and gives it
  a taskbar button. Its minimum size goes to the compositor with the window (`min_size`).
- **Float in Tiling.** Run has no parent. Opening it must not split the active tile.
- **Select the first result on typing.** A list that opens under a stationary
  pointer must not select that row. Only pointer motion or explicit navigation
  changes the selection. Discard old results as soon as the query changes.
  An exact command outranks longer history entries. Complete inline only
  from the first row so Enter cannot run a different suggested command.
- **The page fills the window.** A wider window widens the field. A taller one leaves the room
  between the field and the buttons, which stay at the bottom.
- **One window at most.** The shared signal `RUN_ON` says whether it is asked for ("" closed).
  The UI thread of `dialogs::install` opens the window when it is asked for and closes it when
  it is not. Closing it from its frame sets the signal back to "".
- **The history and the suggestions are popups** (`popup()`, `PopupKind::List`) hung under the
  field and as wide as it. They can leave the window, and the compositor flips them over the
  field at the bottom of the screen. A `List` popup takes no grab, so the field keeps the
  keyboard while one is open. The dialog closes them itself (`State::close_lists`): on a press
  anywhere in the window, on Escape, and when the field loses the keyboard.
- **The compositor places the window.** It keeps the last place of a shell window per title
  (`window-manager.ts`): Run opens again where the user left it.

## Subtleties

- **The screen in `run openOn <screen>` is not used any more.** A new window opens on the
  screen of the pointer, which is the screen the user is on.
- **Up and Down follow the list's order from the top.** The shell does not know whether the
  compositor flipped the popup over the field.

## Refused

- **A layer over the whole screen with a frame of its own** (before): the compositor could not
  move or resize it, a drag on its caption stayed inside its own screen, and it had no taskbar
  button. Its place was kept in `run-dialog.json`, which is no longer read.
- **The lists inside the window:** a short window would cut them.
- **`PopupKind::Menu` for the lists:** its grab moves the keyboard to the popup. On sway the
  popup never got the keyboard, so typing stopped as soon as the suggestions showed.
