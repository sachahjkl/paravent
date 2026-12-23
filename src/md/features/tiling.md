# Desktop and Tiling

The mode sets the placement policy for the session. A workspace selects a
set of windows. Changing either must preserve the other. The window manager
owns both. The shell displays the accepted state and sends requests.

## Switch without losing a layout

One notification area button shows overlapping windows for Desktop and a
split rectangle for Tiling. Its menu selects Desktop or Tiling, lists the
workspaces and opens layout and motion settings. Mark the current mode.
Show the output's active workspace and its occupied hidden workspaces beside
the split icon.
Underline the full width of the active cell, including both digits of 10.
Keep the menu available when every workspace is empty.

Desktop starts with the existing floating policy, snap targets and large
pointer grips. On entry to Tiling, keep each window's last floating bounds
relative to its output work area. Keep maximized and snapped states too.
On return, restore those bounds, clamped to the available work area. Give
windows first opened in Tiling the usual Desktop placement on return.
Clients can request maximization before the first buffer arrives. Only
save restore bounds after initial placement. The unmapped rectangle can
be empty and leave the client with a single pixel on return to Desktop.
Never write a tile rectangle into the floating placement history.

Keep the inactive tree while Desktop is active. Remove closed windows.
Reconcile moves between workspaces and insert new windows on re-entry.
Keep focus, minimized state, fullscreen and tab membership across switches.
Do not relaunch applications. A reload restores both layouts from the
manager snapshot. Persist the chosen mode separately from live window IDs.

The split tree keeps a slot for each container. Minimized containers and
floating exceptions leave their slots empty. Solve the visible tree with
the current size constraints, then apply its rectangles to all tabs in
each container. Keep Desktop bounds separate from these rectangles.

Only a movable divider gets a resize cursor. Derive the active sides from
the fitted tree, not the gap size or the number of open programs. A lone
tile has no divider, even if other tabs or minimized windows exist.
At each split, replace the two facing sides and inherit the outer sides.
If both children are at their minimum, that divider cannot move.
Use the same sides for pointer hits and cursors in every frame style.

## Workspaces and splits

Switching between unchanged workspaces only changes visibility and focus.
Keep the last solved layout while its windows, constraints and work area
stay the same. A change to the layout or the output must invalidate it.
With workspace motion disabled, leave stationary windows alone. Cancel
unfinished transitions before showing a window at its final position.

Keep one set of ten numbered workspaces. Each enabled output displays a
different workspace. Assign the lowest free numbers to outputs at startup,
starting with the primary output. Apply the same rules in Desktop when
workspaces are enabled. Returning from Tiling leaves them enabled.
Disabling workspaces merges their contents.

A number key acts on the output under the pointer. The tray and overview
name their own output. Selecting a visible workspace focuses its output
without changing either output's assignment. If an explicit selection
focuses an output away from the pointer, move the pointer to that output.
Leave the pointer in place when it is already on the selected output.
Selecting a hidden workspace displays it on the requested output, even if
its windows last used another output. Keep the last output of occupied
hidden workspaces for placement and tray indicators. Each taskbar lists the
windows on its output. Activating a task visits its workspace and focuses
its window.

An empty workspace on another screen is still in use. The overview and
the tray must skip it when offering a new workspace.

Each workspace has one split tree. A leaf holds a window or an
existing tab group. A branch holds a direction and child weights. Split
the focused leaf for a new window. Default to the longer axis. An explicit
direction applies to the next split once. Collapse single-child branches.
Resize siblings within their minimum sizes. If a split cannot fit, keep
the new window floating rather than clipping its controls.

Dialogs float over their parent. Keep Cliché floating because its shortcut
anchor is a regular toplevel. Use the Wayland parent and transient hints for
dialogs, and the Wayland app ID for Cliché. Run is a parentless shell
window. Match its shell ID and title together, as placement history does,
so the Control Panel and unrelated windows named Run can tile.
Do not group these windows into
tabs or let the floating shortcut put them in the tree.
A window the user floats moves to the front and remembers its slot.
Keep floating windows above tiles even when a tile takes focus. Focus
orders windows within a layer. Explicitly pinned windows stay above both.
Use that same order for tab drops. Desktop has no separate floating layer.
Clamp its saved floating bounds to the slot's current work area, including
after a move to another output or an unplug.
Fullscreen covers the tree without removing the leaf. Recompute affected
trees on layout changes, never during paint. On unplug, move the missing
output's workspace to the hidden set. Keep its tree and floating placement.
On the next visit, fit the tree and restore floating bounds on that output.
A reload keeps the visible assignments, last output and keyboard focus.

Start with four logical pixels between tiles and four around the work area.
Set the inner and outer gaps separately in Window Placement, from 0 to 64.
Zero on both restores edge-to-edge tiling. Reserve the outer gap once per
output and each inner gap once per split. Reduce gaps before making a
window float for lack of space. Fullscreen covers the gaps.

Dragging a shared border moves the split, not one client edge. Respect
both subtrees' minimum sizes. A title press focuses the window. Only a
drag beyond the normal movement threshold detaches it. Keep the pointer
over the title when restoring floating bounds. Reflow the remaining tiles
and remember the detached window's slot. Escape cancels the gesture and
restores the original tree and bounds. Super+Shift+Space returns the
floating window to its slot. Super+F toggles fullscreen in either state.

By default, use the i3 bar and frame in Tiling. Resolve explicit
[appearance choices](appearance.md) before measuring the client area.
Use Modus caption heights for i3 in Desktop. In Tiling, draw a compact
i3 title strip across the full width, including on floating windows.
Use one physical pixel above and below the title, none on its sides. Snap
the two rules to device pixels even at fractional scale. Start the client
frame below the strip. Its two-pixel sides and bottom never wrap the title.
Stop the lower title rule at the client edges. Keep it continuous between
tabs and across the full width when the client has no side frame.
Use no shadow or rounding. Tabs share one strip. Show [caption buttons](i3-buttons.md)
only in Desktop. Respect client decorations. Floating windows keep their
full pointer grips in both modes.

Keep the i3 frame palette independent of the placement mode. The user can set
the title background, rules, title text and client frame separately for each
state. The selected tab in an inactive container needs its own state so that
the user can predict which window will receive focus.

| State                          | Title   | Rules   | Text    | Client frame |
| ------------------------------ | ------- | ------- | ------- | ------------ |
| Focused                        | #285577 | #4c7899 | #ffffff | #285577      |
| Selected in inactive container | #5f676a | #333333 | #ffffff | #5f676a      |
| Inactive                       | #222222 | #333333 | #888888 | #222222      |
| Urgent                         | #900000 | #2f343a | #ffffff | #900000      |

## Keyboard

In Tiling, Super+1 through Super+9 select workspaces 1 to 9. Super+0
selects workspace 10. Keep the same numbering in the overview and tray.
Show the active workspace even when empty. For other workspaces, count
minimized windows and floating windows as occupied. Keep all ten destinations
available by keyboard, even when the current workspace is empty.
Add Shift to move the focused group without following it. A move across
outputs puts the group on the workspace already visible at the destination.
Desktop keeps the taskbar number bindings. Add Ctrl to the workspace keys
in Desktop, including Shift to send a window. Change bindings with the mode.

- Super+arrows focuses a neighbour. Shift moves the focused group.
- Super+H splits side by side. Super+B places the next window below.
  Keep Super+V for clipboard history.
- Super+Shift+Space toggles floating. Super+F toggles fullscreen.
- Super+R opens Run in both layouts. Super+Ctrl+R enters resize mode in
  Tiling. Arrows adjust the split. Enter accepts and
  Escape restores the original weights. Cancel on mode change or lock.

Keep Super+L for locking. Never intercept a shortcut in a locked session.

## Motion

Extend the existing Ease of Access page in
`crates/shell/src/control_panel/b/ease.rs`. Keep the system checkbox,
the single speed slider (0.25× to 3× in 0.25× steps) and its Reset link.
Add a Desktop / Tiling selector and the preset beside the slider. The
selector edits a profile without moving windows. Default to the active mode.
Expand Custom controls and the preview in place. The tray link opens this
section of the same page. Do not add a separate animation page, dialog,
tray slider or editor per mode.

Give each mode a separate profile. Desktop starts with its current timing.
Tiling starts with **Off**. Switching modes must never write the system
animation preference. If the system disables motion, both profiles resolve
to zero duration, including shell transitions. Apply focus and input routing
immediately, independent of the visual transition.

Offer named presets: **Off** (instant), **Quick** (short fade), **Classic**
(current Desktop transitions), **Glide** (slide and fade). Editing a preset
creates **Custom**. Keep the last custom settings when choosing a preset.
Use one speed multiplier for the whole profile. At 2×, halve each duration.
Keep the Desktop speed in the existing setting. Store the Tiling speed
with its profile. The shell sends both resolved profiles so the window
manager can change modes without waiting for a socket round trip.

For each event (open, close, minimize, restore, rearrange, workspace change),
edit the duration, starting opacity, scale, translation and transform origin.
The destination is the actual layout. For exits, reverse the visual states.
Offer a cubic Bézier editor with draggable handles, numeric values and a
preview on a sample window. Constrain both time coordinates to [0, 1].
Reject non-finite values. Reset one event or the whole profile.

Resolve the profile once per settings change. Share the result with shell,
decorations and window manager. If a transition is interrupted, start from
the current visible geometry. At zero duration, finish synchronously without
waiting for an animation callback.

## First acceptance case

Open two windows and a dialog on one workspace. Minimize a window on another.
Tile, split, move a group, unplug an output, then return to Desktop. Verify
focus, membership, visible bounds and the minimized window. Repeat after a
reload with motion off. No window can disappear or open twice.
