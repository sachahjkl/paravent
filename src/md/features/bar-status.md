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
