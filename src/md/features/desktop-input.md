# Desktop input

Resolve the D shortcuts at key press so a mode change applies immediately.
In Tiling, Super+D opens search and Super+Shift+D opens Start.
Desktop keeps Show Desktop and search. Super+M shows the desktop in both.

Alt+Tab must show the window that gets the keyboard. Floating is a placement
choice, not a request to stay above every tile. Only an explicit pin keeps
a window above the normal focus stack.

Tiling follows pointer entry by default. Click mode disables this behavior.
Use the compositor's hit target instead of searching rectangles. It accounts
for stacking, captions and shell layers. Do not refocus on a stationary
pointer after a keyboard switch or during a move or resize.

Apply relative wheel steps at the compositor. The shell can receive several
steps before it receives the first workspace update.

The panel owns the pointer while it is open. Popup grabs can leave the
anchor hovered, so its tooltip must not cover the panel. Keep tooltips
inside the panel available.
