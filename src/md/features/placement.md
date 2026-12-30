# Window placement

Session restoration is explicit. Save application IDs, relative work-area
rectangles and tab membership on request. Do not retain titles, document
paths or command lines. Launch only installed desktop entries. A new
compositor accepts the saved layout once. A shell restart or compositor
reload must never launch a second copy. Match new windows in arrival order
within each app for at most 60 seconds. Leave existing windows alone.

Pin a live preview per taskbar output. Capture only the selected toplevel
and stop while covered. Identify the source by its foreign toplevel ID.
Controls act on the original window, not whichever task is focused. Moving
the preview between corners must not move or resize its source.

Each output displays one of ten global [workspaces](tiling.md). Membership
belongs to a window, not its minimized state. Move a whole tab group together.
Each taskbar lists its output's windows. Selecting a task visits its workspace.
Disabling workspaces returns all windows to workspace 1 and keeps minimized
windows minimized. The overview
uses explicit window lists so it can draw hidden desktops without activating them.

Flip 3D shares the window switcher's recent list, selection and input grab.
Super release accepts the front window. Alt release remains specific to the
grid. The wheel rotates the stack. Accumulate partial wheel and touchpad
steps within a grab. Hover highlights a plane without moving the target
under the pointer. A left click accepts that plane. A miss cancels.
Right-click pins a menu to the picked window, even while the stack moves.
Keep the grab when Super is released so the user can choose at leisure.
The compositor sends the row bounds and action icons to the shell. The
title overlay draws the themed popup. Keep the icon column and label weight
fixed so moving the highlight never shifts text. Check the captured window again before acting.
Close only that window, as for Alt+F4.
The target index changes immediately. Animate a continuous position toward
it, without wrapping at the ends of the list or queuing wheel events.
Six previews rest in the stack. During a step one extra plane fades in at
the back as the front one flies past. Reuse its texture on short lists.
Give focus back before the exit animation. A new grab interrupts that exit.
Pick with the same camera and
transforms, excluding the transparent texture margin. Keep the title on
the shell overlay, outside the perspective transform.
Output notifications can arrive during the grab. Cancel only if the
selected screen disappears. Recompute the overlay on a mode change.

Dragging a file over a running task button raises a window after a dwell.
Never use the click action: it can minimise a focused window or start a
program. Keep file delivery with the destination window.

After a half-screen snap, optionally offer the opposite half through the
window switcher. Skip an occupied half. Never accept on modifier release.
Only a click or an explicit keyboard choice moves the second window.

Column widths are relative weights, not pixel counts. Keep five weights so
turning the bottom edge off does not discard the layout. Use the same rounded
edges for hit testing, preview and placement on each display.

The thumbnail menu selects a window by its foreign toplevel identifier. Titles
can coincide. Store opacity and the topmost flag on the window, not the app.
Topmost windows keep their relative stack order below highlights and fullscreen.
Disabling the controls clears both overrides, including those on hidden tabs.

The pointer chooses a screen. Split its work area, not the physical pixels.
Round boundaries once so adjacent cells meet even at odd widths. A corner wins
over an edge. A tab drop wins over both. Commit the rectangle shown in the preview.

The drag owns the shake detector. Count sustained horizontal reversals and fire
once on release so cancelling a drag cannot hide unrelated windows. Reuse the
Super+Home restore set. Leave the gesture off until the user enables it.

Use the compositor setting replay for placement. Rebind disabled monitor
shortcuts to VoidSymbol so other applications can use the original keys.

`PARAVENT_VIRTUAL_OUTPUTS` assigns window rules to named native ShojiWM
headless outputs. An output with valid rules keeps its own mode and scale.
ShojiWM places it outside the desktop layout. Exclude it from display
profiles, projection, desktop workspace assignments and the taskbar.
Headless outputs without a policy behave like other desktop outputs.

Use the full logical rectangle of the first matching available output in
output name order. Match the app ID, optional title and optional fullscreen
state. Reevaluate when any of these properties or a matching output changes.
Keep the desktop rectangle and workspace so each window can return when
its output disappears. Keep dialogs, tab groups and other windows in place.
Invalid JSON supplies no policy. Skip invalid entries and rules so a mistake
cannot change how an unrelated output works.
