/**
 * Aero Peek, and the socket the shell talks to the compositor through.
 *
 * Resting the pointer on the show-desktop strip at the end of the taskbar
 * makes every window a sheet of glass: the desktop shows through, and each
 * window is left as an outline where it stands. Moving away brings them back.
 * A click on the strip puts every window away, and a second click brings back
 * the ones it put away.
 *
 * The shell is a separate process, so it asks for both over a socket that
 * speaks ShojiWM's newline-delimited JSON (`shoji_wm/ipc`):
 *
 *   { "method": "peek", "params": { "on": true } }
 *   { "method": "show-desktop" }
 *   { "method": "highlight", "params": { "window": "<identifier>" | null } }
 *   { "method": "terminate", "params": { "windows": ["<identifier>"], "shell": <pid> } }
 *
 * `highlight` singles out the window under the pointer in the taskbar's
 * thumbnails (highlight.ts). `terminate` ends the processes of windows
 * (terminate.ts).
 *
 * The GlobalShortcuts portal service uses the same socket: see shortcuts.ts.
 */

import {
  COMPOSITOR,
  LayerPopups,
  Layers,
  Solid,
  computed,
  createIpcServer,
  defaultSocketPath,
  isSignal,
  signal,
  type CompositionRenderable,
  type MaybeSignal,
  type OutputInfo,
  type WaylandWindow,
} from "shoji_wm";
import {
  DESKTOP_COUNT,
  type FloatingWindowManager,
  WIN_FULLSCREEN,
  WIN_MAXIMIZED,
  WIN_MINIMIZED,
  WIN_SNAPPED,
  WIN_TILED,
  WIN_TOP,
  WIN_OPACITY,
  WIN_RECT,
} from "./window-manager";
import { enableLocator } from "./zoom";
import { setAnimations, setMotionProfile } from "./motion";
import { setSquareCorners } from "./themes/aero/corners";
import { setTabSettings } from "./groups";
import { setTheme, setTilingColors } from "./themes/choice";
import { setPrograms } from "./programs";
import { setGlassColour, setGlassLevel } from "./glass";
import {
  type DisplayChoice,
  project,
  screens,
  setDisplayChoices,
} from "./display";
import { serveShortcuts } from "./shortcuts";
import { setHighlight, windowByIdentifier } from "./highlight";
import { terminate } from "./terminate";

/** The colours of a window while it is peeked through. */
const PEEK = {
  /** The outer line, dark so the sheet reads on a light wallpaper. */
  outline: "#0f1e2c66",
  /** The inner line, the lit edge of the glass. */
  edge: "#ffffffb3",
  /** The sheet itself: barely there. */
  fill: "#ffffff14",
} as const;

/**
 * The socket the shell connects to. Kept apart from ShojiWM's default one,
 * which its own sample configuration claims for workspaces.
 */
export const SHELL_SOCKET = defaultSocketPath().replace(
  /\/shojiwm-([^/]+)\.sock$/,
  "/paravent-$1.sock",
);

function numberOf(value: MaybeSignal<number>): number {
  return isSignal<number>(value) ? value() : value;
}

export const nightLight = signal(0);

export interface Peek {
  /** The output composition while peeking, or null. */
  compose(output: OutputInfo): CompositionRenderable | null;
  /** Pushes an event to the shell (its socket's clients). */
  tell(event: string, payload: unknown): void;
  openTitleMenu(window: WaylandWindow): void;
}

export function createPeek(
  manager: FloatingWindowManager,
  switcher: import("./alt-tab").AltTab,
  applyInput: (params: unknown) => boolean,
): Peek {
  const peeking = signal(false);

  const server = createIpcServer(SHELL_SOCKET);
  const layoutState = computed(() => ({
    tiling: manager.tiling(),
    workspace: manager.desktop(),
    occupied: manager.occupiedDesktops(),
    outputs: manager.workspaceOutputs(),
    owners: manager.workspaceOwners(),
  }));
  function reportLayout() {
    const state = layoutState.peek();
    server.broadcast(
      "layout",
      manager.desktopsEnabled
        ? state
        : { ...state, workspace: null, outputs: {}, owners: {} },
    );
  }
  const stopReporting = layoutState.subscribe(reportLayout);

  /**
   * The settings the shell sent last, by method, kept through a reload. The
   * shell sends them again only once it has reconnected to the new socket:
   * until then the new configuration would draw with its defaults (the
   * theme, the glass, the corners, tabs everywhere) whatever the user chose.
   */
  const settings = new Map<string, unknown>();
  let firstSession = true;
  server.handle("saveSession", () => manager.saveSession());
  server.handle("startSession", (params) => {
    if (!firstSession) return [];
    firstSession = false;
    return manager.startSession(params);
  });
  const SETTINGS_STATE = "desktop.shell-settings";
  /** Every handler of a setting, to replay the kept ones on a reload. */
  const appliers = new Map<string, (params: unknown) => unknown>();
  function setting(method: string, apply: (params: unknown) => unknown): void {
    appliers.set(method, apply);
    server.handle(method, (params) => {
      // Last received last: replayed in the order the shell sent them.
      settings.delete(method);
      settings.set(method, params);
      return apply(params);
    });
  }

  // On a reload, close the socket and the shell's connection: the shell
  // then connects to the new configuration's socket and sends its settings
  // again. Left open, the old connection was read by no one.
  COMPOSITOR.onDisable((event) => {
    if (event.isReloading) {
      event.persist(SETTINGS_STATE, [...settings]);
    }
    stopReporting();
    server.close();
  });
  COMPOSITOR.onEnable((event) => {
    if (!event.isReloading) {
      return;
    }
    const kept = event.restore<[string, unknown][]>(SETTINGS_STATE) ?? [];
    firstSession = false;
    for (const [method, params] of kept) {
      const apply = appliers.get(method);
      // A setting the new configuration no longer knows is dropped; one the
      // shell has sent again already is newer.
      if (apply && !settings.has(method)) {
        settings.set(method, params);
        apply(params);
      }
    }
  });
  // The GlobalShortcuts portal service binds its keys over this socket too.
  // Not a kept setting: a key bound before the service reconnects would
  // swallow its presses with no one to tell.
  serveShortcuts(server);
  server.handle("peek", (params) => {
    const on =
      typeof params === "object" &&
      params !== null &&
      (params as { on?: unknown }).on === true;
    peeking.set(on);
    return on;
  });
  setting("animations", (params) => {
    const on =
      typeof params !== "object" ||
      params === null ||
      (params as { on?: unknown }).on !== false;
    setAnimations(on);
    if (typeof params === "object" && params !== null) {
      setMotionProfile((params as { profiles?: unknown }).profiles);
    }
    return on;
  });
  setting("glass", (params) => {
    const value =
      typeof params === "object" && params !== null
        ? Number((params as { level?: unknown }).level)
        : NaN;
    setGlassLevel(value);
    if (typeof params === "object" && params !== null) {
      const choice = params as { colour?: unknown; strength?: unknown };
      setGlassColour(choice.colour, choice.strength);
    }
    return true;
  });
  setting("input", applyInput);
  setting("layout", (params) => {
    if (!params || typeof params !== "object") return false;
    const layout = params as {
      tiling?: unknown;
      workspaces?: unknown;
      primaryScreen?: unknown;
      colors?: unknown;
      innerGap?: unknown;
      outerGap?: unknown;
      focusFollowsMouse?: unknown;
    };
    const tiled = layout.tiling === true;
    const workspaces = tiled || layout.workspaces === true;
    manager.primaryScreen =
      typeof layout.primaryScreen === "string" ? layout.primaryScreen : "";
    setTilingColors(layout.colors);
    const gap = (value: unknown) =>
      typeof value === "number" && Number.isInteger(value)
        ? Math.min(64, Math.max(0, value))
        : 4;
    manager.setTilingGaps(gap(layout.innerGap), gap(layout.outerGap));
    manager.focusFollowsMouse = layout.focusFollowsMouse !== false;
    if (workspaces && !manager.desktopsEnabled) switcher.enableDesktops(true);
    if (manager.tiling.peek() !== tiled) manager.setTiling(tiled);
    if (!workspaces && manager.desktopsEnabled) switcher.enableDesktops(false);
    reportLayout();
    return true;
  });
  server.handle("stepWorkspace", (params) => {
    if (!params || typeof params !== "object") return false;
    const { steps, output } = params as Record<string, unknown>;
    if (
      !manager.desktopsEnabled ||
      typeof output !== "string" ||
      typeof steps !== "number" ||
      !Number.isSafeInteger(steps)
    )
      return false;
    manager.stepWorkspace(steps % DESKTOP_COUNT, output);
    return true;
  });
  server.handle("selectWorkspace", (params) => {
    if (!params || typeof params !== "object") return false;
    const { index, output } = params as Record<string, unknown>;
    if (
      !manager.desktopsEnabled ||
      typeof output !== "string" ||
      typeof index !== "number" ||
      !Number.isInteger(index) ||
      index < 0 ||
      index >= DESKTOP_COUNT
    )
      return false;
    manager.selectDesktop(index, output);
    return true;
  });
  server.handle("cancelResize", () => {
    manager.cancelTilingResize();
    return true;
  });
  setting("flip3D", (enabled) => {
    switcher.enableFlip(enabled === true);
    return true;
  });
  setting("altTabCurrentWorkspaceOnly", (enabled) => {
    switcher.setCurrentWorkspaceOnly(enabled === true);
    return true;
  });
  setting("locatePointer", (enabled) => {
    enableLocator(enabled === true);
    return true;
  });
  setting("nightLight", (level) => {
    nightLight.set(level === 1 || level === 2 || level === 3 ? level : 0);
    return true;
  });
  setting("theme", (params) => setTheme(params));
  setting("corners", (params) => {
    setSquareCorners(
      typeof params === "object" &&
        params !== null &&
        (params as { square?: unknown }).square === true,
    );
    return true;
  });
  setting("placement", (params) => {
    manager.setPlacement(params);
    return true;
  });
  setting("tabs", (params) => {
    setTabSettings(params);
    return true;
  });
  setting("programs", (params) => {
    setPrograms(params);
    return true;
  });
  server.handle("screens", () => screens());
  server.handle("project", project);
  setting("projectionShortcut", (enabled) => {
    COMPOSITOR.key.bind(
      "projection",
      enabled === true ? "Super+P" : "VoidSymbol",
      () => {
        COMPOSITOR.process.spawn({
          command: "paravent-shell msg controlpanel openPage display",
        });
      },
    );
    return true;
  });
  setting("display", (params) => {
    const { choices, profiles } =
      typeof params === "object" && params !== null
        ? (params as { choices?: unknown; profiles?: unknown })
        : {};
    setDisplayChoices(
      typeof choices === "object" && choices !== null
        ? (choices as Record<string, DisplayChoice>)
        : {},
      profiles,
    );
    return true;
  });
  // The window under the pointer in the taskbar's thumbnails, by its
  // ext_foreign_toplevel_list identifier; null for none (highlight.ts).
  server.handle("highlight", (params) => {
    const window =
      typeof params === "object" && params !== null
        ? (params as { window?: unknown }).window
        : null;
    return setHighlight(
      typeof window === "string" ? window : null,
      manager.recentWindows(),
    );
  });
  let effects = true;
  setting("windowEffects", (enabled) => {
    effects = enabled === true;
    if (!effects) {
      for (const window of manager.openWindows()) {
        window.state[WIN_TOP].set(false);
        window.state[WIN_OPACITY].set(1);
      }
    }
    return true;
  });
  server.handle("windowEffect", (params) => {
    if (!effects || !params || typeof params !== "object") return false;
    const { window: id, value } = params as Record<string, unknown>;
    if (typeof id !== "string") return false;
    const target = windowByIdentifier(id, manager.openWindows());
    if (!target) return false;
    if (typeof value === "boolean") target.state[WIN_TOP].set(value);
    else if (
      typeof value === "number" &&
      Number.isInteger(value) &&
      value >= 30 &&
      value <= 100
    )
      target.state[WIN_OPACITY].set(value / 100);
    else return false;
    return true;
  });
  server.handle("terminate", (params) =>
    terminate(params, () => manager.openWindows()),
  );
  function shownTab(window: WaylandWindow): WaylandWindow {
    return manager.windowById(manager.groups.activeOf(window.id)) ?? window;
  }

  function titleMenuState(window: WaylandWindow) {
    const shown = shownTab(window);
    const tiled = shown.state[WIN_TILED].peek();
    const resizable = window.isResizable.peek();
    const maximized = shown.state[WIN_MAXIMIZED].peek();
    return {
      tiled,
      canFloat: manager.canToggleTilingFloat(window),
      canMove: manager.tiling.peek() ? tiled : resizable,
      canMaximize: !tiled && resizable && !maximized,
      canRestore:
        !tiled && (maximized || shown.state[WIN_SNAPPED].peek() !== null),
    };
  }

  server.handle("windowMenuAction", (params) => {
    if (!params || typeof params !== "object") return false;
    const { window: id, action } = params as Record<string, unknown>;
    if (typeof id !== "string") return false;
    const window = windowByIdentifier(id, manager.openWindows());
    if (!window) return false;
    // A hidden tab keeps its own rectangle. Use the visible member to test
    // placement, then show the named tab before applying the placement.
    const state = titleMenuState(window);
    if (action === "close") window.close();
    else if (action === "minimize") manager.setMinimized(window, true);
    else if (action === "float" && state.canFloat) {
      manager.activate(window);
      manager.toggleTilingFloat(window);
    } else if (action === "maximize" && state.canMaximize) {
      manager.activate(window);
      manager.setMaximized(window, true);
    } else if (action === "restore" && state.canRestore) {
      manager.activate(window);
      manager.restore(window);
    } else if ((action === "left" || action === "right") && state.canMove) {
      manager.activate(window);
      if (state.tiled) {
        manager.navigateTiles(
          action === "left" ? "Left" : "Right",
          true,
          window,
        );
      } else {
        manager.snap(window, action);
      }
    } else return false;
    return true;
  });
  server.handle("show-desktop", () => {
    // The desktop is what the pointer was peeking at; show it for real.
    peeking.set(false);
    manager.toggleShowDesktop();
    return true;
  });

  /** The outline of one window, in output coordinates. */
  function sheet(
    output: OutputInfo,
    window: WaylandWindow,
  ): CompositionRenderable | null {
    const rect = window.state[WIN_RECT]();
    const x = Math.round(numberOf(rect.x) - output.position.x);
    const y = Math.round(numberOf(rect.y) - output.position.y);
    const width = Math.round(numberOf(rect.width));
    const height = Math.round(numberOf(rect.height));
    if (width < 4 || height < 4) {
      return null;
    }

    const line = (color: string, inset: number): CompositionRenderable[] => [
      <Solid
        color={color}
        x={x + inset}
        y={y + inset}
        width={width - inset * 2}
        height={1}
      />,
      <Solid
        color={color}
        x={x + inset}
        y={y + height - inset - 1}
        width={width - inset * 2}
        height={1}
      />,
      <Solid
        color={color}
        x={x + inset}
        y={y + inset + 1}
        width={1}
        height={height - inset * 2 - 2}
      />,
      <Solid
        color={color}
        x={x + width - inset - 1}
        y={y + inset + 1}
        width={1}
        height={height - inset * 2 - 2}
      />,
    ];

    return (
      <>
        <Solid
          color={PEEK.fill}
          x={x + 2}
          y={y + 2}
          width={width - 4}
          height={height - 4}
        />
        {line(PEEK.outline, 0)}
        {line(PEEK.edge, 1)}
      </>
    );
  }

  function compose(output: OutputInfo): CompositionRenderable | null {
    if (!peeking()) {
      return null;
    }

    const windows = manager
      .recentWindows()
      .filter(
        (window) =>
          !window.state[WIN_MINIMIZED]() &&
          !window.state[WIN_FULLSCREEN]() &&
          (window.output() ?? output.name) === output.name,
      )
      // Back to front, so a front sheet's edge lies over the one behind it.
      .reverse();

    return (
      <>
        <Layers layers={["background", "bottom"]} />
        {windows.map((window) => sheet(output, window))}
        <Layers layers={["top", "overlay"]} />
        <LayerPopups />
      </>
    );
  }

  return {
    compose,
    tell(event, payload) {
      server.broadcast(event, payload);
    },
    openTitleMenu(window) {
      const id = window.foreignToplevelId();
      const cursor = COMPOSITOR.cursor.getPosition();
      if (!id || !cursor?.outputName) return;
      const output = COMPOSITOR.output.current[cursor.outputName];
      if (!output) return;
      server.broadcast("title-menu", {
        window: id,
        output: output.name,
        x: cursor.x - output.position.x,
        y: cursor.y - output.position.y,
        ...titleMenuState(window),
      });
    },
  };
}
