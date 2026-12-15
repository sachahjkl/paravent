# Control Panel history

The history belongs to one open window. A direct open starts at the requested page.
Each visit keeps the page key, the search text if it shows results, and the vertical
scroll offset in logical pixels. Two visits to one page can keep different offsets.

The first non-blank input starts a search visit. Further edits replace its query.
Clearing the field cancels that visit and restores the page behind it.
Opening a result adds a page visit, so Back returns to the exact search.
New page navigation or a change to the search discards the forward visits.

The toolbar shows the current visit after the Home icon. On a settings page,
the category opens a menu of its three pages. Choosing a page uses the same
history as a sidebar link. Opening or dismissing the menu makes no visit.
During search, show Search in the path and keep the query in the search field.
Give the search field room at the minimum window width.

Capture the offset from the old viewport before replacing its view. Scroll events
can still wait for the next update when navigation runs. Restore the offset when
the new viewport first gets its bounds, so layout can clamp it to the new range.
If the user leaves before layout, keep the saved offset for the next visit.
