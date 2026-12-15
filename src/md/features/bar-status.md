# Workspace strip and bar status

The compositor owns workspace selection and occupancy. The strip shows the
occupied workspaces and the active workspace, even when it is empty.
Keep the labels in number order. The layout menu uses the same list.
Only Tiling shows the strip. In Desktop, i3 uses the same taskbar buttons,
order and height as Modus. The layout menu still lists workspaces.

The wheel moves through all ten workspace numbers. Down moves to the next
number, up to the previous one, and the ends wrap. The compositor applies
each step to its current workspace so rapid steps do not depend on the
shell receiving each intermediate update.

The i3 status line uses the shell's existing network, audio, battery and
clock data. Text gives the state or value. Green marks a good connection
or charging, amber marks degraded connectivity, weak Wi-Fi or low charge,
and red marks a disconnected network or critical charge. Light blue separates
the time from the date without implying a warning. The status blocks keep the
existing panel actions.
