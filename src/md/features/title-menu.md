# Window title menu

The compositor sends a title or tab's secondary click to the shell. The shell
opens the same icon menu as the taskbar, at the pointer on its output. It reuses
the taskbar's Close and Terminate rows. The title menu also offers placement
and window state actions for the current layout.

The menu names the clicked window by its foreign toplevel identifier. The
compositor resolves that identifier again when an action runs. Focus can move
while the menu is open. A closed window makes the action a no-op. Close acts
on the named tab; placement acts on its group when it belongs to one.

Keep the menu's overlay mapped with an empty input region while closed.
Wait for the layer's first size before opening the menu. A zero-sized work
area otherwise clamps the initial anchor to the top left.
When open, it keeps the menu in the work area and dismisses it on Escape or an
outside press. The compositor drops the request if the shell is absent. Only
captions and tabs that Paravent draws can open the menu.
