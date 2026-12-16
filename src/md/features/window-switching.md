# Window switching

Alt+Tab and Alt+Shift+Tab use one focus history across workspaces by default.
Filter that history to the current workspace when the user selects that scope.
Keep this choice independent of the Desktop and Tiling layouts.
Snap assist, Flip 3D and other local commands keep their workspace scope.

The switcher keeps the same list while the user navigates it. A thumbnail
identifies its workspace without revealing that workspace on the desktop.
Reserve space for that number. Keep the beginning of a long title visible
so the file name is readable even when the application name does not fit.
The panel renders one page of this list to stay within the texture budget.
Cancel leaves the active workspace and window placement alone. Accept goes
to the window's workspace and restores the window if it is minimized.
The switcher must not use a command that carries a window to another workspace.

Each screen can show a different workspace. Selecting a window on another
visible workspace transfers focus to its screen. A hidden workspace can
return on the screen that requested it. The shell reports the requesting
screen explicitly because a bar click need not change keyboard focus.
Send the screen assignments with the focused workspace and occupancy in
one layout report. An empty screen can change workspaces without a change
to the window list.
