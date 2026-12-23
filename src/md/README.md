# Paravent: intent

Paravent offers Modus by default, Aero and i3 on the ShojiWM compositor.

## Name

A paravent is a folding screen made of panels, close to the shoji that gives
ShojiWM its name. Paravent is one French common noun, like the author's other
programs. Other software uses Cloison and Lucarne. Pupitre and Bureau are too generic.

The session is called Paravent at log-on. Its ShojiWM desktop identity still
selects the compositor's configuration, portal preferences and uwsm environment.
On the first Paravent start, the shell moves the old state and other private
files into the new paths before it reads them. The greeter runs the same move
in its own home. Existing destinations win; their old files stay in place.
Settings and backups stay beside the compositor configuration, in the same
directory that the system already keeps across boots.

## The parts

- **The compositor configuration** (`src/*.ts`, `src/themes/`): TypeScript that ShojiWM runs. It
  places windows, draws their frames, keeps window groups as tabs and binds the keys. It must work
  alone: the shell can start later, crash or restart.
- **The shell** (`crates/shell`, Rust on AntiWebUI): the taskbar, the Start menu, the dialogs, the
  Control Panel, the lock screen and the log-on screen. One process, one UI thread.
- **The NixOS module** (`nix/*.mod.nix`, `services.paravent`): the whole session, its
  programs, its GTK and Qt themes, the portal.
- **The forks**: ShojiWM (`sachahjkl/ShojiWM`, branch `integration` = upstream + the branches in its
  `FORK.md`) and AntiWebUI (`sachahjkl/AntiWebUI`, branch `integration`). Each fix lives on its own
  branch for its upstream pull request.

## Subtleties

- **The gap after login.** greetd cannot run the user session until the login
  compositor exits. Keeping the password screen alive would deadlock the handoff.
  Once greetd accepts a session, let an independent worker draw on the console
  framebuffer between the two graphics sessions. Reuse the Modus wallpaper, never
  a screenshot of the password screen. Show a short local fact and an animation,
  not a progress estimate. The worker must not hold DRM master, change the VT mode,
  wait for input, or delay login. Stop on graphics takeover, VT switch or timeout.
  The text login after a greeter failure must stay usable.
  The login compositor must not start the user's graphical target. That would
  run desktop applications as the greeter and compete with the user's login.
  The greeter launches ShojiWM with a configuration in the store. The desktop
  configuration cannot start programs in the greeter. The environment switch
  disables XWayland on ShojiWM versions that support it. Older versions ignore it.
  The compositor and client share the greeter account's disk cache. If that
  directory is unusable, use a temporary cache. Keep compositor state private
  to each run so old compositor state cannot affect the next log-on.
  The client keeps successful log-on choices in the account's state directory.
  The login supervisor waits for a presentation of the layer that takes the
  keyboard. A socket, surface, or blank secondary output does not count.
  The greeter reports the compositor's presentation feedback once through a
  private file. The supervisor never needs the Wayland input trace.
  If the compositor exits or the deadline passes, stop its process group
  before offering the text login.
  The login compositor loads the cursor from the store. The client requests
  cursor shapes through Wayland, so both use the same theme and logical size.
  The login compositor supplies key repeat before it knows the user's settings.
  Its defaults match the desktop's. The lock screen receives key repeat from
  the compositor of the active session, including changes in the Control Panel.
  The VM checks the transfer of the seat and DRM device to the desktop.
  A physical display check is still needed for the NVIDIA and Intel setups.
  Show only the configured log-on accounts. An account pick precedes the
  password when there is more than one account. Remember only successful
  log-ons, with a separate session for each account.

- **Start the user manager before log-on only by choice.** Lingering removes
  user manager startup from the handoff and keeps user units active after
  log-out. Keep the existing account policy by default. greetd still starts
  uwsm after authentication, and uwsm owns the graphical session lifecycle.

- **The asset root depends on installation.** ShojiWM uses the directory that contains
  `package.json` or `tsconfig.json`. Without either file it starts at `src/index.tsx`.
  The relative link `src/assets` covers both layouts. The renderer caches failed image
  loads by path and size across reloads. The Modus caption icons have their own directory
  so sessions started with missing assets can load them on the next reload.

- **Region capture.** In the Cliché session, Super+Shift+S calls `cliche --region`.
  Cliché keeps its portal bindings for Print and Ctrl+Print. The extra key must work
  even while the portal reconnects.

- **One shell per Wayland display.** Claim the command socket before opening any surfaces.
  Serialize stale socket cleanup so two starts cannot both create taskbars.

- **The shell talks to the compositor configuration** over a socket (`compositor.rs` `share(...)`
  to `peek.tsx` `server.handle(...)`). Every value has a default on the TypeScript side, so the
  compositor behaves well before the shell sends anything.
- **A reload closes that socket**, and the new configuration runs with the settings it kept (see
  below) until the shell sends them again. The shell's reader sees the end of file at once, tries the
  socket again when inotify sees it made (and after a backoff of 10 ms up to 250 ms, for a socket
  made but not listening yet), then sends the kept settings first.
- **Files the shell follows are watched, never polled** (`watch.rs`: settings, recent files,
  `user-dirs.dirs`, desktop folders). inotify watches the file's folder, not the file: an editor
  or an atomic writer replaces the file by a rename. The event only wakes the worker; the file's
  time decides whether it is read again, which also ignores the shell's own writes.
- **The UI thread never touches the disk, a process or the network.** Work goes to
  `background::off_thread` or a watcher thread, and the result comes back through a UI channel.
- **The compositor keeps the shell's last settings through a reload** (`peek.tsx`, `setting(...)`,
  `event.persist`) and applies them in `onEnable`, before the shell reconnects: without this the
  theme, the glass, the corners and the tab choices fall back to their defaults for a moment. The
  portal's shortcuts are not kept: a key bound with no service to tell would swallow its presses.
- **A configuration reload** (Super+Shift+R) calls `onDisable` then `onEnable`, not `onOpen`: the
  window manager keeps its state through `snapshot()` / `restoreSnapshot()`, and `onFirstCommit`
  registers the windows it does not know.
- **The restore after a reload ends on frames, not on events.** ShojiWM marks every live window
  dirty and evaluates them all in the next frame, so each kept window comes back there. A window
  closed during the reload never comes back, and no event names it. So the restore ends when all
  kept windows are back, or at the first frame 500 ms after the reload (`createPollForEachOutput`);
  its groups then re-form without it. Refused: the first `onOpen` of a new window (none may come,
  and one can arrive in the same pass as the kept ones); a wall-clock timer (it fires with the
  screens asleep, before any frame has brought the windows back).
- **Window tabs never take a window that draws its own title bar** (client-side decorations):
  our tab strip would sit over or under that bar. The Control Panel's choices cannot lift this.
- **Appearance is independent of placement.** Resolve the preset and per-part choices
  before sending the frame and bar styles to the compositor. Qt takes its palette from GTK.
- **Programs of other projects** (inspecteur, classeur, papier, cliche) fill the desktop's roles
  by default; each role is a command the session can change.
  Keep the released programs' Nixpkgs pins so the desktop uses the same
  store paths as the Froment binary cache.
- **The installed compositor uses the same build as CI.** The ShojiWM module
  otherwise substitutes the consumer's Xwayland into the package. Keep that
  override for an explicitly selected Xwayland satellite. The default package
  tries the consumer's graphics drivers before its bundled Mesa drivers.

## Glass

Only the backdrop needs a reduced resolution. Follow ShojiWM's blur scales:
half of each dimension for narrow captions and a quarter for panels and
popups. Keep the radius and pass count independent of the scale. The mask
reads the blurred color directly at the same UV and samples the original
surface at full resolution. This keeps text and rounded edges sharp.

## File Index

- [features/notifications.md](features/notifications.md): opening the right item from notification history.

- [features/placement.md](features/placement.md): drag targets, shake and monitor shortcuts.
- [features/appearance.md](features/appearance.md): presets, component choices and compact i3 surfaces.
- [features/bar-status.md](features/bar-status.md): workspace indicators and status colors.
- [features/shell-frames.md](features/shell-frames.md): menu edges and dialog captions.
- [features/title-menu.md](features/title-menu.md): window actions at the pointer.
- [features/desktop-input.md](features/desktop-input.md): shortcuts, wheel steps and popup focus.
- [features/tiling.md](features/tiling.md): layout modes, workspace controls and motion profiles.
- [features/i3-buttons.md](features/i3-buttons.md): window controls for i3 frames in Desktop.
- [features/power.md](features/power.md): how the power button follows the system battery.
- [features/wifi.md](features/wifi.md): nearby networks and keyboard focus in the network panel.

- [features/files-tools.md](features/files-tools.md): desktop previews, recovery and Start search.

- [features/bluetooth.md](features/bluetooth.md): the notification panel, device settings and
  pairing requests share the same BlueZ connection.
- [features/click-catcher.md](features/click-catcher.md): the one layer per screen that closes
  the Start menu, the launcher and the popover of hidden icons on a press outside them.
- [features/desktop-menu.md](features/desktop-menu.md): the right-click menu of the desktop,
  of an icon and of a note: one layer per screen kept mapped, inside the work area, placed and
  flipped by the shell, closed by a press outside or Escape.
- [features/control-panel.md](features/control-panel.md): categories, navigation and responsive layout.
- [features/control-history.md](features/control-history.md): page, search and scroll history.
- [features/window-switching.md](features/window-switching.md): Alt+Tab scope and workspace activation.
- [features/website.md](features/website.md): theme comparisons, screenshots and guide.
- [features/desktop-settings.md](features/desktop-settings.md): desktop and window settings.
- [features/wallpaper-picker.md](features/wallpaper-picker.md): choosing a collection item or a personal picture.
- [features/scrollbars.md](features/scrollbars.md): scroll tracks and handles across themes.
- [features/system-settings.md](features/system-settings.md): system and device settings.
- [features/desktop-gadgets.md](features/desktop-gadgets.md): the CPU Meter and the Clock on the
  desktop: they stop while the saver or the lock screen covers them, and the Meter's dials move
  at 30 steps a second, not at the display's rate.
- [features/file-menu.md](features/file-menu.md): the menus of files, folders and the empty
  desktop: each file's type read with the folder, Open with from `MimeType=` and the watched
  `mimeapps.list`, Cut, Copy and Paste on the desktop's clipboard, shortcuts as links, Send to,
  and the Properties and Open with windows.
- [features/program-search.md](features/program-search.md): what the launcher and the Start
  menu's search find (names first, then the other fields of a program, every typed word needed),
  the description on each program row and the tooltip of its `.desktop` details.
- [features/run-dialog.md](features/run-dialog.md): Run as a normal window that the
  compositor frames, moves and resizes, with its history and suggestions in popups.
- [features/screen-savers.md](features/screen-savers.md): one module per screen saver behind a
  small trait, the flat and the 3D savers drawn on the GPU in a `gpu_canvas` (triangles from a
  `Sketch`, lit meshes), Clock as text, the steps paced by a timer, the same code for the full screen and the Control
  Panel's preview, and the options of each saver.
- [features/sticky-notes.md](features/sticky-notes.md): the desktop's notes as text files in
  `~/Notes` and their layout file, the folder's watch, their screen and its fallback, a drag to another screen, when the text is written, the note's menu and colours.
- [features/taskbar-thumbnails.md](features/taskbar-thumbnails.md): the live previews over a
  taskbar button, who hides them and when, the live picture shared with the tab preview, and
  Terminate (a window's process ended from a card's menu or the jump list).
- [features/title-menu.md](features/title-menu.md): menu placement and actions bound to the
  window or tab under the pointer.

Add the intent of a feature in `features/` when its design is decided.
