# Roadmap

## Now

- **Screen sharing checked end to end**: share a screen and a window from a browser, through ShojiWM's portal and the desktop's own dialog, on a real session.
- **Num Lock checked on a real keyboard**: the state comes back at the next session and the keyboard's light follows it.

## Next

- **Desktop and Tiling modes**: switch from the notification area without closing windows. Use keyboard splits, numbered workspaces and slim frames in [Tiling](src/md/features/tiling.md).
- **Motion profiles in Ease of Access**: use the existing speed control and choose a preset or edit the easing curve in place. [Tiling starts with motion off](src/md/features/tiling.md#motion).
- **Libadwaita programs in the desktop's look**: GTK 4 programs that use libadwaita (Ghostty among them) ignore the GTK themes; give them the look through their own style sheet.
- **The upstream pull requests merged**: the portal's external picker (bea4dev/ShojiWM#238), Num Lock at session start (#239), and the other branches in the fork's `FORK.md`. Each one merged leaves the fork.
- **A tool that checks the changelog and the roadmap**: the format of `changelog.d/`, `CHANGELOG.md` and this file, as a check of the flake.

## Later

- **Window tabs for windows with their own title bar**: today they never become tabs. A tab strip that takes the place of their bar would let them join a group.
