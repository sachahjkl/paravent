/**
 * A Windows 7 Aero desktop for ShojiWM.
 *
 * This file wires everything together: the environment, the programs the
 * keys start, the shell (taskbar and Start menu, crates/shell), the
 * blur behind the glass, the window frame, and the window manager.
 *
 * Edit it and press Super+Shift+R to apply the change to the running session.
 */

import {
  COMPOSITOR,
  ClientWindow,
  DefaultComposition,
  LayerPopups,
  Layers,
  ManagedWindow,
  Solid,
  Windows,
  computed,
  outputLogicalSize,
  type CompositionRenderable,
  type OutputInfo,
  type ReadonlySignal,
  type WaylandWindow,
} from "shoji_wm";
import { clientFrame, tabStrip, windowFrame } from "./themes/frames";
import { frameTheme, surfaceTheme, type ShellSurface } from "./themes/choice";
import { forgetHighlight, highlightZIndex } from "./highlight";
import { createAltTab } from "./alt-tab";
import { installInput } from "./input";
import { SHELL_SOCKET, createPeek, nightLight } from "./peek";
import { createZoom } from "./zoom";
import { program, startProgram } from "./programs";
import { DESKTOP_KEYS } from "./workspaces";
import { hasVirtualOutputPolicy } from "./virtual-outputs";
// The screens: PARAVENT_OUTPUTS and the Control Panel's choices.
import "./display";
import { layerGlassEffect, popupGlassEffect, windowGlassEffect } from "./glass";
import {
  FloatingWindowManager,
  type ManagerSnapshot,
  WIN_FULLSCREEN,
  WIN_MINIMIZED,
  WIN_DESKTOP,
  WIN_OPACITY,
  WIN_RECT,
  WIN_TILED,
  WIN_WORKSPACE_EXIT,
  frameCaption,
  usesClientDecorationState,
} from "./window-manager";

// ---------------------------------------------------------------------------
// Programs
// ---------------------------------------------------------------------------

/**
 * The browser the keys start. The terminal, the file manager, the task
 * manager, the clipboard history and the screenshot are the Control Panel's
 * choices (src/programs.ts).
 */
const BROWSER = ["chromium", "--ozone-platform-hint=auto"];

/** The command line that sends the shell (crates/shell) a command. */
function shellCall(target: string, ...args: string[]): string {
  const quoted = args.map((arg) => `"${arg}"`).join(" ");
  return `paravent-shell msg ${target} ${quoted}`;
}

COMPOSITOR.env.apply({
  QT_QPA_PLATFORM: "wayland;xcb",
  ELECTRON_OZONE_PLATFORM_HINT: "wayland",
  MOZ_ENABLE_WAYLAND: 1,
  XCURSOR_SIZE: 24,
});
COMPOSITOR.env.publish();

// The shell (crates/shell): the taskbar, the Start menu, the desktop and the
// rest of what is not a window frame.
// A service: if the shell stops (a crash), the compositor starts it again.
COMPOSITOR.process.service("shell", {
  command: "exec paravent-shell",
  restart: "on-exit",
  env: {
    // Where the shell asks for Aero Peek and the show-desktop toggle.
    PARAVENT_SOCKET: SHELL_SOCKET,
  },
});

// ---------------------------------------------------------------------------
// Decoration policy
// ---------------------------------------------------------------------------

// Draw the theme's frame for every client that lets us, and keep the
// client's own title bar when it insists on one (Firefox, GTK header bars).
// A client that speaks no decoration protocol (GTK 4, as File Roller) draws
// its own, as xdg-shell has it: a frame would add a second title bar.
// Ghostty and foot ask for ours; while the Control Panel's "Open new
// terminal windows as tabs" is on, their tabs are windows of one group in our
// frame (src/groups.ts, TABBED_PROGRAMS, opensAsTab).
COMPOSITOR.window.decoration.configure((_window, context) => ({
  mode: context.canNegotiate
    ? (context.clientPreference ?? "server")
    : "client",
}));

// GTK 3 applications such as Thunar pick their title bar once, from this
// default, and ignore later per-window answers.
COMPOSITOR.window.decoration.kdeDefaultMode(() => "server");

// Triple buffering.
COMPOSITOR.rendering.framePacing = "throughput";

// ---------------------------------------------------------------------------
// Window management
// ---------------------------------------------------------------------------

const WINDOWS = new FloatingWindowManager();
// (PEEK is read when the panel changes, after both are made)
const ALT_TAB = createAltTab(WINDOWS, (titles) => PEEK.tell("alt-tab", titles));
const applyInput = installInput(
  {
    terminal: () => startProgram(program("terminal")),
    files: () => startProgram(program("fileManager")),
    browser: () => startProgram(BROWSER),
    tasks: () => startProgram(program("taskManager")),
    run: () => {
      COMPOSITOR.process.spawn({
        command: shellCall("run", "toggleOn", WINDOWS.pointerOutput() ?? ""),
      });
    },
  },
  WINDOWS.tiling,
  {
    splitBelow: () => WINDOWS.prepareTilingSplit("height"),
    resize: () => WINDOWS.startTilingResize(lockSession),
  },
);
const PEEK = createPeek(WINDOWS, ALT_TAB, applyInput);
const ZOOM = createZoom();

const FULLSCREEN_Z_INDEX = 2_000_000_000;

// A reload (Super+Shift+R) starts the configuration afresh: the windows keep
// their place, stack, tabs and Alt+Tab order through it.
const MANAGER_STATE = "desktop.screen-workspaces";
COMPOSITOR.onDisable((event) => {
  WINDOWS.cancelTilingResize();
  WINDOWS.cancelTileGesture();
  if (event.isReloading) {
    event.persist(MANAGER_STATE, WINDOWS.snapshot());
  }
});
COMPOSITOR.onEnable((event) => {
  if (event.isReloading) {
    const kept = event.restore<ManagerSnapshot>(MANAGER_STATE);
    if (kept) {
      WINDOWS.restoreSnapshot(kept);
    }
  }
  WINDOWS.onLayoutChange();
});
COMPOSITOR.event.onOpen((window) => WINDOWS.onOpen(window));
COMPOSITOR.event.onFirstCommit((window) => WINDOWS.onFirstCommit(window));
COMPOSITOR.event.onStartClose((window) => WINDOWS.onStartClose(window));
COMPOSITOR.event.onClose((window) => {
  forgetHighlight(window);
  WINDOWS.onClose(window);
});
COMPOSITOR.event.onFocus((window, focused) => WINDOWS.onFocus(window, focused));
COMPOSITOR.event.onOutputChange(() => WINDOWS.onLayoutChange());
COMPOSITOR.event.onCreateLayer(() => WINDOWS.onLayoutChange());
COMPOSITOR.event.onUpdateLayer(() => WINDOWS.onLayoutChange());
COMPOSITOR.event.onDestroyLayer(() => WINDOWS.onLayoutChange());
COMPOSITOR.event.onPointerMove((event) => WINDOWS.onPointerMove(event));
COMPOSITOR.event.onWindowMove((event) => WINDOWS.onWindowMove(event));
COMPOSITOR.event.onWindowResize((event) => WINDOWS.onWindowResize(event));
COMPOSITOR.event.onWindowMaximizeRequest((event) =>
  WINDOWS.onMaximizeRequest(event),
);
COMPOSITOR.event.onWindowMinimizeRequest((event) =>
  WINDOWS.onMinimizeRequest(event),
);
COMPOSITOR.event.onWindowFullscreenRequest((event) =>
  WINDOWS.onFullscreenRequest(event),
);
COMPOSITOR.event.onWindowActivateRequest((event) =>
  WINDOWS.onActivateRequest(event),
);

// Hold Super and drag anywhere on a window to move it, or to resize it.
COMPOSITOR.pointer.bindWindowMoveModifier("Super");
COMPOSITOR.pointer.bindWindowResizeModifier("Super");

// ---------------------------------------------------------------------------
// Keys
// ---------------------------------------------------------------------------

function withFocused(action: (window: WaylandWindow) => void): () => void {
  return () => {
    const window = WINDOWS.focusedWindow();
    if (window) {
      action(window);
    }
  };
}

/** Ask the shell to show or hide the Start menu on the current monitor. */
function toggleStartMenu(): void {
  const monitor = WINDOWS.pointerOutput() ?? "";
  COMPOSITOR.process.spawn({
    command: shellCall("startmenu", "toggleOn", monitor),
  });
}

COMPOSITOR.key.bind("start-menu", "Super", toggleStartMenu, {
  on: "release",
  within: 300,
});
/** Ask the shell for "Shut Down Windows" on the current monitor. */
function openShutdownDialog(): void {
  const monitor = WINDOWS.pointerOutput() ?? "";
  COMPOSITOR.process.spawn({
    command: shellCall("shutdown", "openOn", monitor),
  });
}

/**
 * The pointer on a tab not shown: the shell previews its window beside the
 * tab (crates/shell/src/tab_preview.rs), told the tab's place on its screen.
 */
function previewTab(
  tab: WaylandWindow,
  host: WaylandWindow,
  on: boolean,
  left: number,
  width: number,
): void {
  const identifier = tab.foreignToplevelId();
  const screen = WINDOWS.screenOf(host);
  if (!on || !identifier || !screen) {
    COMPOSITOR.process.spawn({ command: shellCall("tabpreview", "hide") });
    return;
  }
  const rect = host.state[WIN_RECT]();
  const at = (value: number | ReadonlySignal<number>) =>
    typeof value === "number" ? value : value();
  const x = Math.round(at(rect.x) - screen.x + left);
  const y = Math.round(at(rect.y) - screen.y);
  const height = frameCaption(host);
  COMPOSITOR.process.spawn({
    command: shellCall(
      "tabpreview",
      "show",
      screen.name,
      identifier,
      String(x),
      String(y),
      String(Math.round(width)),
      String(height),
    ),
  });
}

/**
 * The close button of a frame: a window alone closes; a window with tabs asks
 * first, in the shell, whether all its tabs should close (the shell names
 * them and closes them). The shell knows the windows by their
 * ext-foreign-toplevel-list identifiers.
 */
function closeFromFrame(window: WaylandWindow): void {
  const members = WINDOWS.groups.membersPeek(window.id);
  const identifiers = members
    .map((id) => WINDOWS.windowById(id)?.foreignToplevelId())
    .filter((id): id is string => typeof id === "string");
  if (members.length < 2 || identifiers.length !== members.length) {
    window.close();
    return;
  }
  // The dialog is centred on the window, on its screen.
  const screen = WINDOWS.screenOf(window);
  const rect = window.state[WIN_RECT]();
  const at = (value: number | ReadonlySignal<number>) =>
    typeof value === "number" ? value : value();
  const place = screen
    ? [
        at(rect.x) - screen.x,
        at(rect.y) - screen.y,
        at(rect.width),
        at(rect.height),
      ].map((value) => String(Math.round(value)))
    : ["0", "0", "0", "0"];
  COMPOSITOR.process.spawn({
    command: shellCall(
      "closegroup",
      "ask",
      screen?.name ?? WINDOWS.outputName() ?? "",
      ...place,
      ...identifiers,
    ),
  });
}

// Alt+F4 closes the focused window; with none, as on the desktop, it asks
// what the computer should do, as Windows 7 does.
COMPOSITOR.key.bind("close-window", "Alt+F4", () => {
  const window = WINDOWS.focusedWindow();
  if (window) {
    window.close();
  } else {
    openShutdownDialog();
  }
});
// ShojiWM quits on Super+Shift+Q unless the configuration binds it: here it
// closes the focused window, and the session ends from the power menu.
COMPOSITOR.key.bind(
  "close-window-super",
  "Super+Shift+Q",
  withFocused((window) => window.close()),
);
COMPOSITOR.key.bind("shutdown-dialog", "Super+Shift+E", openShutdownDialog);
COMPOSITOR.key.bind("switch-window", "Alt+Tab", () => ALT_TAB.open(1));
COMPOSITOR.key.bind("switch-window-back", "Alt+Shift+Tab", () =>
  ALT_TAB.open(-1),
);
COMPOSITOR.key.bind("maximize-window", "Super+Up", () => {
  if (WINDOWS.tiling.peek()) WINDOWS.navigateTiles("Up", false);
  else withFocused((window) => WINDOWS.setMaximized(window, true))();
});
COMPOSITOR.key.bind("restore-window", "Super+Down", () => {
  if (WINDOWS.tiling.peek()) WINDOWS.navigateTiles("Down", false);
  else withFocused((window) => WINDOWS.restoreOrMinimize(window))();
});
WINDOWS.setPlacement({});
// The tabs of a group (src/groups.ts): the next, the one before, and the
// shown one out of its group.
COMPOSITOR.key.bind(
  "next-tab",
  "Super+Ctrl+Right",
  withFocused((window) => WINDOWS.nextTab(window, 1)),
);
COMPOSITOR.key.bind(
  "previous-tab",
  "Super+Ctrl+Left",
  withFocused((window) => WINDOWS.nextTab(window, -1)),
);
COMPOSITOR.key.bind(
  "detach-tab",
  "Super+Ctrl+Down",
  withFocused((window) => WINDOWS.detachTab(window)),
);
COMPOSITOR.key.bind(
  "minimize-others",
  "Super+Home",
  withFocused((window) => WINDOWS.toggleOthers(window)),
);
COMPOSITOR.key.bind("snap-left", "Super+Left", () => {
  if (WINDOWS.tiling.peek()) WINDOWS.navigateTiles("Left", false);
  else withFocused((window) => WINDOWS.snapKey(window, "left"))();
});
COMPOSITOR.key.bind("snap-right", "Super+Right", () => {
  if (WINDOWS.tiling.peek()) WINDOWS.navigateTiles("Right", false);
  else withFocused((window) => WINDOWS.snapKey(window, "right"))();
});
function lockSession(): void {
  WINDOWS.cancelTilingResize();
  WINDOWS.cancelTileGesture();
  COMPOSITOR.process.spawn({
    command: shellCall("lock", "lock"),
  });
}
COMPOSITOR.key.bind("lock", "Super+L", lockSession);

function bindTilingKeys(): void {
  const enabled = WINDOWS.tiling.peek();
  for (const [id, key, action] of [
    ["split", "Super+H", () => WINDOWS.prepareTilingSplit("width")],
    [
      "floating",
      "Super+Shift+space",
      withFocused((window) => WINDOWS.toggleTilingFloat(window)),
    ],
    [
      "fullscreen",
      "Super+F",
      withFocused((window) => WINDOWS.toggleFullscreen(window)),
    ],
    ["move-up", "Super+Shift+Up", () => WINDOWS.navigateTiles("Up", true)],
    [
      "move-down",
      "Super+Shift+Down",
      () => WINDOWS.navigateTiles("Down", true),
    ],
  ] as const) {
    COMPOSITOR.key.bind(`tiling-${id}`, enabled ? key : "VoidSymbol", action);
  }
}
WINDOWS.tiling.subscribe(bindTilingKeys);
bindTilingKeys();
// Print Screen and Ctrl+Print Screen: the Control Panel's screenshot program,
// by default the whole screen to the clipboard, as Windows 7 does. "none": a
// program binds these keys itself (cliche, through the GlobalShortcuts portal),
// and two bindings of one key would fight.
if (COMPOSITOR.env.get("PARAVENT_SCREENSHOT") === "none") {
  COMPOSITOR.key.bind("capture-region", "Super+Shift+S", () => {
    COMPOSITOR.process.spawn({ command: "cliche --region" });
  });
} else {
  for (const [id, key] of [
    ["screenshot", "Print"],
    ["screenshot-ctrl", "Ctrl+Print"],
  ] as const) {
    COMPOSITOR.key.bind(id, key, () => {
      COMPOSITOR.process.spawn({ command: program("screenshot") });
    });
  }
}
// Super+X: the Start orb's right-click menu on the focused screen, the
// power user's menu Windows opens with Win+X.
COMPOSITOR.key.bind("admin-menu", "Super+X", () => {
  const monitor = WINDOWS.pointerOutput() ?? "";
  COMPOSITOR.process.spawn({
    command: shellCall("adminmenu", "toggleOn", monitor),
  });
});
function toggleLauncher(): void {
  const monitor = WINDOWS.pointerOutput() ?? "";
  COMPOSITOR.process.spawn({
    command: shellCall("launcher", "toggleOn", monitor),
  });
}
COMPOSITOR.key.bind("launcher", "Super+Shift+D", () =>
  WINDOWS.tiling.peek() ? toggleStartMenu() : toggleLauncher(),
);
// More keys from PARAVENT_KEYS: a JSON object of shortcut to shell
// command, for programs that would register a global shortcut through a
// portal, for example {"Ctrl+Shift+ugrave": "papier toggle"}.
const EXTRA_KEYS = COMPOSITOR.env.get("PARAVENT_KEYS");
if (EXTRA_KEYS) {
  const keys = JSON.parse(EXTRA_KEYS) as Record<string, string>;
  for (const [shortcut, command] of Object.entries(keys)) {
    COMPOSITOR.key.bind(`extra:${shortcut}`, shortcut, () => {
      COMPOSITOR.process.spawn({ command });
    });
  }
}

// The digit row selects workspaces in Tiling and taskbar buttons in Desktop.
// ShojiWM matches the unshifted key, including the symbols on AZERTY.
function bindDesktopNumberKeys(): void {
  const tiling = WINDOWS.tiling.peek();
  DESKTOP_KEYS.forEach((keys, index) => {
    const number = index + 1;
    for (const key of keys) {
      for (const shift of [false, true]) {
        const digit = `${shift ? "Shift+" : ""}${key}`;
        const workspace = () => {
          if (!WINDOWS.desktopsEnabled) return;
          if (shift) WINDOWS.moveToDesktop(index);
          else WINDOWS.selectDesktop(index, WINDOWS.pointerOutput());
        };
        COMPOSITOR.key.bind(
          `workspace-${digit}`,
          tiling ? "VoidSymbol" : `Super+Ctrl+${digit}`,
          workspace,
        );
        COMPOSITOR.key.bind(
          `number-${shift ? "shift-" : ""}${key}`,
          tiling || number < 10 ? `Super+${digit}` : "VoidSymbol",
          () => {
            if (WINDOWS.tiling.peek()) {
              workspace();
            } else if (number < 10) {
              const output = WINDOWS.pointerOutput();
              if (!output) return;
              COMPOSITOR.process.spawn({
                command: shellCall(
                  "taskbar",
                  shift ? "launchNew" : "activate",
                  String(number),
                  output,
                ),
              });
            }
          },
        );
      }
    }
  });
}
WINDOWS.tiling.subscribe(bindDesktopNumberKeys);
bindDesktopNumberKeys();

// Super+V: the clipboard history the Control Panel chooses (for example
// "papier toggle"). Without one, the key does nothing.
COMPOSITOR.key.bind("clipboard-history", "Super+V", () => {
  const command = program("clipboard");
  if (command) {
    COMPOSITOR.process.spawn({ command });
  }
});

// The media keys: the volume of the default output (the speaker in the
// notification area follows it), the microphone, and the player through
// MPRIS. A held volume key repeats.
const MEDIA_KEYS: Record<string, string> = {
  XF86AudioRaiseVolume: "wpctl set-volume -l 1 @DEFAULT_AUDIO_SINK@ 2%+",
  XF86AudioLowerVolume: "wpctl set-volume @DEFAULT_AUDIO_SINK@ 2%-",
  XF86AudioMute: "wpctl set-mute @DEFAULT_AUDIO_SINK@ toggle",
  XF86AudioMicMute: "wpctl set-mute @DEFAULT_AUDIO_SOURCE@ toggle",
  XF86AudioPlay: "playerctl play-pause",
  XF86AudioPause: "playerctl pause",
  XF86AudioStop: "playerctl stop",
  XF86AudioNext: "playerctl next",
  XF86AudioPrev: "playerctl previous",
};
for (const [key, command] of Object.entries(MEDIA_KEYS)) {
  const action = () => {
    COMPOSITOR.process.spawn({ command });
  };
  COMPOSITOR.key.bind(
    `media:${key}`,
    key,
    key.endsWith("Volume") ? action : action,
  );
}

COMPOSITOR.key.bind("show-desktop-D", "Super+D", () =>
  WINDOWS.tiling.peek() ? toggleLauncher() : WINDOWS.toggleShowDesktop(),
);
COMPOSITOR.key.bind("show-desktop-M", "Super+M", () =>
  WINDOWS.toggleShowDesktop(),
);

// ---------------------------------------------------------------------------
// Glass
// ---------------------------------------------------------------------------

const SHELL_SURFACES: Partial<Record<string, ShellSurface>> = {
  "paravent-taskbar": "bar",
  "paravent-start": "start",
  "paravent-launcher": "launcher",
};

COMPOSITOR.effect.layer = (layer) => {
  const namespace = layer.namespace();
  if (!namespace?.startsWith("paravent-")) return {};
  const surface = SHELL_SURFACES[namespace] ?? "controls";
  if (surfaceTheme(surface) === "i3") return {};
  const glass = layerGlassEffect();
  return glass ? { behind: glass } : {};
};

// Panels and menus use the controls style, even when opened from an i3 bar.
COMPOSITOR.effect.popup = (popup) => {
  if (popup.parentKind !== "layer" || surfaceTheme("controls") === "i3")
    return {};
  const glass = popupGlassEffect();
  return glass ? { behind: glass } : {};
};

/**
 * The preview Windows draws while a window is dragged against an edge: the
 * rectangle it would take, over the desktop and under the taskbar.
 */
function snapPreviewComposition(
  output: OutputInfo,
): CompositionRenderable | null {
  const zone = WINDOWS.snapPreview();
  if (!zone || zone.outputName !== output.name) {
    return null;
  }
  const x = zone.rect.x - output.position.x;
  const y = zone.rect.y - output.position.y;
  const { width, height } = zone.rect;

  return (
    <>
      <Layers layers={["background", "bottom"]} />
      <Windows />
      <Solid color="#bfe4ff4d" x={x} y={y} width={width} height={height} />
      <Solid color="#eaf6ffcc" x={x} y={y} width={width} height={2} />
      <Solid
        color="#eaf6ffcc"
        x={x}
        y={y + height - 2}
        width={width}
        height={2}
      />
      <Solid color="#eaf6ffcc" x={x} y={y} width={2} height={height} />
      <Solid
        color="#eaf6ffcc"
        x={x + width - 2}
        y={y}
        width={2}
        height={height}
      />
      <Layers layers={["top", "overlay"]} />
      <LayerPopups />
    </>
  );
}

// Alt+Tab draws each window alone in its own texture, where a backdrop blur
// has nothing under it to show. Leave the glass out while it is open.
COMPOSITOR.rendering.composition = (output) => {
  // Matching windows fill the output even without native fullscreen.
  if (hasVirtualOutputPolicy(output)) {
    return (
      <>
        <Layers layers={["background", "bottom"]} />
        <Windows />
        <Layers layers={["overlay"]} />
        <LayerPopups />
      </>
    );
  }
  const content = ALT_TAB.compose(output) ??
    snapPreviewComposition(output) ??
    PEEK.compose(output) ??
    ZOOM.compose(output) ?? <DefaultComposition />;
  const level = nightLight();
  const marker = ZOOM.marker(output);
  if (!level && !marker) return content;
  const { width, height } = outputLogicalSize(output);
  const color =
    level === 1 ? "#ff8b3014" : level === 2 ? "#ff781d26" : "#ff670038";
  return (
    <>
      {content}
      {level ? (
        <Solid color={color} x={0} y={0} width={width} height={height} />
      ) : null}
      {marker}
    </>
  );
};

// ---------------------------------------------------------------------------
// The frame of every window
// ---------------------------------------------------------------------------

COMPOSITOR.window.composition = (window: WaylandWindow) => {
  const rect = window.state[WIN_RECT];
  const minimized = window.state[WIN_MINIMIZED];
  const placement = WINDOWS.virtualPlacement(window);
  if (placement) {
    return (
      <ManagedWindow
        rect={placement.rect}
        zIndex={FULLSCREEN_Z_INDEX + Number(window.isFocused())}
        visibleOutputs={[placement.output]}
        idle={minimized}
        interactive={computed(() => !minimized())}
        forceRectSize={true}
      >
        <ClientWindow />
      </ManagedWindow>
    );
  }
  const forceRectSize = computed(
    () =>
      window.state[WIN_TILED]() ||
      (window.isResizable() && !window.isTransient()),
  );
  // A tab its group does not show is away: not drawn, not reached (idle
  // takes it out of the pointer's way, over the shown tab at the same place).
  const away = computed(
    () =>
      !WINDOWS.isWorkspaceVisible(window.state[WIN_DESKTOP]()) ||
      WINDOWS.groups.isAway(window.id),
  );
  const idle = computed<boolean>(() => minimized() || away());
  const interactive = computed(() => !minimized() && !away());
  const visible = computed(
    () =>
      !away() ||
      (window.state[WIN_WORKSPACE_EXIT]() && !WINDOWS.groups.isAway(window.id)),
  );
  // See-through while dragged over another group's caption it would join,
  // so the ghost tab under it shows (not while it moves along its own).
  const opacity = computed(
    () =>
      window.state[WIN_OPACITY]() *
      (WINDOWS.groups.dragsOut(window.id) ? 0.55 : 1),
  );

  // Over the other windows while the taskbar's thumbnails point at it.
  const rank = WINDOWS.zIndex(window);
  const zIndex = highlightZIndex(
    window,
    computed(() => {
      const parentId = window.parentId();
      const parent = parentId ? WINDOWS.windowById(parentId) : undefined;
      return parent?.state[WIN_FULLSCREEN]() ? FULLSCREEN_Z_INDEX + 1 : rank();
    }),
  );

  // Fullscreen: nothing but the client surface, edge to edge. Drawing only
  // this is what lets the compositor hand the buffer straight to the display.
  if (window.state[WIN_FULLSCREEN]()) {
    return (
      <ManagedWindow
        rect={rect}
        zIndex={FULLSCREEN_Z_INDEX}
        visible={visible}
        idle={idle}
        interactive={interactive}
        forceRectSize={forceRectSize}
        allowTearing={true}
      >
        <ClientWindow />
      </ManagedWindow>
    );
  }

  // A client that draws its own title bar gets no frame from us; in a group,
  // a tab strip over its title bar (themes/frames.tsx).
  if (usesClientDecorationState(window.decoration())) {
    if (WINDOWS.groups.members(window.id).length > 1) {
      return (
        <ManagedWindow
          rect={rect}
          zIndex={zIndex}
          forceRectSize={forceRectSize}
          idle={idle}
          interactive={interactive}
          visible={visible}
          opacity={opacity}
          tiled={window.state[WIN_TILED]}
        >
          {tabStrip(window, {
            groups: WINDOWS.groups,
            windowOf: (id) => WINDOWS.windowById(id),
            onTabPress: (tab) => WINDOWS.pressTab(tab),
            onTitleMenu: PEEK.openTitleMenu,
          })}
        </ManagedWindow>
      );
    }
    return (
      <ManagedWindow
        rect={rect}
        zIndex={zIndex}
        forceRectSize={forceRectSize}
        idle={idle}
        interactive={interactive}
        opacity={opacity}
        visible={visible}
        tiled={window.state[WIN_TILED]}
      >
        {clientFrame(window)}
      </ManagedWindow>
    );
  }

  return (
    <ManagedWindow
      rect={rect}
      zIndex={zIndex}
      forceRectSize={forceRectSize}
      idle={idle}
      interactive={interactive}
      visible={visible}
      opacity={opacity}
      // Tell the client it is tiled, so it squares off its own corners.
      tiled={true}
    >
      {windowFrame(window, {
        glass: frameTheme() === "aero" ? windowGlassEffect() : null,
        glassSuspended: ALT_TAB.blurSuspended(),
        tiling: WINDOWS.tiling,
        onMinimize: () => WINDOWS.setMinimized(window, true),
        onToggleMaximize: () => WINDOWS.toggleMaximized(window),
        onClose: () => closeFromFrame(window),
        tabs: {
          groups: WINDOWS.groups,
          windowOf: (id) => WINDOWS.windowById(id),
          onTabPress: (tab) => WINDOWS.pressTab(tab),
          onTitleMenu: PEEK.openTitleMenu,
          onTabHover: previewTab,
        },
      })}
    </ManagedWindow>
  );
};

export default COMPOSITOR;
