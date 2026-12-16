# i3 window buttons

The i3 frame has three window buttons in Desktop: minimize,
maximize or restore, and close. Use the session's placement mode.
A floating window in Tiling keeps the same buttonless caption as a tile.
Windows that draw their own captions keep their own controls.

Put one set of buttons at the right of the caption, after all tabs.
Reserve the button space in both the tab layout and the drop calculation
so the buttons do not cover titles or act as tab targets.
Keep the physical one-pixel rules continuous across the caption.
Use compact, flat icons with a separate hover color for close.

Draw the four SVG glyphs on a 12-unit grid. Snap horizontal and vertical
edges to physical pixels. Keep antialiasing on the close diagonals.
At 187.5%, a thin stroke between two pixels loses contrast. Use filled
shapes and keep the two restore outlines visibly separate. The artwork
does not determine the size of the hit target.

Use the same window actions as the other Desktop frames.
Minimize and maximize apply to the group when it has tabs.
The close button follows the Desktop confirmation rule for a group.
The middle mouse button on a tab still closes that tab.
