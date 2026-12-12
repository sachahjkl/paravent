# Window placement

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
