# Workspace strip and bar status

The compositor owns ten global workspaces. In Tiling and in Desktop with
workspaces enabled, each output shows one workspace. The same workspace
cannot be visible on two outputs.
On the first assignment, workspace 1 starts on the configured primary screen
if it is connected.

Only Tiling shows the workspace strip. Each strip lists its output's active
workspace and its occupied workspaces, including hidden ones. Keep the labels
in number order. Include the active workspace even when it has no windows.
When workspaces are enabled, the layout menu in either mode lists all ten.
It marks the workspace on that bar's output. Selecting a workspace that is
already visible focuses its output.

The i3 title and the taskbar use the outputs reported for each window.
Keep pinned programs on every bar. A window on a hidden workspace can
remain in its output's taskbar so its button can visit that workspace.
For Desktop's numbered shortcuts, the compositor sends an output name.
The shell uses that bar's button order even when workspaces are disabled.

The wheel moves through all ten workspace numbers. Down moves to the next
number, up to the previous one, and the ends wrap. The compositor applies
each step to the workspace on the output that received the wheel event.
Rapid steps do not depend on the shell receiving each intermediate update.

The i3 status line uses the shell's existing network, audio, battery and
clock data. Text gives the state or value. Green marks a good connection
or charging, amber marks degraded connectivity, weak Wi-Fi or low charge,
and red marks a disconnected network or critical charge. Light blue separates
the time from the date without implying a warning. The status blocks keep the
existing panel actions.

Use the same status colors on the bar and inside its panels. Active
controls use the accent. Green means a good connection or charge,
amber means reduced service or a low level, and red signals a fault.
Use light and shade inside indicators to keep small shapes legible.
Inactive segments keep a faint silhouette. Keep a second cue such as
the number of bars, an icon, a label or a percentage for every state.
The panel surface takes a little of the accent near the top. It must
not obscure the status colors or change the contrast of body text.

The volume meter must agree with the speaker at mute and above 100%.
Use muted green for ordinary levels. Keep the speaker, its waves
and the number neutral so the meter is the only colored level cue.
Fit the popup to the visible device names. Reserve space for playback
controls only while a player is present. Bound long names so the volume
slider stays close to the tray icon. Anchor each layout at the speaker.
Changing the list must not leave the smaller popup at the upper left
corner of its previous surface.
When the smaller buffer already matches the configured size, commit
the new Wayland position even if the image needs no further repaint.
Keep the existing volume range and input controls. Distinguish today
from hover and from the same day number in an adjacent month.
Keep month navigation in the same position. Reuse the date row for
the return link when the user browses another month.
Only a critical notification gets an urgency label and a warning color.
Keep that distinction after restart. An unavailable application icon
must leave a visible fallback. Keep notification actions unchanged.
