# The Control Panel window

Code: `crates/shell/src/control_panel/` (`mod.rs` the window, `home.rs` the home page,
`state.rs` the page and the size kept), `crates/shell/src/ui/scroll.rs` (`themed_scroll`).

## Purpose

The compositor frames, moves and resizes the window. Give every settings
page one place on Home. Use the same names, icons and order in the sidebar.

## Design

- **System tools** read data only while requested. Filter, sort and page
  results on a worker. Show processes as sortable usage columns, fonts as
  specimens, and certificates as separate personal and system collections.
  Use the file chooser for imports. Chart service times and disk space;
  present failures in time order. Give each device an action on its tile.
  Bind queue results to the selected printer. Clear old collection rows
  before a store change so system certificates never appear as personal.
  Bind process actions to the original PID and start
  tick, then use a pidfd so the signal cannot reach a replacement process.
  Separate personal certificates from system trust. Import only the public
  certificate. Install fonts per user. Do not overwrite an existing file.
  Keep settings backups outside the live configuration. Validate before
  restoration and save the current settings first.

- **Input** sends both repeat values together. The compositor only applies
  the delay when it receives a rate. Store keys per second and milliseconds
  directly. Reset to 50 keys per second and 200 ms. For pointing devices, reset
  removes the overrides. Register one input factory so hotplug and manual
  changes use the same configuration. Each launcher owns a distinct choice
  of shortcuts. Turning it off releases the binding.

- **Tray panels open on the first click.** A popup can take the second
  press. Keep settings on right click instead of delaying each single click.

- **Taskbar icons follow the bar, not the panel.** Both taskbars have dark
  glass. Use the white power symbol even when panel text uses dark ink.

- **Pointer location** uses two bare modifier releases. A chord must not
  trigger it. Reuse zoom's pointer coordinates. Draw a high-contrast marker
  in the output composition for one second without taking input.
- **Sound schemes** use original notes rendered on a worker. Allow one cue at
  a time. Respect Do Not Disturb, the presentation and silent notifications.

- **The gadget gallery and desktop use one catalogue.** Each entry has a
  stable key, a title, an icon, a default position and a view. Keep positions
  when the user turns gadgets off. Stop refresh timers while the desktop is
  covered. Each timer must check the original view before each refresh.
  Saving a position can replace that view after the first timer fires.
  Fetch weather only for coordinates the user supplies. Read feeds as
  text, never as executable markup. Countdown deadlines survive a restart.

- **Pinned folders share one taskbar button.** Enumerate only the submenu
  the user opens, on a worker. Bound the menu size and always provide an
  action to open the full directory. Do not follow symbolic links recursively.

- **Privacy reports active PipeWire links.** A stream can record a speaker
  monitor or a shared screen. Only label links from microphone and camera
  sources. Check the link serials again before disconnecting. A client can
  reconnect, so the control describes a disconnect, not a permission change.

- **Indicators report changes, not initial values.** Use the audio service for
  the default devices and a cancellable worker for backlight and keyboard LEDs.
  Leave the pointer and keyboard with the application. Follow power profile
  changes through the shared D-Bus service while the power panel is open.

- **Automatic display profiles apply on connection only.** Match all connectors,
  including disabled outputs, and check every requested mode before applying any.
  Keep the manual layout separate. A manual adjustment wins until the connector
  set changes. Saving a profile must not interrupt a temporary projection.

- **Night light follows the same sunset as the theme.** Its switch is separate.
  Compose a warm tint over the final output, including previews and zoom. At zero
  strength return the original composition so direct scanout stays available.
  The tint is not a calibrated monitor white point. Offer strengths, not Kelvin.

- **A panorama is one image in logical desktop coordinates.** Clip it to each
  screen using the bounding box of all outputs, including negative positions.
  Keep individual pictures and folders while a panorama overrides them. Each
  independent slide show lives with its screen and stops when the screen leaves.

- **Live readings follow visible panels.** Sample network counters only while
  the network panel is open. Ignore loopback and virtual interfaces to avoid
  counting traffic twice. Use elapsed time between readings, not the timer interval.
  The power panel follows UPower. Ask the profile service which modes it supports.
  Presentation mode belongs to the session. Hold a sleep inhibitor only while
  presenting and restore the previous notification preference on exit.

- **Removable drives and media controls** live under notification area icons.
  Drive discovery follows device events, not a periodic disk scan. The kernel can
  reuse a device name. Check the disk sequence and mount state again before asking
  UDisks to act. Never force an unmount. Offer power off only for an idle disk.
  Track the selected MPRIS player by bus name, not by position in a changing list.

- **Projection is temporary.** The compositor applies it over the extended layout.
  Never persist a disabled screen in the startup layout. Use connected outputs,
  including disabled ones, so Extend can always bring them back. If the source goes
  away, discard the projection. A preview must revert on timeout or page close.
  Save screen profiles separately, by connector set, with the original logical
  positions. Apply them through the same confirmation as a resolution change.

- **Optional tools belong to their subject.** Give each tool an icon, a searchable task
  and a persistent switch. A disabled tool must release its shortcuts and stop its work.
  Keep the switch reachable even when the tool is off.

- **Bluetooth is reachable even without an adapter.** The taskbar can hide the icon when
  hardware is absent. The Hardware and Sound links and search always lead to the
  [Bluetooth page](bluetooth.md). The page and the taskbar share the session's pairing agent.
  The NixOS module excludes the Blueman applet from ShojiWM's autostart only. Two default
  agents compete for incoming requests. Other sessions still need their own agent.
- **The taskbar owns the list of notification icons and their visibility rules.** The panel
  lists only icons the taskbar can place. Counting the separate Bluetooth applet changed the
  default for other icons and offered a checkbox that had no effect.
  Each running item has its own row, but instances of one program share a visibility setting.
- **The first size comes from the screen.** The window opens at 1000 × 680 logical pixels, at
  most 90 % of the main screen's width and 85 % of its height less the taskbar, and at least its
  minimum size. The initial width leaves room for two columns on the home page.
- **The last size is kept** in memory (`state::kept_size`), for the next time the window opens
  in the session. The compositor keeps the place (`window-manager.ts`, `lastPlace`, per program
  and, for the shell's windows, per title).
- **A minimum size** (640 × 420) goes to the compositor with the window (`min_size`): the frame
  stops there.
- **Show navigation once.** Home and search use the full page. Settings pages keep a
  separate scrolling pane so the last link stays reachable in a short window.
- **Group by task.** Eight groups give each of the 24 pages a direct link.
  Keep the home grid in reading order. Wrap pairs together so a wide screen
  has four columns, a normal window two, and a narrow window one.
  The sidebar expands a group without opening its first page. It never
  replaces the current settings just because the user wants to browse.
- **Use the desktop artwork.** Keep the original 48 px pictures on Home.
  Use smaller copies in the sidebar and search. Put them directly on the
  page so the desktop and settings share the same visual cues.
- **Keep the toolbar quiet.** Use the page background, directional arrows,
  Home and a search field. Use the same icon for a group on Home, in the
  sidebar and in results. Group search hits by destination so several
  matches do not create a list of links to the same place.
- **The page's scroll bar always has its gutter** (`themed_scroll_gutter`): the width of the
  page does not change when the bar comes or goes.

## Subtleties

- **The flicker while resizing came from a measure fed back into the layout.** The home page
  read its own width (`on_resized`) and set each category's width from it. A layout with the
  new window width still had the old category widths, so the row wrapped to one column; the
  next round set the new widths and two columns came back. The scroll bar added rounds: one
  column overflows, the bar comes, the page narrows, the width changes again. AntiWebUI runs at
  most four rounds of layout and reports per frame; a longer chain painted a half-done layout,
  and the next frame another one.
- **The gutter is for pages whose layout depends on the width.** Elsewhere (the Start menu,
  the lists of the notification area) the bar still takes its room only while it shows: there
  the width of a row does not change what is in it.

## Refused

- **Hysteresis on a measured width:** it hides the loop at the threshold, but each resize step
  still lays out once with the old widths.
- **A scroll bar over the content:** it would cover the right edge of each page.
