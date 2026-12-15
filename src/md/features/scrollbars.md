# Shell scrollbars

Shell scrollbars follow the effective Shell controls look. The Start menu
and launcher pass their own look to the same component. Aero keeps its
arrow buttons and grip. Modus uses a flat blue-grey thumb. i3 uses a flat
blue thumb on an unframed black track. Use the i3 focus colour at rest,
the link colour on hover and the text colour during a drag. The native
scroll areas for places and jump lists use the same i3 focus colour.

The flat bar uses the entire track because it has no arrow buttons.
Its paint is inset, but its thumb uses the full gutter width for dragging.
The thumb changes colour on hover and stays lit during a drag outside
the track.

Keep the scrollable viewport mounted when the look changes. The scrollbar
follows its offset, including when navigation restores a previous visit.
The page and sidebar keep their 17-pixel gutter when the content fits.
