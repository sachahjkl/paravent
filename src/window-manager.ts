/**
 * The window manager for Desktop and Tiling.
 *
 * The manager owns the frame rectangle, places new
 * windows, and answers the move, resize, maximise, minimise, fullscreen and
 * activate requests that come from the title bar, from a keybinding, or from
 * the taskbar through wlr-foreign-toplevel.
 */

import {
  COMPOSITOR,
  animationVariable,
  computed,
  createPollForEachOutput,
  createWindowStack,
  createWindowState,
  cubicBezier,
  read,
  signal,
  type PointerMoveEvent,
  type InputGrab,
  type ReadonlySignal,
  type Signal,
  type WaylandWindow,
  type WindowActivateRequestEvent,
  type WindowFullscreenRequestEvent,
  type WindowMaximizeRequestEvent,
  type WindowMinimizeRequestEvent,
  type WindowMoveEvent,
  type WindowResizeEvent,
} from "shoji_wm";
import type {
  ManagedWindowRect,
  WindowDecorationState,
  WindowSizeConstraints,
} from "shoji_wm/types";
import {
  type MotionEvent,
  type MotionTransition,
  setMotionMode,
  windowMotion,
} from "./motion";
import {
  canGroup,
  opensAsTab,
  GROUPS,
  stripLayout,
  tabAt,
  type DropTarget,
  type GroupSnapshot,
} from "./groups";
import { frameMetrics, I3_DESKTOP_METRICS, tilingMode } from "./themes/choice";
import { cell, columnAt, Shake } from "./placement";
import {
  hasVirtualOutputPolicy,
  matchingVirtualOutput,
  virtualOutputPolicies,
} from "./virtual-outputs";
import {
  SHELL_APP_ID,
  TilingLayout,
  requiresFloating,
  type Container,
  type TilingSnapshot,
} from "./tiling";
import {
  directionAxis,
  neighbour,
  type Axis,
  type Direction,
} from "./tiling-layout";
import {
  assignWorkspaces,
  isDesktopIndex,
  occupiedFromMask,
  selectWorkspace,
  wrapDesktop,
} from "./workspaces";

export { DESKTOP_COUNT } from "./workspaces";

export const WIN_DESKTOP = createWindowState<number>("desktop", { default: 0 });
export const WIN_TILED = createWindowState<boolean>("tiled", {
  default: false,
});
const ALL_EDGES = 15;
export const WIN_RESIZE_EDGES = createWindowState<number>("resizeEdges", {
  default: ALL_EDGES,
});
export const WIN_WORKSPACE_EXIT = createWindowState<boolean>("workspaceExit", {
  default: false,
});

/** The frame rectangle of a window: the chrome, not the client surface. */
export const WIN_RECT = createWindowState<ManagedWindowRect>("rect", {
  default: (window) => window.rect,
});
/** Where an unmaximised window goes back to. */
export const WIN_RESTORE_RECT = createWindowState<ManagedWindowRect | null>(
  "restoreRect",
  { default: null },
);
/** Where an unfullscreened window goes back to. */
export const WIN_FULLSCREEN_RECT = createWindowState<ManagedWindowRect | null>(
  "fullscreenRestoreRect",
  { default: null },
);
/** The side the window is snapped to with Aero Snap, or null. */
type Placement = "left" | "right" | "cell";
export const WIN_SNAPPED = createWindowState<Placement | null>("snapped", {
  default: null,
});
export const WIN_TOP = createWindowState<boolean>("alwaysOnTop", {
  default: false,
});
export const WIN_OPACITY = createWindowState<number>("opacity", {
  default: 1,
});
export const WIN_MINIMIZED = createWindowState<boolean>("minimized", {
  default: false,
});
export const WIN_MAXIMIZED = createWindowState<boolean>("maximized", {
  default: false,
});
export const WIN_FULLSCREEN = createWindowState<boolean>("fullscreen", {
  default: false,
});
/** `true` once the manager has given the window its first rectangle. */
export const WIN_PLACED = createWindowState<boolean>("placed", {
  default: false,
});

const TRANSITION = animationVariable("paravent.window");
/**
 * How long after a configuration reload, on an output's frames, a kept
 * window may take to come back. The first frame brings them all; the margin
 * covers a slow first frame.
 */
const RESTORE_GRACE_MS = 500;

/** Two presses this close together, in milliseconds, are a double click. */
const DOUBLE_CLICK_MS = 400;
/** How far a press may move and still count as a click, in logical pixels. */
const CLICK_SLACK_PX = 4;
/** How close to an edge the pointer must be for Aero Snap, in logical px. */
const SNAP_EDGE_PX = 8;
/** How far a pressed tab moves before it is dragged rather than clicked. */
const TAB_DRAG_PX = 6;
/** Where a tab taken out with the keyboard goes, from its group's place. */
const DETACH_OFFSET_PX = 32;

/** Where a dragged window would land. */
export type SnapZoneKind = "maximize" | Placement;

export interface SnapZone {
  kind: SnapZoneKind;
  outputName: string;
  rect: Rect;
}

/** How far each new window is placed below and right of the previous one. */
const CASCADE_STEP = 26;
/** How many cascade steps before the placement returns to the first slot. */
const CASCADE_SLOTS = 8;

function clamp(value: number, min: number, max: number): number {
  return Math.min(Math.max(value, min), max);
}

/** A rectangle of plain numbers. */
export interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}

interface VisualState {
  rect: Rect;
  opacity: number;
}

interface VisualTransition {
  from: VisualState;
  to: VisualState;
}

type TileGesture =
  | {
      kind: "move";
      id: string;
      tab: string | null;
      detached: boolean;
      previous: [string, Rect | undefined][];
    }
  | { kind: "resize"; id: string; axis: Axis; apply: (delta: number) => void };

function snapshotRect(rect: ManagedWindowRect): Rect {
  return {
    x: read(rect.x),
    y: read(rect.y),
    width: read(rect.width),
    height: read(rect.height),
  };
}

function sameRect(first: Rect, second: Rect | undefined): boolean {
  return (
    second !== undefined &&
    first.x === second.x &&
    first.y === second.y &&
    first.width === second.width &&
    first.height === second.height
  );
}

/**
 * `true` while the client draws its own title bar. Such a window is shown
 * bare: adding our frame to it would give it two title bars.
 */
export function usesClientDecorationState(
  decoration: WindowDecorationState,
): boolean {
  return (
    decoration.mode === "client" &&
    !(
      decoration.clientPreference === "server" &&
      decoration.configuredMode === "server"
    )
  );
}

/** `usesClientDecorationState` for the current, non-reactive value. */
export function usesClientDecoration(window: WaylandWindow): boolean {
  return usesClientDecorationState(window.decoration.peek());
}

/**
 * A client-decorated window gets a tab strip of ours over its own title bar
 * while it is in a group: its tabs need a place, and its title bar has none.
 */
export function hasTabStrip(id: string): boolean {
  return GROUPS.membersPeek(id).length > 1;
}

export function frameCaption(window: WaylandWindow): number {
  const metrics = frameMetrics();
  return window.state[WIN_MAXIMIZED].peek() && !usesClientDecoration(window)
    ? metrics.captionMaximized
    : metrics.caption;
}

/** What the frame adds to the client surface, per axis. */
export function frameExtra(window: WaylandWindow): {
  width: number;
  height: number;
} {
  if (usesClientDecoration(window)) {
    // Its own title bar; in a group, our tab strip over it (themes/frames.tsx).
    return {
      width: 0,
      height: hasTabStrip(window.id) ? frameMetrics().caption : 0,
    };
  }
  // The theme's frame: its border on both sides, its caption and its bottom
  // border.
  const m = frameMetrics();
  return { width: 2 * m.border, height: m.caption + m.border };
}

/** The frame rectangle a window would have at the size the client chose. */
export function naturalRect(window: WaylandWindow): Rect {
  const client = window.position;
  const extra = frameExtra(window);
  // The left, right and bottom insets are equal; the rest of the height is
  // the caption bar on top.
  const sideInset = extra.width / 2;
  return {
    x: client.x - sideInset,
    y: client.y - (extra.height - sideInset),
    width: client.width + extra.width,
    height: client.height + extra.height,
  };
}

function maxSize(
  constraints: WindowSizeConstraints,
  axis: "width" | "height",
  extra: number,
): number {
  const max = constraints.max?.[axis];
  return max && max > 0 ? max + extra : Number.POSITIVE_INFINITY;
}

/** A tab dragged by the move of its frame (FloatingWindowManager.moveTab). */
interface TabDrag {
  tab: WaylandWindow;
  /** Out of its group, following the pointer. */
  detached: boolean;
  /** Where the pointer holds it, from its top left corner. */
  grabX: number;
  grabY: number;
}

/** A window's state as kept across a configuration reload. */
interface WindowSnapshot {
  desktop: number;
  rect: Rect;
  restoreRect: Rect | null;
  fullscreenRect: Rect | null;
  snapped: Placement | null;
  minimized: boolean;
  maximized: boolean;
  fullscreen: boolean;
  tiled: boolean;
}

interface DesktopPlacement {
  output?: string;
  rect: Rect;
  restoreRect: Rect | null;
  snapped: Placement | null;
  maximized: boolean;
}

interface SavedWindow extends Rect {
  app: string;
  output: string;
  desktop: number;
  group: number;
  order: number;
  active: boolean;
}

/**
 * What the manager keeps across a configuration reload (Super+Shift+R): a
 * reload starts the configuration afresh, and the windows, open all along,
 * come back through onOpen as if new.
 */
export interface ManagerSnapshot {
  desktopsEnabled: boolean;
  workspaceOutputs: Record<string, number>;
  workspaceOwners: Record<string, string>;
  workspaceAreas: [number, Rect][];
  tiling: boolean;
  tileLayout: TilingSnapshot;
  tilingGaps: TilingLayout["gaps"];
  desktopPlacement: [string, DesktopPlacement][];
  tilingFloating: [string, Rect][];
  windows: Record<string, WindowSnapshot>;
  focused: string | null;
  /** Window ids, back to front. */
  stack: string[];
  mru: string[];
  groups: GroupSnapshot[];
  lastPlace: [string, { output: string; rect: Rect }][];
  hiddenByShowDesktop: [number, string[]][];
  currentOutput: string | null;
}

function keptRect(rect: ManagedWindowRect | null): Rect | null {
  return rect ? snapshotRect(rect) : null;
}

export class FloatingWindowManager {
  private readonly stack = createWindowStack();
  /**
   * The stack's windows, front first: made again when the stack changes,
   * read by each step of a drag (dropAt).
   */
  private readonly stackOrder = signal<WaylandWindow[]>([]);
  private readonly frontToBack = computed(() =>
    [...this.stackOrder()].sort((a, b) => this.layer(b) - this.layer(a)),
  );
  private readonly windowsById = new Map<string, WaylandWindow>();
  private readonly virtualOutputAreas = signal<ReadonlyMap<string, Rect>>(
    new Map(),
  );
  /**
   * After a configuration reload, until every window kept has come back or
   * the first frames after it have passed (endRestoring): their states, the
   * stack and the groups as they were, and the window that had the keyboard.
   */
  private restoring: {
    windows: Map<string, WindowSnapshot>;
    stack: string[];
    groups: GroupSnapshot[];
    focus: string | null;
  } | null = null;
  /** Window ids, most recently focused first. Drives Alt+Tab. */
  private mru: string[] = [];
  /**
   * The window chosen to take the keyboard when a closing window goes. It is
   * chosen when the close starts; the compositor can hand the keyboard to
   * the window under the pointer before the close animation ends.
   */
  private readonly afterClose = new Map<string, string>();
  private cascade = 0;
  /**
   * Where each program's last window was when it closed, by app id, with
   * the screen it was on. The next window of that program opens at that
   * place when none of its windows is open, as programs reopen where they
   * were on Windows, but on the screen the user is on: a program called up
   * by a key (Papier) comes where the user looks. Programs that make a new
   * window each time they show stay in place instead of walking along the
   * cascade.
   */
  private lastPlace = new Map<string, { output: string; rect: Rect }>();
  /**
   * The key of a program's kept place: its app id. The desktop shell's
   * windows (the Control Panel, Run, Properties) share one app id, so each
   * of them is kept by its title too: Run must not open where the Control
   * Panel was.
   */
  private placeKey(window: WaylandWindow, appId: string): string {
    return appId === SHELL_APP_ID
      ? `${appId}\t${window.title.peek() ?? ""}`
      : appId;
  }
  /**
   * Each window's app id, read while it lives: a window whose client has
   * gone has none any more when it closes.
   */
  private appIds = new Map<string, string>();
  /**
   * Windows whose close has started: they stay in windowsById until their
   * close animation ends, but no longer hold their program's place.
   */
  private closing = new Set<string>();
  private currentOutput: string | undefined;
  public primaryScreen = "";
  public focusFollowsMouse = true;
  private pointerWindow?: string;
  /** Windows that "show desktop" minimised, so the next call restores them. */
  private hiddenByShowDesktop = new Map<number, string[]>();
  /**
   * The window being dragged, and the rectangle its drag started from.
   * `base` stays null for a maximised window until the pointer moves past
   * a click: a click on its caption bar leaves it maximised.
   */
  private moveDrag: { id: string; base: Rect | null; shake: Shake } | null =
    null;
  private corners = true;
  private columns = [5, 5, 5];
  private suggestions = false;
  public suggest?: (
    source: WaylandWindow,
    side: "left" | "right",
    output: string,
  ) => void;
  private shake = false;
  private moveBetweenOutputs = true;

  public setPlacement(params: unknown): void {
    if (!params || typeof params !== "object") return;
    const options = params as Record<string, unknown>;
    this.corners = options.corners !== false;
    this.suggestions = options.suggestions === true;
    const count = Number(options.columns);
    const length = [0, 2, 3, 4, 5].includes(count) ? count : 3;
    const weights = Array.isArray(options.weights) ? options.weights : [];
    this.columns = Array.from({ length }, (_, i) => {
      const w = weights[i];
      return Number.isInteger(w) && w >= 1 && w <= 10 ? w : 5;
    });
    this.shake = options.shake === true;
    this.moveBetweenOutputs = options.move !== false;
    this.bindOutputKeys();
  }

  private bindOutputKeys(): void {
    const tiling = this.tiling.peek();
    for (const [direction, step] of [
      ["Left", -1],
      ["Right", 1],
    ] as const) {
      COMPOSITOR.key.bind(
        "window-to-" + direction.toLowerCase() + "-output",
        tiling || this.moveBetweenOutputs
          ? "Super+Shift+" + direction
          : "VoidSymbol",
        () => {
          if (this.tiling.peek()) {
            this.navigateTiles(direction, true);
            return;
          }
          const window = this.focusedWindow();
          if (window) this.moveToOutput(window, step);
        },
      );
    }
  }
  /** The last caption press that neither moved nor dragged the window. */
  private lastCaptionClick: {
    id: string;
    at: number;
    x: number;
    y: number;
  } | null = null;
  /** The window whose current drag is ignored (a double click started it). */
  private suppressedDragId: string | null = null;
  /**
   * Where the window would land if the drag ended now, for the preview the
   * composition draws. `null` while no edge is touched.
   */
  public readonly snapPreview: Signal<SnapZone | null> =
    signal<SnapZone | null>(null);
  /** Windows shown as tabs of one frame (groups.ts). */
  public readonly groups = GROUPS;
  /** The tab last pressed, until the move its press starts takes it. */
  private tabPress: string | null = null;
  /** The move of a frame that drags one of its tabs. */
  private tabDrag: TabDrag | null = null;

  // ----- queries ----------------------------------------------------------

  /** Put the window in front, and keep `frontToBack`. */
  private raise(window: WaylandWindow): void {
    if (this.stack.front() === window) {
      return;
    }
    this.stack.raise(window);
    this.restack();
  }

  private restack(): void {
    this.stackOrder.set([...this.stack.windows()].reverse());
  }

  private layer(window: WaylandWindow): number {
    if (window.state[WIN_TOP]()) return 1_000_000_000;
    return this.tiling() && !window.state[WIN_TILED]() ? 250_000_000 : 0;
  }

  /** Stacking order of one window; higher is in front. */
  public zIndex(window: WaylandWindow): ReadonlySignal<number> {
    const rank = this.stack.zIndex(window);
    return computed(
      () =>
        rank() +
        this.layer(window) -
        (window.state[WIN_WORKSPACE_EXIT]() ? 500_000_000 : 0),
    );
  }

  /** Most recently focused first. Hidden tabs are reached through their group. */
  public recentWindows(
    desktop: number | "all" = this.desktop.peek(),
  ): WaylandWindow[] {
    const windows: WaylandWindow[] = [];
    for (const id of this.mru) {
      const window = this.windowsById.get(id);
      if (
        window &&
        !this.closing.has(id) &&
        (desktop === "all" || window.state[WIN_DESKTOP].peek() === desktop) &&
        !this.groups.isAwayPeek(id)
      ) {
        windows.push(window);
      }
    }
    return windows;
  }

  public readonly desktop = signal(0);
  private readonly occupiedMask = signal(0);
  private readonly outputWorkspaces = signal<Record<string, number>>({});
  private readonly lastWorkspaceOutput = new Map<number, string>();
  private readonly workspaceAreas = new Map<number, Rect>();
  public readonly workspaceOutputs = computed(() => this.outputWorkspaces());
  private readonly visibleWorkspaces = computed(
    () => new Set(Object.values(this.outputWorkspaces())),
  );
  private readonly occupiedOwners = signal<Record<string, string>>({});
  public readonly workspaceOwners = computed(() => this.occupiedOwners());

  public isWorkspaceVisible(desktop: number): boolean {
    return this.visibleWorkspaces().has(desktop) || !this.desktopsEnabled;
  }

  public workspaceOn(output: string | undefined): number {
    const assignments = this.workspaceOutputs();
    return output !== undefined && Object.hasOwn(assignments, output)
      ? assignments[output]
      : 0;
  }

  private workspaceOutput(desktop: number): string | undefined {
    return this.occupiedOwners.peek()[desktop];
  }

  public occupiedDesktops(): number[] {
    return occupiedFromMask(this.occupiedMask());
  }

  private updateOccupiedDesktops(): void {
    let mask = 0;
    for (const [id, window] of this.windowsById) {
      if (!this.closing.has(id)) mask |= 1 << window.state[WIN_DESKTOP].peek();
    }
    for (const window of this.restoring?.windows.values() ?? []) {
      mask |= 1 << window.desktop;
    }
    this.occupiedMask.set(mask);
    this.publishWorkspaceOwners();
  }

  private publishWorkspaceOwners(): void {
    const owners = new Map<number, string>();
    for (const [output, desktop] of Object.entries(
      this.outputWorkspaces.peek(),
    ))
      owners.set(desktop, output);
    for (const desktop of occupiedFromMask(this.occupiedMask.peek())) {
      const output = this.lastWorkspaceOutput.get(desktop);
      if (output && !owners.has(desktop)) owners.set(desktop, output);
    }
    const previous = this.occupiedOwners.peek();
    if (
      owners.size !== Object.keys(previous).length ||
      [...owners].some(([desktop, output]) => previous[desktop] !== output)
    )
      this.occupiedOwners.set(Object.fromEntries(owners));
  }

  public readonly tiling = tilingMode;
  private workspacesEnabled = false;
  public get desktopsEnabled(): boolean {
    return this.workspacesEnabled;
  }
  public set desktopsEnabled(enabled: boolean) {
    if (enabled === this.workspacesEnabled || (!enabled && this.tiling.peek()))
      return;
    this.workspacesEnabled = enabled;
    if (!enabled) {
      this.mergeDesktops();
      return;
    }
    this.syncWorkspaceOutputs();
    for (const window of this.openWindows()) {
      const root = this.transientRoot(window);
      const active = this.windowById(this.groups.activeOf(root.id)) ?? root;
      window.state[WIN_DESKTOP].set(
        this.workspaceOn(this.physicalOutput(active)),
      );
    }
    this.updateOccupiedDesktops();
  }
  private readonly tileLayout = new TilingLayout();
  private desktopPlacement = new Map<string, DesktopPlacement>();
  private tilingFloating = new Map<string, Rect>();
  private tileSubscriptions = new Map<string, (() => void)[]>();
  private tileAreas = new Map<string, Rect>();
  private tileOutputs = new Map<string, Rect & { scale: number }>();
  private tileMetrics?: ReturnType<typeof frameMetrics>;
  private visualTransitions = new Map<string, VisualTransition>();
  private dialogParents = new Map<string, Rect>();
  private resizeMode?: { snapshot: TilingSnapshot; grab: InputGrab };
  private tileGesture?: TileGesture;
  private cancelledTileGesture?: string;

  public setTiling(enabled: boolean): void {
    if (enabled === this.tiling.peek()) return;
    this.cancelTilingResize();
    this.cancelTileGesture();
    this.moveDrag = null;
    this.tabDrag = null;
    this.tabPress = null;
    this.suppressedDragId = null;
    this.lastCaptionClick = null;
    this.setSnapPreview(null);
    this.groups.setDrop(null);
    for (const window of this.openWindows()) this.resetVisual(window);
    setMotionMode(enabled);
    if (enabled) {
      this.desktopsEnabled = true;
      for (const window of this.openWindows()) {
        if (window.state[WIN_PLACED].peek()) this.keepDesktopPlacement(window);
      }
      this.tiling.set(true);
      this.bindOutputKeys();
      this.reflowTiles();
      return;
    }
    this.tiling.set(false);
    this.bindOutputKeys();
    for (const window of this.openWindows()) {
      this.restoreDesktopPlacement(window);
    }
    this.desktopPlacement.clear();
    this.tilingFloating.clear();
    this.dialogParents.clear();
    this.tileAreas.clear();
    this.tileOutputs.clear();
  }

  public setTilingGaps(inner: number, outer: number): void {
    const previous = this.tileLayout.gaps;
    const size = (value: number, fallback: number) =>
      Number.isFinite(value) ? clamp(Math.round(value), 0, 64) : fallback;
    const gaps = {
      inner: size(inner, previous.inner),
      outer: size(outer, previous.outer),
    };
    if (gaps.inner === previous.inner && gaps.outer === previous.outer) return;
    this.cancelTilingResize();
    this.cancelTileGesture();
    this.tileLayout.gaps = gaps;
    this.reflowTiles();
  }

  private keepDesktopPlacement(window: WaylandWindow): void {
    const state = window.state;
    const output = this.outputOf(window);
    const area =
      this.workspaceAreas.get(state[WIN_DESKTOP].peek()) ??
      this.workArea(output);
    const relative = (rect: Rect | null): Rect | null =>
      rect && {
        ...rect,
        x: rect.x - (area?.x ?? 0),
        y: rect.y - (area?.y ?? 0),
      };
    const rect = state[WIN_FULLSCREEN].peek()
      ? state[WIN_FULLSCREEN_RECT].peek()
      : state[WIN_RECT].peek();
    this.desktopPlacement.set(window.id, {
      output,
      rect: relative(rect ? snapshotRect(rect) : naturalRect(window))!,
      restoreRect: relative(keptRect(state[WIN_RESTORE_RECT].peek())),
      snapped: state[WIN_SNAPPED].peek(),
      maximized: state[WIN_MAXIMIZED].peek(),
    });
  }

  private restoreDesktopPlacement(window: WaylandWindow): void {
    const state = window.state;
    if (!state[WIN_PLACED].peek()) return;
    const saved = this.desktopPlacement.get(window.id);
    const output = this.outputOf(window);
    const area =
      this.workspaceAreas.get(state[WIN_DESKTOP].peek()) ??
      this.workArea(output);
    const place = (rect: Rect): Rect =>
      area
        ? this.clampToArea(
            { ...rect, x: rect.x + area.x, y: rect.y + area.y },
            area,
          )
        : rect;
    const restore = saved?.restoreRect ? place(saved.restoreRect) : null;
    const rect = saved
      ? saved.maximized && area
        ? area
        : place(saved.rect)
      : this.initialRect(window, output, this.tilingFloating.get(window.id));
    state[WIN_TILED].set(false);
    state[WIN_RESIZE_EDGES].set(ALL_EDGES);
    state[WIN_RESTORE_RECT].set(restore);
    state[WIN_SNAPPED].set(saved?.snapped ?? null);
    this.setClientMaximized(window, saved?.maximized ?? false);
    if (state[WIN_FULLSCREEN].peek()) {
      state[WIN_FULLSCREEN_RECT].set(rect);
      state[WIN_RECT].set(this.outputRect(output) ?? rect);
    } else state[WIN_RECT].set(rect);
  }

  private setClientMaximized(window: WaylandWindow, value: boolean): void {
    if (window.state[WIN_MAXIMIZED].peek() === value) return;
    window.state[WIN_MAXIMIZED].set(value);
    if (value) window.maximize();
    else window.unmaximize();
  }

  private clampToArea(rect: Rect, area: Rect): Rect {
    const width = Math.min(rect.width, area.width);
    const height = Math.min(rect.height, area.height);
    return {
      x: clamp(rect.x, area.x, area.x + area.width - width),
      y: clamp(rect.y, area.y, area.y + area.height - height),
      width,
      height,
    };
  }

  private containerId(window: WaylandWindow): string {
    return this.groups.membersPeek(window.id)[0];
  }

  private requiresFloating(window: WaylandWindow): boolean {
    return requiresFloating(
      window.appId.peek(),
      window.isTransient.peek() || !!window.parentId.peek(),
      window.title.peek(),
    );
  }

  private canTile(members: string[]): boolean {
    return members.every((id) => {
      const tab = this.windowById(id);
      return (
        tab?.isResizable.peek() &&
        !tab.state[WIN_TOP].peek() &&
        !this.requiresFloating(tab)
      );
    });
  }

  private moveGroup(
    window: WaylandWindow,
    desktop: number,
    output: string | undefined,
    moveFrame = true,
  ): void {
    const root = this.transientRoot(window);
    const sourceOutput = this.outputOf(root);
    const source =
      this.workspaceAreas.get(root.state[WIN_DESKTOP].peek()) ??
      this.workArea(sourceOutput);
    const owner = this.workspaceOutput(desktop);
    const target =
      (owner ? this.workspaceAreas.get(desktop) : undefined) ??
      this.workArea(output);
    if (this.desktopsEnabled && output && !owner)
      this.lastWorkspaceOutput.set(desktop, output);
    if (target && this.desktopsEnabled && !owner)
      this.workspaceAreas.set(desktop, target);
    const moving = new Set(this.groups.membersPeek(root.id));
    for (const other of this.openWindows()) {
      let id: string | undefined = other.id;
      const visited = new Set<string>();
      while (id && !visited.has(id)) {
        if (moving.has(id)) {
          if (source && target && !sameRect(source, target)) {
            this.relocateWindow(
              other,
              source,
              target,
              output,
              moveFrame || !moving.has(other.id),
            );
          }
          other.state[WIN_DESKTOP].set(desktop);
          this.resetVisual(other);
          break;
        }
        visited.add(id);
        id = this.windowById(id)?.parentId.peek();
      }
    }
    this.updateOccupiedDesktops();
  }

  private relocateWindow(
    window: WaylandWindow,
    source: Rect,
    target: Rect,
    output: string | undefined,
    moveFrame = true,
  ): void {
    const state = window.state;
    const place = (rect: Rect): Rect =>
      this.clampToArea(
        {
          ...rect,
          x: target.x + rect.x - source.x,
          y: target.y + rect.y - source.y,
        },
        target,
      );
    const saved = this.desktopPlacement.get(window.id);
    if (saved) this.desktopPlacement.set(window.id, { ...saved, output });
    const floating = this.tilingFloating.get(window.id);
    if (floating) this.tilingFloating.set(window.id, place(floating));
    this.dialogParents.delete(window.id);
    if (state[WIN_TILED].peek()) return;
    const restore = keptRect(state[WIN_RESTORE_RECT].peek());
    if (restore) state[WIN_RESTORE_RECT].set(place(restore));
    const fullscreen = keptRect(state[WIN_FULLSCREEN_RECT].peek());
    if (state[WIN_FULLSCREEN].peek()) {
      if (fullscreen) state[WIN_FULLSCREEN_RECT].set(place(fullscreen));
      this.setFrameRect(window, this.outputRect(output) ?? target);
    } else if (state[WIN_MAXIMIZED].peek()) {
      this.setFrameRect(window, target);
    } else {
      const rect = snapshotRect(state[WIN_RECT].peek());
      this.setFrameRect(
        window,
        moveFrame ? place(rect) : this.clampToArea(rect, target),
      );
    }
  }

  private transientRoot(window: WaylandWindow): WaylandWindow {
    const visited = new Set<string>();
    while (!visited.has(window.id)) {
      visited.add(window.id);
      const parent = window.parentId.peek();
      const next = parent ? this.windowById(parent) : undefined;
      if (!next) return window;
      window = next;
    }
    return window;
  }

  private collectContainers(windows: WaylandWindow[]): Container[] {
    const containers: Container[] = [];
    for (const window of windows) {
      if (!window.state[WIN_PLACED].peek() || this.groups.isAwayPeek(window.id))
        continue;
      const id = this.containerId(window);
      const members = this.groups.membersPeek(window.id);
      const tilable = this.canTile(members);
      if (!tilable && !this.tileLayout.hasSlot(id)) continue;
      containers.push({
        id,
        members,
        desktop: window.state[WIN_DESKTOP].peek(),
        minimum: this.tileMinimum(members, this.tileLayout.tiles.get(id)?.rect),
        visible: tilable && !window.state[WIN_MINIMIZED].peek(),
      });
    }
    return containers;
  }

  private tileMinimum(
    members: string[],
    rect?: Rect,
  ): {
    width: number;
    height: number;
  } {
    const minimum = { width: 1, height: 1 };
    for (const member of members) {
      const tab = this.windowById(member);
      if (!tab) continue;
      const extra = frameExtra(tab);
      const constraints = tab.sizeConstraints.peek().min;
      const width = Math.ceil(constraints?.width ?? 1);
      const height = Math.ceil(constraints?.height ?? 1);
      // A thicker frame must not evict an existing tile from its slot.
      minimum.width = Math.max(
        minimum.width,
        width,
        Math.min(width + extra.width, rect?.width ?? Infinity),
      );
      minimum.height = Math.max(
        minimum.height,
        height,
        Math.min(height + extra.height, rect?.height ?? Infinity),
      );
    }
    return minimum;
  }

  private updateTileResizeMinimums(window: WaylandWindow): void {
    // Appearance changes leave the layout alone. Refresh its limits before resizing.
    this.tileLayout.updateResizeMinimums(
      window.state[WIN_DESKTOP].peek(),
      (members, rect) => this.tileMinimum(members, rect),
    );
  }

  public onLayoutChange(): void {
    const areas = new Map<string, Rect>();
    for (const output of COMPOSITOR.output.outputs) {
      if (!output.resolution || !hasVirtualOutputPolicy(output)) continue;
      areas.set(output.name, {
        ...output.position,
        width: output.resolution.width / output.scale,
        height: output.resolution.height / output.scale,
      });
    }
    const previous = this.virtualOutputAreas.peek();
    const removed = [...previous.keys()].some((name) => !areas.has(name));
    const virtualFocus = removed ? this.focusedWindow() : undefined;
    if (
      areas.size !== previous.size ||
      [...areas].some(([name, area]) => !sameRect(area, previous.get(name)))
    )
      this.virtualOutputAreas.set(areas);
    const focused = this.currentOutput;
    const focusedWindow =
      focused && !this.desktopOutputs().includes(focused)
        ? this.focusedWindow()
        : undefined;
    this.syncWorkspaceOutputs();
    this.reflowTiles(true);
    if (
      virtualFocus &&
      !this.virtualPlacement(virtualFocus) &&
      !this.isWorkspaceVisible(virtualFocus.state[WIN_DESKTOP].peek())
    ) {
      virtualFocus.unfocus();
      this.focusTopWindow();
    } else if (focused && focused !== this.currentOutput && !this.restoring) {
      focusedWindow?.unfocus();
      this.focusTopWindow();
    }
  }

  private reflowTiles(
    onlyIfLayoutChanged = false,
    visit?: { desktop: number; output: string; sameOutput: boolean },
  ): void {
    if (!this.tiling.peek() || this.restoring) return;
    const areas = new Map<string, Rect>();
    const outputs = new Map<string, Rect & { scale: number }>();
    for (const name of this.desktopOutputs()) {
      const area = this.workArea(name);
      if (area && area.width > 0 && area.height > 0) areas.set(name, area);
      const output = COMPOSITOR.output.get(name);
      if (output?.resolution) {
        outputs.set(name, {
          x: output.position.x,
          y: output.position.y,
          width: output.resolution.width,
          height: output.resolution.height,
          scale: output.scale,
        });
      }
    }
    const metrics = frameMetrics();
    const unchanged =
      metrics === this.tileMetrics &&
      areas.size === this.tileAreas.size &&
      outputs.size === this.tileOutputs.size &&
      [...outputs].every(([name, output]) => {
        const previous = this.tileOutputs.get(name);
        return sameRect(output, previous) && output.scale === previous?.scale;
      }) &&
      [...areas].every(([output, area]) =>
        sameRect(area, this.tileAreas.get(output)),
      );
    if (onlyIfLayoutChanged && unchanged) return;
    if (onlyIfLayoutChanged && (this.resizeMode || this.tileGesture)) {
      this.cancelTilingResize();
      this.cancelTileGesture();
    }
    if (visit && unchanged) {
      const { desktop, output, sameOutput } = visit;
      const area = areas.get(output);
      if (area) {
        let windows: WaylandWindow[] | undefined;
        const workspaceWindows = () =>
          (windows ??= this.openWindows().filter(
            (window) => window.state[WIN_DESKTOP].peek() === desktop,
          ));
        if (
          this.tileLayout.visit(desktop, area, sameOutput, () =>
            this.collectContainers(workspaceWindows()),
          )
        ) {
          this.applyTiles(areas, workspaceWindows());
        }
        return;
      }
    }
    const visibleAreas = new Map<number, Rect>();
    for (const [output, desktop] of Object.entries(
      this.outputWorkspaces.peek(),
    )) {
      const area = areas.get(output);
      if (area) visibleAreas.set(desktop, area);
    }
    const windows = this.openWindows();
    this.tileLayout.reconcile(
      this.collectContainers(windows),
      visibleAreas,
      this.mru,
    );
    this.applyTiles(
      areas,
      windows.filter((window) =>
        visibleAreas.has(window.state[WIN_DESKTOP].peek()),
      ),
    );
    this.tileAreas = areas;
    this.tileOutputs = outputs;
    this.tileMetrics = metrics;
  }

  private applyTiles(
    areas: ReadonlyMap<string, Rect>,
    windows: WaylandWindow[],
  ): void {
    const placed = windows.filter((window) => window.state[WIN_PLACED].peek());
    for (const window of placed) this.applyTile(window, areas);
    for (const window of placed) {
      if (window.parentId.peek()) this.placeDialog(window, areas);
    }
  }

  private applyTile(
    window: WaylandWindow,
    areas: ReadonlyMap<string, Rect>,
  ): void {
    const state = window.state;
    const id = this.containerId(window);
    const tile = this.tileLayout.tiles.get(id);
    const wasTiled = state[WIN_TILED].peek();
    const fullscreen = state[WIN_FULLSCREEN].peek();
    const output = this.outputOf(window);
    const floatingRect = keptRect(
      fullscreen ? state[WIN_FULLSCREEN_RECT].peek() : state[WIN_RECT].peek(),
    );
    if (tile) {
      const { rect, edges } = tile;
      state[WIN_RESIZE_EDGES].set(edges);
      if (!wasTiled && floatingRect) {
        this.tilingFloating.set(
          window.id,
          state[WIN_MAXIMIZED].peek() || state[WIN_SNAPPED].peek()
            ? (keptRect(state[WIN_RESTORE_RECT].peek()) ?? floatingRect)
            : floatingRect,
        );
      }
      state[WIN_TILED].set(true);
      this.setClientMaximized(window, false);
      state[WIN_SNAPPED].set(null);
      if (fullscreen) {
        state[WIN_FULLSCREEN_RECT].set(rect);
        this.setFrameRect(window, this.outputRect(output) ?? rect);
      } else {
        const before = snapshotRect(state[WIN_RECT].peek());
        this.setFrameRect(window, rect);
        if (
          wasTiled &&
          !this.tileGesture &&
          this.isWorkspaceVisible(state[WIN_DESKTOP].peek()) &&
          !this.groups.isAwayPeek(window.id) &&
          !sameRect(before, rect)
        ) {
          this.animate(window, "rearrange", before);
        }
      }
    } else if (wasTiled) {
      if (state[WIN_MINIMIZED].peek()) return;
      state[WIN_TILED].set(false);
      state[WIN_RESIZE_EDGES].set(ALL_EDGES);
      const currentOutput = output;
      const area = areas.get(currentOutput ?? "");
      const saved = this.tilingFloating.get(window.id);
      const target = saved
        ? area
          ? this.clampToArea(saved, area)
          : saved
        : this.initialRect(window, currentOutput);
      if (fullscreen) {
        state[WIN_FULLSCREEN_RECT].set(target);
        this.setFrameRect(window, this.outputRect(currentOutput) ?? target);
      } else this.setFrameRect(window, target);
    } else if (floatingRect) {
      this.tilingFloating.set(window.id, floatingRect);
    }
  }

  private setFrameRect(window: WaylandWindow, rect: Rect): void {
    const state = window.state[WIN_RECT];
    const before = snapshotRect(state.peek());
    if (!sameRect(before, rect)) state.set(rect);
  }

  private animate(
    window: WaylandWindow,
    event: MotionEvent,
    previous?: Rect,
    leavingWorkspace = false,
    transition: MotionTransition = windowMotion(event),
  ): void {
    const duration = transition.durationMs;
    if (event === "close") window.setCloseAnimationDuration(duration);
    if (!duration) {
      this.resetVisual(window);
      return;
    }
    const state = window.state;
    const rect = snapshotRect(state[WIN_RECT].peek());
    const progress = window.animation.variable(TRANSITION);
    const exiting =
      event === "minimize" || event === "close" || leavingWorkspace;
    const visible = { rect, opacity: 1 };
    const { originX, originY, scale } = transition;
    const outside = {
      rect: {
        x:
          rect.x + rect.width * (transition.translateX + originX * (1 - scale)),
        y:
          rect.y +
          rect.height * (transition.translateY + originY * (1 - scale)),
        width: rect.width * scale,
        height: rect.height * scale,
      },
      opacity: transition.opacity,
    };
    if (transition.classic) {
      outside.rect.y =
        rect.y + (event === "minimize" || event === "restore" ? 40 : 16);
    }
    if (previous) {
      outside.rect.x += previous.x - rect.x;
      outside.rect.y += previous.y - rect.y;
      outside.rect.width = previous.width * scale;
      outside.rect.height = previous.height * scale;
      if (transition.classic) {
        outside.rect.y = previous.y;
        outside.opacity = 1;
      }
    }
    const interpolate = (first: number, last: number, at: number) =>
      first + (last - first) * at;
    let from = exiting ? visible : outside;
    const running = this.visualTransitions.get(window.id);
    if (running && window.animation.running(TRANSITION)) {
      const at = progress.peek();
      const first = running.from;
      const last = running.to;
      from = {
        rect: {
          x: interpolate(first.rect.x, last.rect.x, at),
          y: interpolate(first.rect.y, last.rect.y, at),
          width: interpolate(first.rect.width, last.rect.width, at),
          height: interpolate(first.rect.height, last.rect.height, at),
        },
        opacity: interpolate(first.opacity, last.opacity, at),
      };
    }
    const to = exiting ? outside : visible;
    const active = { from, to };
    this.visualTransitions.set(window.id, active);
    state[WIN_WORKSPACE_EXIT].set(leavingWorkspace);
    window.transform.origin = { x: 0, y: 0 };
    window.transform.translateX = progress(
      (at) => interpolate(from.rect.x, to.rect.x, at) - rect.x,
    );
    window.transform.translateY = progress(
      (at) => interpolate(from.rect.y, to.rect.y, at) - rect.y,
    );
    window.transform.scaleX = progress(
      (at) =>
        interpolate(from.rect.width, to.rect.width, at) /
        Math.max(1, rect.width),
    );
    window.transform.scaleY = progress(
      (at) =>
        interpolate(from.rect.height, to.rect.height, at) /
        Math.max(1, rect.height),
    );
    window.transform.opacity = progress((at) =>
      clamp(interpolate(from.opacity, to.opacity, at), 0, 1),
    );
    void window.animation
      .start(TRANSITION, {
        from: 0,
        to: 1,
        duration,
        easing: cubicBezier(...transition.curve),
      })
      .then((done) => {
        if (done && this.visualTransitions.get(window.id) === active)
          this.resetVisual(window);
      });
  }

  private resetVisual(window: WaylandWindow): void {
    this.visualTransitions.delete(window.id);
    window.animation.set(TRANSITION, 1);
    window.state[WIN_WORKSPACE_EXIT].set(false);
    window.transform.translateX = 0;
    window.transform.translateY = 0;
    window.transform.scaleX = 1;
    window.transform.scaleY = 1;
    window.transform.opacity = window.state[WIN_MINIMIZED].peek() ? 0 : 1;
  }

  private syncWorkspaceOutputs(): void {
    if (!this.desktopsEnabled) return;
    const connected = this.desktopOutputs();
    const outputs = connected.includes(this.primaryScreen)
      ? [
          this.primaryScreen,
          ...connected.filter((output) => output !== this.primaryScreen),
        ]
      : connected;
    const previous = this.outputWorkspaces.peek();
    const next = assignWorkspaces(
      outputs,
      previous,
      new Set(
        occupiedFromMask(this.occupiedMask.peek()).filter((desktop) =>
          this.lastWorkspaceOutput.has(desktop),
        ),
      ),
    );
    if (
      Object.keys(previous).length !== Object.keys(next).length ||
      Object.entries(next).some(
        ([output, desktop]) => previous[output] !== desktop,
      )
    )
      this.setWorkspaceOutputs(next);
    this.relocateWorkspaces();
    if (this.currentOutput && Object.hasOwn(next, this.currentOutput)) return;
    this.focusOutput(Object.keys(next)[0]);
  }

  private setWorkspaceOutputs(assignments: Record<string, number>): void {
    for (const [output, desktop] of Object.entries(assignments))
      this.lastWorkspaceOutput.set(desktop, output);
    this.outputWorkspaces.set(assignments);
    this.publishWorkspaceOwners();
  }

  private relocateWorkspaces(): void {
    if (this.restoring) return;
    const moved = new Map<
      number,
      { source: Rect; target: Rect; output: string }
    >();
    for (const [output, desktop] of Object.entries(
      this.outputWorkspaces.peek(),
    )) {
      const target = this.workArea(output);
      if (!target || target.width <= 0 || target.height <= 0) continue;
      const source = this.workspaceAreas.get(desktop);
      if (source && !sameRect(source, target))
        moved.set(desktop, { source, target, output });
      this.workspaceAreas.set(desktop, target);
    }
    if (!moved.size) return;
    for (const window of this.openWindows()) {
      const change = moved.get(window.state[WIN_DESKTOP].peek());
      if (!change || !window.state[WIN_PLACED].peek()) continue;
      this.relocateWindow(window, change.source, change.target, change.output);
      this.resetVisual(window);
    }
  }

  private focusOutput(output: string | undefined): void {
    this.currentOutput = output;
    this.desktop.set(this.workspaceOn(output));
  }

  private visitWorkspace(target: number, output: string): void {
    const before = this.outputWorkspaces.peek();
    const next = selectWorkspace(before, target, output);
    if (next.assignments === before) {
      this.focusOutput(next.output);
      return;
    }
    const previous = before[next.output];
    const sameOutput = this.lastWorkspaceOutput.get(target) === next.output;
    this.setWorkspaceOutputs(next.assignments);
    this.focusOutput(next.output);
    this.relocateWorkspaces();
    this.reflowTiles(false, {
      desktop: target,
      output: next.output,
      sameOutput,
    });
    const transition = windowMotion("workspace");
    if (transition.classic || !transition.durationMs) {
      for (const id of this.visualTransitions.keys()) {
        const window = this.windowById(id);
        if (!window || this.closing.has(id)) continue;
        const desktop = window.state[WIN_DESKTOP].peek();
        if (desktop === previous || desktop === target)
          this.resetVisual(window);
      }
      return;
    }
    for (const window of this.openWindows()) {
      if (
        window.state[WIN_MINIMIZED].peek() ||
        this.groups.isAwayPeek(window.id)
      )
        continue;
      const desktop = window.state[WIN_DESKTOP].peek();
      if (desktop === previous || desktop === target)
        this.animate(
          window,
          "workspace",
          undefined,
          desktop === previous,
          transition,
        );
    }
  }

  private placeDialog(
    window: WaylandWindow,
    areas: ReadonlyMap<string, Rect>,
  ): void {
    const parentId = window.parentId.peek();
    const parent = parentId
      ? this.windowById(this.groups.activeOf(parentId))
      : undefined;
    if (!parent || !parent.state[WIN_PLACED].peek()) return;
    this.adoptParentWorkspace(window, parent);
    const frame = snapshotRect(parent.state[WIN_RECT].peek());
    const previous = this.dialogParents.get(window.id);
    const rect = snapshotRect(window.state[WIN_RECT].peek());
    const { width, height } = rect;
    const x = previous
      ? rect.x + frame.x - previous.x + (frame.width - previous.width) / 2
      : frame.x + (frame.width - width) / 2;
    const y = previous
      ? rect.y + frame.y - previous.y + (frame.height - previous.height) / 2
      : frame.y + (frame.height - height) / 2;
    const area = areas.get(this.outputOf(parent) ?? "");
    const target = { x, y, width, height };
    this.setFrameRect(window, area ? this.clampToArea(target, area) : target);
    this.dialogParents.set(window.id, frame);
  }

  private adoptParentWorkspace(
    window: WaylandWindow,
    parent: WaylandWindow,
  ): void {
    const previous = window.state[WIN_DESKTOP].peek();
    const desktop = parent.state[WIN_DESKTOP].peek();
    if (desktop === previous) return;
    const focused = window.isFocused.peek();
    const source = this.workspaceAreas.get(previous);
    const target = this.workspaceAreas.get(desktop);
    const output = this.outputOf(parent);
    if (
      source &&
      target &&
      !sameRect(source, target) &&
      window.state[WIN_PLACED].peek()
    )
      this.relocateWindow(window, source, target, output);
    window.state[WIN_DESKTOP].set(desktop);
    this.updateOccupiedDesktops();
    if (!focused) return;
    if (this.isWorkspaceVisible(desktop)) {
      this.focusOutput(output);
    } else {
      window.unfocus();
      this.focusTopWindow();
    }
  }

  public prepareTilingSplit(axis: Axis): void {
    this.tileLayout.prepareSplit(axis);
  }

  public navigateTiles(
    direction: Direction,
    move: boolean,
    window = this.focusedWindow(),
  ): void {
    if (!window) {
      if (!move) this.focusAdjacentOutput(this.outputName(), direction);
      return;
    }
    const id = this.containerId(this.transientRoot(window));
    const candidates = new Map<string, Rect>();
    const desktop = window.state[WIN_DESKTOP].peek();
    for (const other of this.recentWindows(move ? desktop : "all")) {
      if (!this.isWorkspaceVisible(other.state[WIN_DESKTOP].peek())) continue;
      const key = this.containerId(other);
      const rect = this.tileLayout.tiles.get(key)?.rect;
      if (rect) candidates.set(key, rect);
    }
    const tile = candidates.get(id);
    const from = tile ?? snapshotRect(window.state[WIN_RECT].peek());
    const target = neighbour(id, from, direction, candidates);
    if (!move && target) {
      this.windowById(this.groups.activeOf(target))?.focus();
      return;
    }
    const output = this.outputOf(window);
    const area = output && this.tileAreas.get(output);
    const next = area
      ? neighbour(output, area, direction, this.tileAreas)
      : undefined;
    if (move) {
      this.cancelTilingResize();
      this.cancelTileGesture();
      if (tile && target) {
        this.tileLayout.swap(id, target);
      } else {
        if (!next) return;
        this.sendToOutput(window, next);
      }
      this.reflowTiles();
    } else {
      this.focusAdjacentOutput(output, direction);
    }
  }

  private focusAdjacentOutput(
    output: string | undefined,
    direction: Direction,
  ): void {
    const area = output && this.tileAreas.get(output);
    const next = area
      ? neighbour(output, area, direction, this.tileAreas)
      : undefined;
    if (next) this.selectDesktop(this.workspaceOn(next), next);
  }

  public canToggleTilingFloat(window: WaylandWindow): boolean {
    return (
      this.tiling.peek() && this.canTile(this.groups.membersPeek(window.id))
    );
  }

  public toggleTilingFloat(window: WaylandWindow): void {
    if (!this.canToggleTilingFloat(window)) return;
    this.cancelTileGesture();
    this.cancelTilingResize();
    const id = this.containerId(window);
    const floating = this.tileLayout.toggleFloating(id);
    this.reflowTiles();
    if (floating) {
      this.raise(this.windowById(this.groups.activeOf(window.id)) ?? window);
    }
  }

  public startTilingResize(lock: () => void): void {
    const window = this.focusedWindow();
    if (
      !window?.state[WIN_TILED].peek() ||
      window.state[WIN_FULLSCREEN].peek() ||
      this.resizeMode
    )
      return;
    const id = this.containerId(window);
    const snapshot = this.tileLayout.snapshot();
    const grab = COMPOSITOR.input.grab({
      onKey: ({ key, state, modifiers }) => {
        if (state !== "pressed") return;
        if (key === "Escape") this.cancelTilingResize();
        else if (key === "Return" || key === "KP_Enter")
          this.finishTilingResize();
        else if (modifiers.super && key.toLowerCase() === "l") {
          this.cancelTilingResize();
          lock();
        } else if (
          key === "Left" ||
          key === "Right" ||
          key === "Up" ||
          key === "Down"
        ) {
          const area = this.workArea(this.outputOf(window));
          this.updateTileResizeMinimums(window);
          if (area && this.tileLayout.resize(id, area, key)) this.reflowTiles();
        }
      },
      onCancel: () => this.cancelTilingResize(),
    });
    this.resizeMode = { snapshot, grab };
  }

  private finishTilingResize(): void {
    const mode = this.resizeMode;
    this.resizeMode = undefined;
    mode?.grab.release();
  }

  public cancelTilingResize(): void {
    const mode = this.resizeMode;
    if (!mode) return;
    this.finishTilingResize();
    this.tileLayout.restore(mode.snapshot);
    this.reflowTiles();
  }

  private startTileGesture(gesture: TileGesture): void {
    this.tileGesture = gesture;
    COMPOSITOR.key.bind("tiling-cancel-pointer", "Escape", () =>
      this.cancelTileGesture(),
    );
  }

  private finishTileGesture(): void {
    this.tileGesture = undefined;
    COMPOSITOR.key.bind("tiling-cancel-pointer", "VoidSymbol", () => {});
  }

  public cancelTileGesture(): void {
    const gesture = this.tileGesture;
    if (!gesture) return;
    this.cancelledTileGesture = gesture.id;
    if (gesture.kind === "resize") {
      gesture.apply(0);
      this.reflowTiles();
    } else if (gesture.detached) {
      const window = this.windowById(gesture.id);
      if (window) {
        this.tileLayout.setFloating(this.containerId(window), false);
        this.reflowTiles();
        for (const [id, rect] of gesture.previous) {
          if (rect) this.tilingFloating.set(id, rect);
          else this.tilingFloating.delete(id);
        }
      }
    }
    this.finishTileGesture();
  }
  private sessionSlots: { layout: SavedWindow; id?: string }[] = [];
  private sessionExpiry?: ReturnType<typeof setTimeout>;

  public saveSession(): SavedWindow[] {
    const result: SavedWindow[] = [];
    const groups = this.groups.snapshot();
    for (const window of this.openWindows()) {
      const app = window.appId.peek();
      if (!app || app === SHELL_APP_ID || window.isTransient.peek()) continue;
      const group = groups.findIndex((g) => g.members.includes(window.id));
      const tabs = groups[group];
      const shown = this.windowById(tabs?.active) ?? window;
      const saved = this.desktopPlacement.get(shown.id);
      const floating = this.tilingFloating.get(shown.id);
      if (this.tiling.peek() && !saved && !floating) continue;
      const output = saved?.output ?? this.outputOf(shown);
      const area = this.workArea(output);
      if (!output || !area || area.width <= 0 || area.height <= 0) continue;
      const rect =
        saved?.rect ?? floating ?? snapshotRect(shown.state[WIN_RECT].peek());
      result.push({
        app,
        output,
        group,
        order: tabs?.members.indexOf(window.id) ?? 0,
        active: shown === window,
        desktop: shown.state[WIN_DESKTOP].peek(),
        x: (rect.x - (saved ? 0 : area.x)) / area.width,
        y: (rect.y - (saved ? 0 : area.y)) / area.height,
        width: rect.width / area.width,
        height: rect.height / area.height,
      });
      if (result.length === 32) break;
    }
    return result;
  }

  public startSession(params: unknown): string[] {
    if (!Array.isArray(params)) return [];
    const running = new Set(this.openWindows().map((w) => w.appId.peek()));
    this.sessionSlots = params
      .slice(0, 32)
      .filter(
        (row): row is SavedWindow =>
          row &&
          typeof row.app === "string" &&
          row.app &&
          row.app !== SHELL_APP_ID &&
          !running.has(row.app) &&
          typeof row.output === "string" &&
          [row.x, row.y, row.width, row.height].every(Number.isFinite) &&
          row.width > 0 &&
          row.height > 0 &&
          Number.isInteger(row.group) &&
          Number.isInteger(row.order) &&
          typeof row.active === "boolean" &&
          isDesktopIndex(row.desktop),
      )
      .map((layout) => ({ layout }));
    if (this.sessionSlots.length) {
      this.sessionExpiry = setTimeout(() => {
        this.sessionSlots = [];
      }, 60000);
    }
    return this.sessionSlots.map((s) => s.layout.app);
  }

  private placeSaved(window: WaylandWindow): boolean {
    if (!this.sessionSlots.length || window.isTransient.peek()) return false;
    const slot = this.sessionSlots.find(
      (s) => !s.id && s.layout.app === window.appId.peek(),
    );
    if (!slot) return false;
    const saved = slot.layout;
    const output = this.desktopsEnabled
      ? (this.workspaceOutput(saved.desktop) ?? saved.output)
      : saved.output;
    const name = this.desktopOutputs().includes(output)
      ? output
      : this.outputName();
    const area = this.workspaceAreas.get(saved.desktop) ?? this.workArea(name);
    if (!area) return false;
    slot.id = window.id;
    const width = Math.min(
      area.width,
      Math.max(1, Math.round(saved.width * area.width)),
    );
    const height = Math.min(
      area.height,
      Math.max(1, Math.round(saved.height * area.height)),
    );
    const rect = {
      width,
      height,
      x:
        area.x +
        Math.max(
          0,
          Math.min(area.width - width, Math.round(saved.x * area.width)),
        ),
      y:
        area.y +
        Math.max(
          0,
          Math.min(area.height - height, Math.round(saved.y * area.height)),
        ),
    };
    window.state[WIN_RECT].set(rect);
    if (this.desktopsEnabled) {
      if (name && !this.lastWorkspaceOutput.has(saved.desktop))
        this.lastWorkspaceOutput.set(saved.desktop, name);
      this.workspaceAreas.set(saved.desktop, area);
      window.state[WIN_DESKTOP].set(saved.desktop);
      this.updateOccupiedDesktops();
    }
    const group = this.sessionSlots.filter(
      (s) => saved.group >= 0 && s.layout.group === saved.group,
    );
    if (
      group.length > 1 &&
      group.every(
        (s) =>
          s.id &&
          this.windowById(s.id)?.state[WIN_DESKTOP].peek() ===
            window.state[WIN_DESKTOP].peek(),
      )
    ) {
      group.sort((a, b) => a.layout.order - b.layout.order);
      const members = group.map((s) => s.id!);
      const active = group.find((s) => s.layout.active)?.id ?? members[0];
      if (
        canGroup(
          [saved.app],
          group.map((s) => s.layout.app),
        ) &&
        this.canTab(members)
      ) {
        this.groups.restore({ members, active, first: 0, follow: true });
        if (this.isWorkspaceVisible(window.state[WIN_DESKTOP].peek()))
          this.windowById(active)?.focus();
      }
    }
    if (this.sessionSlots.every((s) => s.id)) {
      this.sessionSlots = [];
      clearTimeout(this.sessionExpiry);
    }
    if (!this.isWorkspaceVisible(window.state[WIN_DESKTOP].peek())) {
      window.unfocus();
      this.focusTopWindow();
    }
    return true;
  }

  public selectDesktop(index: number, outputName = this.outputName()): void {
    if (!this.desktopsEnabled || !isDesktopIndex(index)) return;
    this.syncWorkspaceOutputs();
    if (!outputName || !Object.hasOwn(this.outputWorkspaces.peek(), outputName))
      return;
    if (this.desktop.peek() !== index || this.currentOutput !== outputName) {
      this.cancelTilingResize();
      this.cancelTileGesture();
      this.focusedWindow()?.unfocus();
      this.visitWorkspace(index, outputName);
      this.focusTopWindow();
    }
    const output = this.currentOutput;
    if (output && COMPOSITOR.cursor.getPosition()?.outputName !== output)
      COMPOSITOR.cursor.setPosition({ output, anchor: "center" });
  }

  public stepWorkspace(delta: number, outputName = this.outputName()): void {
    if (!Number.isInteger(delta) || !outputName) return;
    this.syncWorkspaceOutputs();
    this.selectDesktop(
      wrapDesktop(this.workspaceOn(outputName) + delta),
      outputName,
    );
  }

  public stepWorkspaceWindow(delta: number): void {
    const window = this.focusedWindow();
    if (window)
      this.moveToDesktop(wrapDesktop(window.state[WIN_DESKTOP].peek() + delta));
  }

  public moveToDesktop(index: number): void {
    const focused = this.focusedWindow();
    if (
      !this.desktopsEnabled ||
      !focused ||
      !isDesktopIndex(index) ||
      index === focused.state[WIN_DESKTOP].peek()
    )
      return;
    this.cancelTilingResize();
    this.cancelTileGesture();
    const source = this.outputOf(focused);
    focused.unfocus();
    this.moveGroup(focused, index, this.workspaceOutput(index) ?? source);
    this.reflowTiles();
    this.focusOutput(source);
    this.focusTopWindow();
  }

  private mergeDesktops(): void {
    for (const window of this.windowsById.values()) {
      const desktop = window.state[WIN_DESKTOP].peek();
      const owner = this.workspaceOutput(desktop);
      const output =
        owner && this.desktopOutputs().includes(owner)
          ? owner
          : this.outputName();
      const source = this.workspaceAreas.get(desktop);
      const target = this.workArea(output);
      if (source && target && !sameRect(source, target))
        this.relocateWindow(window, source, target, output);
      window.state[WIN_DESKTOP].set(0);
    }
    for (const kept of this.restoring?.windows.values() ?? []) kept.desktop = 0;
    this.setWorkspaceOutputs({});
    this.lastWorkspaceOutput.clear();
    this.workspaceAreas.clear();
    this.hiddenByShowDesktop.clear();
    this.updateOccupiedDesktops();
    this.desktop.set(0);
  }

  /** A managed window by id. */
  public windowById(id: string): WaylandWindow | undefined {
    return this.windowsById.get(id);
  }

  /**
   * Every managed window whose close has not started, the tabs its group
   * does not show included.
   */
  public openWindows(): WaylandWindow[] {
    return [...this.windowsById.values()].filter(
      (window) => !this.closing.has(window.id),
    );
  }

  /** The output that has workspace focus. */
  public outputName(): string | undefined {
    const outputs = this.desktopOutputs();
    if (this.currentOutput && outputs.includes(this.currentOutput))
      return this.currentOutput;
    return outputs.includes(this.primaryScreen)
      ? this.primaryScreen
      : outputs[0];
  }

  public pointerOutput(): string | undefined {
    const output = COMPOSITOR.cursor.getPosition()?.outputName;
    return output &&
      this.desktopOutputs().includes(output) &&
      (!this.desktopsEnabled ||
        Object.hasOwn(this.outputWorkspaces.peek(), output))
      ? output
      : this.outputName();
  }

  // ----- placement --------------------------------------------------------

  private desktopOutputs(): string[] {
    const outputs = COMPOSITOR.output.list;
    const virtual = this.virtualOutputAreas.peek();
    return virtual.size
      ? outputs.filter((name) => !virtual.has(name))
      : outputs;
  }

  /** A virtual placement does not change the window's desktop placement. */
  public virtualPlacement(
    window: WaylandWindow,
  ): { output: string; rect: Rect } | null {
    const areas = this.virtualOutputAreas();
    if (!areas.size) return null;
    if (
      !window.state[WIN_PLACED]() ||
      window.isTransient() ||
      window.parentId()
    )
      return null;
    const output = matchingVirtualOutput(
      areas,
      window.appId(),
      window.title,
      window.isFullscreen,
    );
    const rect = output === undefined ? undefined : areas.get(output);
    return output !== undefined && rect ? { output, rect } : null;
  }

  /** The area a maximised window covers: the output minus the taskbar. */
  private workArea(outputName: string | undefined): Rect | null {
    if (!outputName) {
      return null;
    }
    const usable = COMPOSITOR.layer.usableArea(outputName);
    if (usable) {
      return {
        x: usable.x,
        y: usable.y,
        width: usable.width,
        height: usable.height,
      };
    }
    const output = COMPOSITOR.output.get(outputName);
    if (!output?.resolution) {
      return null;
    }
    return {
      x: output.position.x,
      y: output.position.y,
      width: output.resolution.width / output.scale,
      height: output.resolution.height / output.scale,
    };
  }

  /** The whole output, taskbar included. Used by fullscreen. */
  private outputRect(outputName: string | undefined): Rect | null {
    if (!outputName) {
      return null;
    }
    const output = COMPOSITOR.output.get(outputName);
    if (!output?.resolution) {
      return null;
    }
    return {
      x: output.position.x,
      y: output.position.y,
      width: output.resolution.width / output.scale,
      height: output.resolution.height / output.scale,
    };
  }

  /** The screen a window is on, and its top-left among the screens. */
  public screenOf(
    window: WaylandWindow,
  ): { name: string; x: number; y: number } | null {
    const placement = this.virtualPlacement(window);
    if (placement) {
      const { x, y } = placement.rect;
      return { name: placement.output, x, y };
    }
    const name = this.outputOf(window);
    const rect = this.outputRect(name);
    return name && rect ? { name, x: rect.x, y: rect.y } : null;
  }

  private outputOf(window: WaylandWindow): string | undefined {
    if (this.desktopsEnabled) {
      const owner = this.workspaceOutput(window.state[WIN_DESKTOP].peek());
      if (owner) return owner;
    }
    return this.physicalOutput(window);
  }

  private physicalOutput(window: WaylandWindow): string | undefined {
    const output = window.output.peek();
    const outputs = this.desktopOutputs();
    if (output && outputs.includes(output)) return output;
    if (
      output &&
      virtualOutputPolicies.has(output) &&
      window.state[WIN_PLACED].peek()
    ) {
      const rect = snapshotRect(window.state[WIN_RECT].peek());
      const x = rect.x + rect.width / 2;
      const y = rect.y + rect.height / 2;
      const home = outputs.find((name) => {
        const area = this.outputRect(name);
        return (
          area &&
          x >= area.x &&
          x < area.x + area.width &&
          y >= area.y &&
          y < area.y + area.height
        );
      });
      if (home) return home;
    }
    return this.outputName();
  }

  /**
   * The first rectangle of a window: its own size, cascaded from the middle
   * of the work area and kept inside it.
   */
  private initialRect(
    window: WaylandWindow,
    output = this.outputName(),
    natural = naturalRect(window),
  ): Rect {
    const remembered = this.rememberedRect(window, natural, output);
    if (remembered) {
      return remembered;
    }
    // A new window opens on the screen the user is on (the pointer's), not on the one
    // ShojiWM first mapped it on.
    const area = this.workArea(output);
    if (!area) {
      return natural;
    }

    const width = Math.min(natural.width, area.width);
    const height = Math.min(natural.height, area.height);
    const offset = (this.cascade % CASCADE_SLOTS) * CASCADE_STEP;
    this.cascade += 1;

    const x =
      area.x +
      (area.width - width) / 2 -
      (CASCADE_SLOTS * CASCADE_STEP) / 2 +
      offset;
    const y =
      area.y +
      (area.height - height) / 3 -
      (CASCADE_SLOTS * CASCADE_STEP) / 2 +
      offset;
    return {
      x: Math.round(clamp(x, area.x, area.x + area.width - width)),
      y: Math.round(clamp(y, area.y, area.y + area.height - height)),
      width: Math.round(width),
      height: Math.round(height),
    };
  }

  /**
   * The place the program's last window had, at this window's own size, on
   * the screen the user is on: the same place in its work area as it had in
   * its own screen's, kept inside. null when there is none, or when another
   * window of the program is open (that one keeps the place).
   */
  private rememberedRect(
    window: WaylandWindow,
    natural: Rect,
    output: string | undefined,
  ): Rect | null {
    const appId = window.appId();
    const key = appId ? this.placeKey(window, appId) : undefined;
    const place = key ? this.lastPlace.get(key) : undefined;
    if (!appId || !key || !place) {
      return null;
    }
    for (const other of this.windowsById.values()) {
      if (
        other.id !== window.id &&
        !this.closing.has(other.id) &&
        other.appId() === appId &&
        this.placeKey(other, appId) === key
      ) {
        return null;
      }
    }
    const area = this.workArea(output);
    if (!area) {
      return null;
    }
    // From the screen it was on to this one: the same offset in the work
    // area. On the same screen, the same place.
    const from = this.workArea(place.output) ?? area;
    const x = area.x + (place.rect.x - from.x);
    const y = area.y + (place.rect.y - from.y);
    const width = Math.min(natural.width, area.width);
    const height = Math.min(natural.height, area.height);
    return {
      x: Math.round(clamp(x, area.x, area.x + area.width - width)),
      y: Math.round(clamp(y, area.y, area.y + area.height - height)),
      width: Math.round(width),
      height: Math.round(height),
    };
  }

  /** Remembers where a closing window is, for the program's next window. */
  private rememberPlace(window: WaylandWindow): void {
    const appId = window.appId() ?? this.appIds.get(window.id);
    if (this.tiling.peek() || window.state[WIN_TILED].peek()) {
      const saved = this.desktopPlacement.get(window.id);
      if (!appId || !saved?.output) return;
      const rect = saved.maximized ? saved.restoreRect : saved.rect;
      const area = this.workArea(saved.output);
      if (rect && area)
        this.lastPlace.set(this.placeKey(window, appId), {
          output: saved.output,
          rect: { ...rect, x: rect.x + area.x, y: rect.y + area.y },
        });
      return;
    }
    const output = this.outputOf(window);
    if (!appId || !output || window.state[WIN_FULLSCREEN]()) {
      return;
    }
    const rect = window.state[WIN_MAXIMIZED]()
      ? window.state[WIN_RESTORE_RECT]()
      : window.state[WIN_RECT]();
    if (rect) {
      this.lastPlace.set(this.placeKey(window, appId), {
        output,
        rect: snapshotRect(rect),
      });
    }
  }

  // ----- lifecycle --------------------------------------------------------

  /** The state to keep across a configuration reload. */
  public snapshot(): ManagerSnapshot {
    const windows: Record<string, WindowSnapshot> = {};
    for (const [id, window] of this.windowsById) {
      if (this.closing.has(id) || !window.state[WIN_PLACED].peek()) {
        continue;
      }
      const state = window.state;
      windows[id] = {
        desktop: state[WIN_DESKTOP].peek(),
        rect: snapshotRect(state[WIN_RECT].peek()),
        restoreRect: keptRect(state[WIN_RESTORE_RECT].peek()),
        fullscreenRect: keptRect(state[WIN_FULLSCREEN_RECT].peek()),
        snapped: state[WIN_SNAPPED].peek(),
        minimized: state[WIN_MINIMIZED].peek(),
        maximized: state[WIN_MAXIMIZED].peek(),
        fullscreen: state[WIN_FULLSCREEN].peek(),
        tiled: state[WIN_TILED].peek(),
      };
    }
    // A reload within the first frames of the one before: its kept windows
    // not back yet may still come, so they stay kept. `restoring` ends a few
    // frames after a reload, so this never carries a gone window for long.
    for (const [id, kept] of this.restoring?.windows ?? []) {
      windows[id] ??= kept;
    }
    return {
      desktopsEnabled: this.desktopsEnabled,
      workspaceOutputs: this.outputWorkspaces.peek(),
      workspaceOwners: this.occupiedOwners.peek(),
      workspaceAreas: [...this.workspaceAreas],
      tiling: this.tiling.peek(),
      tileLayout: this.tileLayout.snapshot(),
      tilingGaps: this.tileLayout.gaps,
      desktopPlacement: [...this.desktopPlacement],
      tilingFloating: [...this.tilingFloating],
      windows,
      focused: this.focusedWindow()?.id ?? this.restoring?.focus ?? null,
      stack: this.stack.windows().map((window) => window.id),
      mru: [...this.mru],
      groups: this.groups.snapshot(),
      lastPlace: [...this.lastPlace],
      hiddenByShowDesktop: [...this.hiddenByShowDesktop],
      currentOutput: this.currentOutput ?? null,
    };
  }

  /** Takes back what `snapshot` kept, before the windows come back. */
  public restoreSnapshot(kept: ManagerSnapshot): void {
    this.workspacesEnabled = kept.desktopsEnabled;
    this.tiling.set(kept.tiling);
    this.bindOutputKeys();
    setMotionMode(kept.tiling);
    this.tileLayout.restore(kept.tileLayout);
    this.tileLayout.gaps = kept.tilingGaps;
    this.desktopPlacement = new Map(kept.desktopPlacement);
    this.tilingFloating = new Map(kept.tilingFloating);
    this.mru = [...kept.mru];
    this.lastPlace = new Map(kept.lastPlace);
    this.hiddenByShowDesktop = new Map(kept.hiddenByShowDesktop);
    for (const [desktop, output] of Object.entries(kept.workspaceOwners))
      this.lastWorkspaceOutput.set(Number(desktop), output);
    for (const [desktop, area] of kept.workspaceAreas)
      this.workspaceAreas.set(desktop, area);
    this.setWorkspaceOutputs(kept.workspaceOutputs);
    this.focusOutput(kept.currentOutput ?? undefined);
    this.restoring = {
      windows: new Map(Object.entries(kept.windows)),
      stack: kept.stack,
      groups: kept.groups,
      focus: kept.focused,
    };
    this.updateOccupiedDesktops();
    this.syncWorkspaceOutputs();
    if (this.restoring.windows.size === 0) {
      this.restoring = null;
      this.relocateWorkspaces();
      return;
    }
    // ShojiWM marks every live window dirty on a reload and evaluates them
    // all in the next frame's window pass, which is when onFirstCommit
    // brings each one back. A kept window still missing after a few frames
    // closed during the reload: no event will ever name it. The poll is
    // frame-driven, so with the screens asleep it waits with the windows.
    const poll = createPollForEachOutput(
      RESTORE_GRACE_MS,
      () => {
        poll.cancel();
        this.endRestoring();
      },
      { dirty: "none" },
    );
  }

  /**
   * Ends a reload's restore: the kept windows not back are gone. Their
   * groups re-form with the windows left, and they leave the MRU and the
   * windows Show desktop put away.
   */
  private endRestoring(): void {
    const restoring = this.restoring;
    if (!restoring) {
      return;
    }
    this.restoring = null;
    this.updateOccupiedDesktops();
    this.relocateWorkspaces();
    if (restoring.windows.size === 0) {
      return;
    }
    for (const group of restoring.groups) {
      const members = group.members.filter((id) => this.windowsById.has(id));
      if (members.length < group.members.length) {
        this.groups.restore({ ...group, members });
      }
    }
    const open = (id: string) => this.windowsById.has(id);
    this.mru = this.mru.filter(open);
    for (const [desktop, windows] of this.hiddenByShowDesktop)
      this.hiddenByShowDesktop.set(desktop, windows.filter(open));
    for (const id of this.desktopPlacement.keys()) {
      if (!open(id)) this.desktopPlacement.delete(id);
    }
    for (const id of this.tilingFloating.keys()) {
      if (!open(id)) this.tilingFloating.delete(id);
    }
    this.reflowTiles();
  }

  /** A window open before the configuration reloaded comes back as it was. */
  private reopen(window: WaylandWindow, kept: WindowSnapshot): void {
    const restoring = this.restoring;
    if (!restoring) {
      return;
    }
    restoring.windows.delete(window.id);
    const state = window.state;
    state[WIN_DESKTOP].set(kept.desktop ?? 0);
    this.updateOccupiedDesktops();
    state[WIN_RECT].set(kept.rect);
    state[WIN_RESTORE_RECT].set(kept.restoreRect);
    state[WIN_FULLSCREEN_RECT].set(kept.fullscreenRect);
    state[WIN_SNAPPED].set(kept.snapped);
    state[WIN_MINIMIZED].set(kept.minimized);
    state[WIN_MAXIMIZED].set(kept.maximized);
    state[WIN_FULLSCREEN].set(kept.fullscreen);
    state[WIN_TILED].set(kept.tiled);
    this.resetVisual(window);
    // Placed already: onFirstCommit leaves it where it is, with no animation.
    state[WIN_PLACED].set(true);
    // The stack as it was: the windows back so far, back to front.
    for (const id of restoring.stack) {
      const other = this.windowsById.get(id);
      if (other) {
        this.stack.raise(other);
      }
    }
    this.restack();
    for (const group of restoring.groups) {
      if (group.members.every((id) => this.windowsById.has(id))) {
        this.groups.restore(group);
      }
    }
    if (
      window.id === restoring.focus &&
      this.isWorkspaceVisible(kept.desktop)
    ) {
      window.focus();
    }
    if (restoring.windows.size === 0) {
      this.restoring = null;
      this.relocateWorkspaces();
      this.reflowTiles();
      if (!this.focusedWindow()) this.focusTopWindow();
    }
  }

  public onOpen(window: WaylandWindow): void {
    this.cancelTilingResize();
    this.cancelTileGesture();
    this.windowsById.set(window.id, window);
    const updateTile = () => {
      this.cancelTilingResize();
      this.reflowTiles();
    };
    this.tileSubscriptions.set(window.id, [
      window.sizeConstraints.subscribe(updateTile),
      window.decoration.subscribe(updateTile),
      window.isResizable.subscribe(updateTile),
      window.isTransient.subscribe(updateTile),
      window.parentId.subscribe(() => {
        const parent = this.windowById(window.parentId.peek() ?? "");
        if (parent) this.adoptParentWorkspace(window, parent);
        updateTile();
      }),
      window.appId.subscribe(updateTile),
      window.title.subscribe(() => {
        if (window.appId.peek() === SHELL_APP_ID) updateTile();
      }),
      window.state[WIN_TOP].subscribe(updateTile),
    ]);
    this.stack.add(window);
    const kept = this.restoring?.windows.get(window.id);
    if (kept) {
      this.reopen(window, kept);
      return;
    }
    const parentId = window.parentId.peek();
    const parent = parentId ? this.windowById(parentId) : undefined;
    this.syncWorkspaceOutputs();
    const output = parent ? this.outputOf(parent) : this.pointerOutput();
    const desktop =
      parent?.state[WIN_DESKTOP].peek() ?? this.workspaceOn(output);
    window.state[WIN_DESKTOP].set(desktop);
    this.updateOccupiedDesktops();
    this.restack();
    if (!this.mru.includes(window.id)) this.mru.push(window.id);
    // A new window ends Show desktop too.
    this.hiddenByShowDesktop.delete(desktop);
    // A new window takes the keyboard, as on Windows. ShojiWM gives it only
    // when the configuration asks for it here, while the window opens: the
    // first paint no longer decides.
    if (this.isWorkspaceVisible(desktop)) {
      this.focusOutput(output);
      window.focus();
    }
  }

  public onFirstCommit(window: WaylandWindow): void {
    // A configuration reload brings the open windows back here, not through
    // onOpen: without this they would be missing from the stack, Alt+Tab and
    // the drop targets.
    if (!this.windowsById.has(window.id)) {
      this.onOpen(window);
    }
    const appId = window.appId();
    if (appId) {
      this.appIds.set(window.id, appId);
    }
    if (window.state[WIN_PLACED]()) {
      return;
    }
    window.state[WIN_PLACED].set(true);

    if (this.placeSaved(window)) {
      this.reflowTiles();
      return;
    }
    const output = this.desktopsEnabled
      ? this.outputOf(window)
      : this.outputName();
    window.state[WIN_RECT].set(this.initialRect(window, output));
    if (window.isFullscreen()) {
      this.setFullscreen(window, true);
    } else if (window.isMaximized()) {
      this.setMaximized(window, true);
    }
    this.openAsTab(window);
    this.reflowTiles();

    if (!this.virtualPlacement(window)) this.animate(window, "open");
  }

  public onStartClose(window: WaylandWindow): void {
    const wasFocused = window.isFocused.peek();
    this.cancelTilingResize();
    this.cancelTileGesture();
    this.rememberPlace(window);
    this.closing.add(window.id);
    this.updateOccupiedDesktops();
    // A tab of a group: the next tab takes its place (and the keyboard, if
    // it was the shown one). An away tab goes without a trace.
    const wasAway = this.groups.isAwayPeek(window.id);
    const shownNext = this.leaveGroup(window);
    this.reflowTiles();
    this.mru = this.mru.filter((id) => id !== window.id);
    if (wasAway || !this.isWorkspaceVisible(window.state[WIN_DESKTOP].peek())) {
      return;
    }
    // The next window takes the keyboard now, as on Windows, from the most
    // recently used ones, before anything else can.
    if (wasFocused) {
      const next =
        shownNext ??
        this.recentWindows(window.state[WIN_DESKTOP].peek()).find(
          (other) => !other.state[WIN_MINIMIZED](),
        );
      if (next) {
        this.afterClose.set(window.id, next.id);
        next.focus();
      }
    }

    this.animate(window, "close");
  }

  public onClose(window: WaylandWindow): void {
    const wasFocused = window.isFocused.peek();
    this.cancelTilingResize();
    this.cancelTileGesture();
    // A window can also go without the close animation (onStartClose).
    this.rememberPlace(window);
    this.leaveGroup(window);
    this.appIds.delete(window.id);
    this.closing.delete(window.id);
    this.stack.remove(window);
    this.restack();
    this.groups.forget(window.id);
    this.windowsById.delete(window.id);
    this.updateOccupiedDesktops();
    this.visualTransitions.delete(window.id);
    for (const unsubscribe of this.tileSubscriptions.get(window.id) ?? [])
      unsubscribe();
    this.tileSubscriptions.delete(window.id);
    this.desktopPlacement.delete(window.id);
    this.tilingFloating.delete(window.id);
    this.dialogParents.delete(window.id);
    this.mru = this.mru.filter((id) => id !== window.id);
    if (this.tiling.peek()) this.reflowTiles();
    else this.tileLayout.forget(window.id);
    // The window chosen when the close started, even if the keyboard went
    // elsewhere during the animation.
    const chosen = this.windowById(this.afterClose.get(window.id) ?? "");
    this.afterClose.delete(window.id);
    if (
      chosen &&
      chosen.state[WIN_DESKTOP].peek() === this.desktop.peek() &&
      !chosen.state[WIN_MINIMIZED]()
    ) {
      chosen.focus();
      return;
    }
    if (wasFocused) this.focusTopWindow();
  }

  public onFocus(window: WaylandWindow, focused: boolean): void {
    if (!focused || this.closing.has(window.id)) return;
    const virtual = this.virtualPlacement(window);
    if (!virtual && !this.isWorkspaceVisible(window.state[WIN_DESKTOP].peek()))
      return;
    if (!virtual && this.groups.isAwayPeek(window.id)) {
      this.showTab(window);
    }
    this.raise(window);
    this.mru = [window.id, ...this.mru.filter((id) => id !== window.id)];
    // A window not placed yet is on whatever output ShojiWM mapped it on, not the user's:
    // taken as the user's screen, it would send its own placement there.
    if (!virtual && window.state[WIN_PLACED].peek()) {
      this.focusOutput(this.outputOf(window));
    }
  }

  public onPointerMove(event: PointerMoveEvent): void {
    if (!event.delta.x && !event.delta.y) return;
    const id =
      event.target.kind === "window" ? event.target.windowId : undefined;
    if (id === this.pointerWindow) return;
    this.pointerWindow = id;
    if (
      !id ||
      !this.tiling.peek() ||
      !this.focusFollowsMouse ||
      this.tileGesture ||
      this.resizeMode ||
      this.moveDrag ||
      this.tabDrag ||
      this.closing.has(id)
    )
      return;
    const window = this.windowsById.get(id);
    if (
      window &&
      !window.isFocused.peek() &&
      (this.isWorkspaceVisible(window.state[WIN_DESKTOP].peek()) ||
        this.virtualPlacement(window)) &&
      !window.state[WIN_MINIMIZED].peek() &&
      !this.groups.isAwayPeek(id)
    )
      window.focus();
  }

  // ----- move and resize --------------------------------------------------

  public onWindowMove(event: WindowMoveEvent): void {
    const window = event.window;
    if (this.skipCancelledTileGesture(event)) return;
    if (window.state[WIN_FULLSCREEN]() || this.virtualPlacement(window)) {
      return;
    }
    if (window.state[WIN_TILED].peek() || this.tileGesture?.id === window.id) {
      this.moveTiledWindow(event);
      return;
    }

    // The second click of a double click on the caption bar also starts a
    // move. Ignore that move until the button is released.
    if (this.suppressedDragId === window.id) {
      if (event.phase === "end" || event.phase === "cancel") {
        this.suppressedDragId = null;
      }
      return;
    }

    // A press on a tab: the move is the tab's (moveTab).
    if (event.phase === "start" && this.tabPress !== null) {
      const tab = this.windowsById.get(this.tabPress);
      this.tabPress = null;
      this.tabDrag =
        tab && this.groups.membersPeek(window.id).includes(tab.id)
          ? { tab, detached: false, grabX: 0, grabY: 0 }
          : null;
    }
    if (this.tabDrag) {
      this.moveTab(event, this.tabDrag);
      return;
    }
    if (event.phase === "start") {
      if (this.isDoubleClick(event)) {
        this.suppressedDragId = window.id;
        this.lastCaptionClick = null;
        this.toggleMaximized(window);
        return;
      }
      this.lastCaptionClick = null;
    }

    if (event.phase === "start" || this.moveDrag?.id !== window.id) {
      window.focus();
      this.moveDrag = {
        id: window.id,
        shake: new Shake(),
        base: window.state[WIN_MAXIMIZED]() ? null : this.moveBaseRect(event),
      };
    }

    const drag = this.moveDrag;
    if (!drag) {
      return;
    }

    // A maximised window is restored only once the press becomes a drag.
    if (drag.base === null) {
      if (this.isClick(event)) {
        if (event.phase === "end" || event.phase === "cancel") {
          this.moveDrag = null;
          if (event.phase === "end") {
            this.noteClick(event);
          }
        }
        return;
      }
      drag.base = this.moveBaseRect(event);
    }
    const base = drag.base;

    if (event.phase === "cancel") {
      window.state[WIN_RECT].set(base);
      this.moveDrag = null;
      this.setSnapPreview(null);
      this.groups.setDrop(null);
      return;
    }

    const top = base.y + (event.currentRect.y - event.startRect.y);
    if (this.shake && event.source === "ssd") {
      drag.shake.move(
        event.currentPointer.x,
        event.currentPointer.y,
        event.timestamp,
      );
    }
    window.state[WIN_RECT].set({
      x: base.x + (event.currentRect.x - event.startRect.x),
      y: top,
      width: base.width,
      height: base.height,
    });

    // Over another window's caption the window would join its group (a
    // ghost tab shows where); elsewhere, an edge of the screen snaps it.
    const drop = this.dropAt(event.currentPointer, window);
    this.groups.setDrop(drop);
    this.setSnapPreview(
      drop || this.tiling.peek() ? null : this.snapZoneAt(event, top),
    );

    if (event.phase === "end") {
      const zone = this.snapPreview.peek();
      this.setSnapPreview(null);
      this.groups.setDrop(null);
      this.moveDrag = null;

      this.noteClick(event);

      if (drop) {
        // The whole group goes over, in its order, the dragged window shown.
        this.dropInto(this.groups.membersPeek(window.id), drop, window);
      } else if (zone) {
        this.applySnap(window, zone);
      } else {
        this.finishOutputDrag(window, event.outputName);
        if (this.shake && drag.shake.ready()) this.toggleOthers(window);
      }
    }
  }

  private skipCancelledTileGesture(
    event: WindowMoveEvent | WindowResizeEvent,
  ): boolean {
    if (event.window.id !== this.cancelledTileGesture) return false;
    if (event.phase !== "update") this.cancelledTileGesture = undefined;
    return event.phase !== "start";
  }

  private moveTiledWindow(event: WindowMoveEvent): void {
    const window = event.window;
    if (event.phase === "start") {
      const tab = this.tabPress;
      this.tabPress = null;
      if (event.source === "toplevel-drag") return;
      window.focus();
      this.startTileGesture({
        kind: "move",
        id: window.id,
        tab,
        detached: false,
        previous: this.groups
          .membersPeek(window.id)
          .map((id) => [id, this.tilingFloating.get(id)]),
      });
      return;
    }
    const gesture = this.tileGesture;
    if (gesture?.kind !== "move" || gesture.id !== window.id) return;
    if (event.phase === "cancel") {
      this.cancelTileGesture();
      this.cancelledTileGesture = undefined;
      return;
    }
    if (!gesture.detached && !this.isClick(event)) {
      gesture.detached = true;
      this.tileLayout.setFloating(this.containerId(window), true);
      this.reflowTiles();
      this.raise(window);
    }
    if (gesture.detached) {
      const rect = snapshotRect(window.state[WIN_RECT].peek());
      const grab = clamp(
        (event.startPointer.x - event.startRect.x) /
          Math.max(1, event.startRect.width),
        0,
        1,
      );
      const caption = usesClientDecoration(window)
        ? 24
        : frameMetrics().caption;
      const target = {
        ...rect,
        x: Math.round(event.currentPointer.x - grab * rect.width),
        y: Math.round(event.currentPointer.y - caption / 2),
      };
      for (const id of this.groups.membersPeek(window.id)) {
        const member = this.windowById(id);
        if (member) this.setFrameRect(member, target);
      }
      if (event.phase === "end") {
        this.finishOutputDrag(
          window,
          event.outputName ?? this.outputOf(window),
        );
      }
    } else if (event.phase === "end" && gesture.tab) {
      const tab = this.windowById(gesture.tab);
      if (tab && this.groups.membersPeek(window.id).includes(tab.id))
        this.showTab(tab);
    }
    if (event.phase === "end") this.finishTileGesture();
  }

  /** `true` while the pointer has not moved past a click. */
  private isClick(event: WindowMoveEvent): boolean {
    return (
      Math.abs(event.delta.x) <= CLICK_SLACK_PX &&
      Math.abs(event.delta.y) <= CLICK_SLACK_PX
    );
  }

  /**
   * A click that did not move the window can be the first half of a double
   * click: on the caption bar, or anywhere with Super held.
   */
  private noteClick(event: WindowMoveEvent): void {
    if (
      (event.source === "ssd" || event.source === "modifier") &&
      this.isClick(event)
    ) {
      this.lastCaptionClick = {
        id: event.window.id,
        at: event.timestamp,
        x: event.startPointer.x,
        y: event.startPointer.y,
      };
    }
  }

  /** `true` when this press follows a press that neither moved nor dragged. */
  private isDoubleClick(event: WindowMoveEvent): boolean {
    const previous = this.lastCaptionClick;
    return (
      (event.source === "ssd" || event.source === "modifier") &&
      previous !== null &&
      previous.id === event.window.id &&
      event.timestamp - previous.at <= DOUBLE_CLICK_MS &&
      Math.abs(event.startPointer.x - previous.x) <= CLICK_SLACK_PX &&
      Math.abs(event.startPointer.y - previous.y) <= CLICK_SLACK_PX
    );
  }

  /**
   * Aero Snap: the zone of a drag, or `null`. The window's top edge on the
   * work area's top (the taskbar's edge when the bar is at the top, else the
   * screen's) maximises; the pointer on the left or right screen edge takes
   * half the work area. `top` is the dragged frame's top edge.
   */
  private snapZoneAt(event: WindowMoveEvent, top: number): SnapZone | null {
    const outputName = event.outputName ?? this.outputName();
    const screen = this.outputRect(outputName);
    const area = this.workArea(outputName);
    if (!outputName || !screen || !area) {
      return null;
    }

    const x = event.currentPointer.x;
    const y = event.currentPointer.y;
    const left = x <= screen.x + SNAP_EDGE_PX;
    const right = x >= screen.x + screen.width - SNAP_EDGE_PX;
    const bottom = y >= screen.y + screen.height - SNAP_EDGE_PX;
    if (
      this.corners &&
      (left || right) &&
      (bottom || y <= screen.y + SNAP_EDGE_PX)
    ) {
      return {
        kind: "cell",
        outputName,
        rect: cell(area, left ? 0 : 1, 2, bottom ? 1 : 0, 2),
      };
    }
    if (bottom && this.columns.length > 0) {
      return {
        kind: "cell",
        outputName,
        rect: columnAt(area, x, this.columns),
      };
    }

    if (top <= area.y || y <= screen.y + SNAP_EDGE_PX) {
      return { kind: "maximize", outputName, rect: area };
    }
    if (left || right) {
      return {
        kind: left ? "left" : "right",
        outputName,
        rect: cell(area, left ? 0 : 1, 2),
      };
    }
    return null;
  }

  private setSnapPreview(zone: SnapZone | null): void {
    const current = this.snapPreview.peek();
    if (current === zone) {
      return;
    }
    if (
      current &&
      zone &&
      current.kind === zone.kind &&
      current.outputName === zone.outputName &&
      current.rect.x === zone.rect.x &&
      current.rect.y === zone.rect.y &&
      current.rect.width === zone.rect.width &&
      current.rect.height === zone.rect.height
    ) {
      return;
    }
    this.snapPreview.set(zone);
  }

  private applySnap(window: WaylandWindow, zone: SnapZone): void {
    if (zone.kind === "maximize") {
      this.finishOutputDrag(window, zone.outputName);
      this.setMaximized(window, true);
      return;
    }
    this.snap(window, zone.kind, zone.outputName, zone.rect);
    if (zone.kind !== "cell")
      this.offerOtherHalf(window, zone.kind, zone.outputName);
  }

  private offerOtherHalf(
    window: WaylandWindow,
    side: "left" | "right",
    output = this.outputOf(window),
  ): void {
    if (!this.suggestions || !output) return;
    const other = side === "left" ? "right" : "left";
    if (
      this.recentWindows(window.state[WIN_DESKTOP].peek()).some(
        (w) =>
          w !== window &&
          !w.state[WIN_MINIMIZED].peek() &&
          this.outputOf(w) === output &&
          w.state[WIN_SNAPPED].peek() === other,
      )
    )
      return;
    this.suggest?.(window, other, output);
  }

  /**
   * The rectangle a drag starts from. Dragging a maximised window restores
   * it, as on Windows 7: it takes back its old size under the pointer.
   */
  private moveBaseRect(event: WindowMoveEvent): Rect {
    const window = event.window;
    window.state[WIN_SNAPPED].set(null);
    if (!window.state[WIN_MAXIMIZED]()) {
      return snapshotRect(event.startRect);
    }

    const restore = window.state[WIN_RESTORE_RECT]() ?? naturalRect(window);
    const width = read(restore.width);
    const height = read(restore.height);
    window.state[WIN_MAXIMIZED].set(false);
    window.unmaximize();

    // Keep the pointer at the same place along the caption bar.
    const ratio =
      event.startRect.width > 0
        ? (event.startPointer.x - event.startRect.x) / event.startRect.width
        : 0.5;
    return {
      x: Math.round(event.startPointer.x - width * ratio),
      y: Math.round(event.startPointer.y - frameExtra(window).height / 2),
      width,
      height,
    };
  }

  public onWindowResize(event: WindowResizeEvent): void {
    const window = event.window;
    if (this.skipCancelledTileGesture(event)) return;
    if (window.state[WIN_TILED].peek()) {
      if (this.tiling.peek()) this.resizeTiledWindow(event);
      return;
    }
    if (!window.isResizable() || window.state[WIN_FULLSCREEN]()) {
      return;
    }
    if (event.phase === "start") {
      window.state[WIN_SNAPPED].set(null);
    }
    if (event.phase === "start" && window.state[WIN_MAXIMIZED]()) {
      window.state[WIN_MAXIMIZED].set(false);
      window.unmaximize();
    }

    const constraints = window.sizeConstraints();
    const extra = frameExtra(window);
    const minWidth = Math.max(1, constraints.min?.width ?? 1) + extra.width;
    const minHeight = Math.max(1, constraints.min?.height ?? 1) + extra.height;
    const width = clamp(
      event.currentRect.width,
      minWidth,
      Math.max(minWidth, maxSize(constraints, "width", extra.width)),
    );
    const height = clamp(
      event.currentRect.height,
      minHeight,
      Math.max(minHeight, maxSize(constraints, "height", extra.height)),
    );

    const rect = {
      x: event.edges.left
        ? event.startRect.x + event.startRect.width - width
        : event.currentRect.x,
      y: event.edges.top
        ? event.startRect.y + event.startRect.height - height
        : event.currentRect.y,
      width,
      height,
    };
    const area = this.desktopsEnabled
      ? this.workArea(this.outputOf(window))
      : null;
    this.setFrameRect(window, area ? this.clampToArea(rect, area) : rect);
  }

  private resizeTiledWindow(event: WindowResizeEvent): void {
    const window = event.window;
    if (window.state[WIN_FULLSCREEN].peek()) return;
    if (event.phase === "start") {
      this.tabPress = null;
      const id = this.containerId(window);
      const area = this.workArea(this.outputOf(window));
      window.focus();
      if (!area) return;
      this.updateTileResizeMinimums(window);
      for (const [edge, direction] of [
        ["left", "Left"],
        ["right", "Right"],
        ["top", "Up"],
        ["bottom", "Down"],
      ] as const) {
        if (!event.edges[edge]) continue;
        const apply = this.tileLayout.beginResize(id, area, direction);
        if (!apply) continue;
        this.startTileGesture({
          kind: "resize",
          id: window.id,
          axis: directionAxis(direction),
          apply,
        });
        return;
      }
      return;
    }
    const gesture = this.tileGesture;
    if (gesture?.kind !== "resize" || gesture.id !== window.id) return;
    if (event.phase === "cancel") {
      this.cancelTileGesture();
      this.cancelledTileGesture = undefined;
      return;
    }
    gesture.apply(gesture.axis === "width" ? event.delta.x : event.delta.y);
    this.reflowTiles();
    if (event.phase === "end") this.finishTileGesture();
  }

  // ----- window states ----------------------------------------------------

  // `window.maximize()` and the other client actions come back as a request
  // event with the source "api". The request handlers below only apply the
  // state and ignore a request for the state the window already has: calling
  // the action again from the handler loops until the compositor aborts.

  public setMaximized(window: WaylandWindow, maximized: boolean): void {
    if (window.state[WIN_TILED].peek()) return;
    this.applyMaximized(window, maximized);
    if (maximized) {
      window.maximize();
    } else {
      window.unmaximize();
    }
  }

  private applyMaximized(window: WaylandWindow, maximized: boolean): void {
    if (maximized) {
      if (!window.state[WIN_MAXIMIZED]()) {
        window.state[WIN_RESTORE_RECT].set(
          snapshotRect(window.state[WIN_RECT]()),
        );
      }
      const area = this.workArea(this.outputOf(window));
      if (area) {
        window.state[WIN_RECT].set(area);
      }
      window.state[WIN_MAXIMIZED].set(true);
      window.state[WIN_SNAPPED].set(null);
      return;
    }

    const restore = window.state[WIN_RESTORE_RECT]();
    if (restore) {
      window.state[WIN_RECT].set(snapshotRect(restore));
    }
    window.state[WIN_MAXIMIZED].set(false);
  }

  public toggleMaximized(window: WaylandWindow): void {
    this.setMaximized(window, !window.state[WIN_MAXIMIZED]());
  }

  public setFullscreen(
    window: WaylandWindow,
    fullscreen: boolean,
    outputName?: string,
  ): void {
    this.applyFullscreen(window, fullscreen, outputName);
    if (fullscreen) {
      window.fullscreen();
    } else {
      window.unfullscreen();
    }
  }

  private applyFullscreen(
    window: WaylandWindow,
    fullscreen: boolean,
    outputName?: string,
  ): void {
    if (fullscreen) {
      if (outputName && this.virtualOutputAreas.peek().has(outputName))
        outputName = undefined;
      if (
        this.desktopsEnabled &&
        outputName &&
        outputName !== this.outputOf(window) &&
        this.isWorkspaceVisible(window.state[WIN_DESKTOP].peek())
      ) {
        this.sendToOutput(window, outputName);
        this.reflowTiles();
      }
      if (!window.state[WIN_FULLSCREEN]()) {
        window.state[WIN_FULLSCREEN_RECT].set(
          snapshotRect(window.state[WIN_RECT]()),
        );
      }
      const rect = this.outputRect(
        (this.desktopsEnabled ? this.outputOf(window) : outputName) ??
          this.outputOf(window),
      );
      if (rect) {
        window.state[WIN_RECT].set(rect);
      }
      window.state[WIN_FULLSCREEN].set(true);
      return;
    }

    const restore = window.state[WIN_FULLSCREEN_RECT]();
    if (restore) {
      window.state[WIN_RECT].set(snapshotRect(restore));
    }
    window.state[WIN_FULLSCREEN].set(false);
    this.reflowTiles();
  }

  public toggleFullscreen(window: WaylandWindow): void {
    this.setFullscreen(window, !window.state[WIN_FULLSCREEN]());
  }

  /**
   * Minimise or restore. The window keeps its surface and stays listed in the
   * taskbar: it fades out and is marked idle, which is what ShojiWM reports
   * as "minimised" to a taskbar over wlr-foreign-toplevel.
   */
  public setMinimized(window: WaylandWindow, minimized: boolean): void {
    if (window.state[WIN_MINIMIZED]() === minimized) {
      return;
    }
    // A window brought back after Show desktop ends it, as on Windows 7: the
    // next Show desktop minimises everything again.
    if (!minimized) {
      this.hiddenByShowDesktop.delete(window.state[WIN_DESKTOP].peek());
    }
    const wasFocused = window.isFocused.peek();
    window.state[WIN_MINIMIZED].set(minimized);
    this.reflowTiles();
    this.animate(window, minimized ? "minimize" : "restore");

    if (minimized && wasFocused) {
      window.unfocus();
      this.focusTopWindow();
    } else if (!minimized && this.virtualPlacement(window)) {
      window.focus();
    } else if (
      !minimized &&
      this.isWorkspaceVisible(window.state[WIN_DESKTOP].peek())
    ) {
      this.focusOutput(this.outputOf(window));
      window.focus();
    }
  }

  /**
   * Aero Snap: put the window against one side of the work area, or send it
   * back to the size it had before.
   */
  public snap(
    window: WaylandWindow,
    side: Placement,
    outputName: string | undefined = this.outputOf(window),
    preview?: Rect,
  ): void {
    if (this.tiling.peek()) return;
    const area = this.workArea(outputName);
    if (!area) {
      return;
    }
    if (outputName) this.finishOutputDrag(window, outputName);
    if (window.state[WIN_MAXIMIZED]()) {
      this.setMaximized(window, false);
    } else if (window.state[WIN_SNAPPED]() === null) {
      window.state[WIN_RESTORE_RECT].set(
        snapshotRect(window.state[WIN_RECT]()),
      );
    }
    window.state[WIN_RECT].set(
      preview ?? cell(area, side === "left" ? 0 : 1, 2),
    );
    window.state[WIN_SNAPPED].set(side);
  }

  /**
   * Super+Left or Right, as Windows 7: snap the window to that side; from
   * the other side, put it back; from that side already, snap it to the far
   * side of the next screen that way.
   */
  public snapKey(window: WaylandWindow, side: "left" | "right"): void {
    const snapped = window.state[WIN_SNAPPED]();
    if (snapped === side) {
      const next = this.outputBeside(window, side === "left" ? -1 : 1);
      if (next) {
        this.snap(window, side === "left" ? "right" : "left", next);
      }
      return;
    }
    if (snapped !== null) {
      this.restore(window);
      return;
    }
    this.snap(window, side);
    this.offerOtherHalf(window, side);
  }

  /** The name of the next output left (-1) or right (1) of the window's. */
  private outputBeside(
    window: WaylandWindow,
    step: 1 | -1,
  ): string | undefined {
    const outputs = COMPOSITOR.output.outputs
      .filter((output) => output.enabled && !hasVirtualOutputPolicy(output))
      .sort(
        (a, b) => a.position.x - b.position.x || a.position.y - b.position.y,
      );
    const from = outputs.findIndex(
      (output) => output.name === this.outputOf(window),
    );
    return from < 0 ? undefined : outputs[from + step]?.name;
  }

  /**
   * Super+Down, as Windows 7: a maximised window is restored, any other is
   * minimised.
   */
  public restoreOrMinimize(window: WaylandWindow): void {
    if (window.state[WIN_MAXIMIZED]()) {
      this.setMaximized(window, false);
      return;
    }
    this.setMinimized(window, true);
  }

  /**
   * Super+Shift+Left or Right: the window goes to the next output that way,
   * at the same place in its work area. A maximised window stays maximised.
   */
  public moveToOutput(window: WaylandWindow, step: 1 | -1): void {
    const output = this.outputBeside(window, step);
    if (!output) return;
    this.cancelTileGesture();
    this.cancelTilingResize();
    this.sendToOutput(window, output);
    this.reflowTiles();
  }

  private sendToOutput(
    window: WaylandWindow,
    output: string,
    moveFrame = true,
  ): void {
    if (!this.desktopOutputs().includes(output)) return;
    if (
      this.desktopsEnabled &&
      !Object.hasOwn(this.outputWorkspaces.peek(), output)
    )
      return;
    if (this.outputOf(window) !== output)
      this.moveGroup(window, this.workspaceOn(output), output, moveFrame);
    if (window.isFocused.peek()) this.focusOutput(output);
  }

  private finishOutputDrag(
    window: WaylandWindow,
    output: string | undefined,
  ): void {
    if (!output) return;
    if (!this.desktopsEnabled) {
      if (window.isFocused.peek()) this.focusOutput(output);
      return;
    }
    this.sendToOutput(window, output, false);
    const area = this.workArea(this.outputOf(window));
    const rect = snapshotRect(window.state[WIN_RECT].peek());
    if (area) this.setFrameRect(window, this.clampToArea(rect, area));
    this.reflowTiles();
  }

  /** The windows Super+Home minimised, to bring back on the next press. */
  private hiddenByFocus: string[] = [];

  /**
   * Super+Home, as Windows 7: minimise every window but the focused one, or
   * bring them back.
   */
  public toggleOthers(window: WaylandWindow): void {
    if (this.hiddenByFocus.length > 0) {
      for (const id of this.hiddenByFocus) {
        const other = this.windowsById.get(id);
        if (other) {
          this.setMinimized(other, false);
        }
      }
      this.hiddenByFocus = [];
      window.focus();
      return;
    }
    for (const other of this.recentWindows()) {
      if (other.id !== window.id && !other.state[WIN_MINIMIZED]()) {
        this.hiddenByFocus.push(other.id);
        this.setMinimized(other, true);
      }
    }
    window.focus();
  }

  /** Put the window back where it was before a snap or a maximise. */
  public restore(window: WaylandWindow): void {
    if (window.state[WIN_MAXIMIZED]()) {
      this.setMaximized(window, false);
      return;
    }
    const rect = window.state[WIN_RESTORE_RECT]();
    if (rect) {
      window.state[WIN_RECT].set(snapshotRect(rect));
    }
    window.state[WIN_SNAPPED].set(null);
  }

  /**
   * Show the desktop: minimise every window, or restore the ones the last
   * call minimised.
   */
  public toggleShowDesktop(): void {
    const desktop = this.desktop.peek();
    const windows = this.recentWindows(desktop);
    const hidden = this.hiddenByShowDesktop.get(desktop) ?? [];
    this.hiddenByShowDesktop.delete(desktop);
    if (hidden.length > 0) {
      for (const id of hidden) {
        const window = this.windowsById.get(id);
        if (window?.state[WIN_DESKTOP].peek() === desktop) {
          this.setMinimized(window, false);
        }
      }
      return;
    }
    for (const window of windows) {
      if (!window.state[WIN_MINIMIZED]()) {
        hidden.push(window.id);
        this.setMinimized(window, true);
      }
    }
    if (hidden.length > 0) this.hiddenByShowDesktop.set(desktop, hidden);
  }

  /** Show a window and give it the keyboard. Used by Alt+Tab and the taskbar. */
  public activate(window: WaylandWindow): void {
    if (this.windowById(window.id) !== window || this.closing.has(window.id))
      return;
    if (this.virtualPlacement(window)) {
      if (window.state[WIN_MINIMIZED]()) this.setMinimized(window, false);
      else window.focus();
      return;
    }
    const desktop = window.state[WIN_DESKTOP].peek();
    if (this.desktopsEnabled) {
      const owner = this.workspaceOutput(desktop);
      const output =
        owner && Object.hasOwn(this.outputWorkspaces.peek(), owner)
          ? owner
          : this.outputName();
      if (!output) return;
      this.cancelTilingResize();
      this.cancelTileGesture();
      const previous = this.focusedWindow();
      if (previous !== window) previous?.unfocus();
      this.visitWorkspace(desktop, output);
    }
    if (this.groups.isAwayPeek(window.id)) {
      this.showTab(window);
      return;
    }
    if (window.state[WIN_MINIMIZED]()) {
      this.setMinimized(window, false);
      return;
    }
    window.focus();
  }

  /** Give the keyboard to the front window that is not minimised. */
  private focusTopWindow(): void {
    for (const window of this.recentWindows()) {
      if (!window.state[WIN_MINIMIZED]()) {
        window.focus();
        return;
      }
    }
  }

  /** The window that has the keyboard, if any. */
  public focusedWindow(): WaylandWindow | undefined {
    for (const window of this.recentWindows("all")) {
      if (
        window.isFocused() &&
        (this.isWorkspaceVisible(window.state[WIN_DESKTOP].peek()) ||
          this.virtualPlacement(window))
      ) {
        return window;
      }
    }
    return undefined;
  }

  // ----- groups -----------------------------------------------------------

  /**
   * `window` takes `from`'s place: its rectangle, its maximised or snapped
   * state, shown and not minimised. Used when a tab replaces another.
   */
  private takePlace(window: WaylandWindow, from: WaylandWindow): void {
    if (window === from) {
      return;
    }
    const maximized = from.state[WIN_MAXIMIZED]();
    window.state[WIN_RESTORE_RECT].set(from.state[WIN_RESTORE_RECT]());
    window.state[WIN_SNAPPED].set(from.state[WIN_SNAPPED]());
    window.state[WIN_RECT].set(snapshotRect(from.state[WIN_RECT]()));
    if (window.state[WIN_MAXIMIZED]() !== maximized) {
      window.state[WIN_MAXIMIZED].set(maximized);
      if (maximized) {
        window.maximize();
      } else {
        window.unmaximize();
      }
    }
    // The tab it replaces is hidden by its group, not minimised: it shows
    // again as it was when its tab is chosen.
    window.state[WIN_MINIMIZED].set(from.state[WIN_MINIMIZED]());
    from.state[WIN_MINIMIZED].set(false);
    if (this.tiling.peek()) {
      const place = this.desktopPlacement.get(from.id);
      if (place) this.desktopPlacement.set(window.id, place);
      const float = this.tilingFloating.get(from.id);
      if (float) this.tilingFloating.set(window.id, float);
      if (from.state[WIN_TILED].peek()) window.state[WIN_TILED].set(true);
    }
    this.resetVisual(window);
    this.resetVisual(from);
  }

  /** Show `window`'s tab in its group, give it the keyboard. */
  public showTab(window: WaylandWindow): void {
    const before = this.groups.activate(window.id);
    const shown = this.windowsById.get(before);
    if (shown && shown !== window) {
      this.takePlace(window, shown);
      this.reflowTiles();
    }
    if (window.state[WIN_MINIMIZED]()) {
      this.setMinimized(window, false);
      return;
    }
    this.raise(window);
    window.focus();
  }

  /** The tab `step` places from the one shown (Super+Ctrl+Left or Right). */
  public nextTab(window: WaylandWindow, step: number): void {
    const next = this.windowsById.get(this.groups.neighbour(window.id, step));
    if (next && next !== window) {
      this.showTab(next);
    }
  }

  /**
   * Take the window out of its group. If it was the shown tab, the next one
   * takes its place and is returned.
   */
  private leaveGroup(window: WaylandWindow): WaylandWindow | null {
    if (!this.groups.isGrouped(window.id)) {
      return null;
    }
    const id = this.containerId(window);
    const remaining = this.groups
      .membersPeek(window.id)
      .find((member) => member !== window.id);
    const wasAway = this.groups.isAwayPeek(window.id);
    const nextId = this.groups.remove(window.id);
    if (remaining) {
      const member = this.windowById(remaining);
      if (member) this.tileLayout.replace(id, this.containerId(member));
    }
    const next = nextId ? this.windowsById.get(nextId) : undefined;
    if (!next) {
      return null;
    }
    if (!wasAway) {
      this.takePlace(next, window);
      this.raise(next);
    }
    return next;
  }

  /** Super+Ctrl+Down: the shown tab leaves its group, a little aside. */
  public detachTab(window: WaylandWindow): void {
    if (!this.groups.isGrouped(window.id)) {
      return;
    }
    this.cancelTilingResize();
    const next = this.leaveGroup(window);
    if (this.tiling.peek()) {
      this.reflowTiles();
      window.focus();
      return;
    }
    if (window.state[WIN_MAXIMIZED]()) {
      this.setMaximized(window, false);
    }
    const rect = snapshotRect(window.state[WIN_RECT]());
    window.state[WIN_RECT].set({
      ...rect,
      x: rect.x + DETACH_OFFSET_PX,
      y: rect.y + DETACH_OFFSET_PX,
    });
    window.state[WIN_SNAPPED].set(null);
    if (next) {
      this.raise(window);
    }
    window.focus();
  }

  /**
   * The drop a drag would make with the pointer at `point`: the caption of
   * the front window there, and the tab place under the pointer. null when
   * the pointer is over no caption, or over another part of a window (the
   * windows of `dragged`'s group are looked through).
   */
  private dropAt(
    point: { x: number; y: number },
    dragged: WaylandWindow,
  ): DropTarget | null {
    // Front to back: the first window under the pointer is the one seen.
    for (const window of this.frontToBack.peek()) {
      if (
        this.groups.sameGroup(window.id, dragged.id) ||
        !this.isWorkspaceVisible(window.state[WIN_DESKTOP].peek()) ||
        this.closing.has(window.id) ||
        this.groups.isAwayPeek(window.id) ||
        window.state[WIN_MINIMIZED]() ||
        window.state[WIN_FULLSCREEN]()
      ) {
        continue;
      }
      const rect = window.state[WIN_RECT]();
      const x = read(rect.x);
      const y = read(rect.y);
      const width = read(rect.width);
      const height = read(rect.height);
      if (
        point.x < x ||
        point.x >= x + width ||
        point.y < y ||
        point.y >= y + height
      ) {
        continue;
      }
      // A client-decorated window: our strip if it has one, else its own
      // title bar, taken as as tall as our caption.
      const metrics = frameMetrics();
      const caption = frameCaption(window);
      if (
        point.y >= y + caption ||
        (metrics === I3_DESKTOP_METRICS &&
          point.x >= x + width - metrics.tabsRight)
      ) {
        // The pointer is on this window, not on a caption with tabs.
        return null;
      }
      const members = this.groups.membersPeek(window.id);
      // Never a window that draws its own title bar, whatever the Control
      // Panel says: the tab strip would sit over or under that bar.
      if (
        !this.canTab(this.groups.membersPeek(dragged.id)) ||
        !this.canTab(members)
      ) {
        return null;
      }
      if (
        !canGroup(
          this.appIdsOf(this.groups.membersPeek(dragged.id)),
          this.appIdsOf(members),
        )
      ) {
        // The caption seen does not take it: no ghost tab, and the window
        // in front hides the captions behind it.
        return null;
      }
      const tabs = members.length;
      const scroll = this.groups.scrollPeek(window.id);
      const layout = stripLayout(
        width,
        tabs + 1,
        metrics,
        scroll.first,
        members.indexOf(this.groups.activeOf(window.id)),
        scroll.follow,
      );
      const index = tabAt(point.x - x, layout, tabs + 1);
      return { dragged: dragged.id, target: window.id, index };
    }
    return null;
  }

  /**
   * Put `ids` (in order) among the tabs of the drop's target, at its place,
   * and show `shown` in the place of the tab shown before.
   */
  private dropInto(
    ids: string[],
    drop: DropTarget,
    shown: WaylandWindow,
  ): void {
    const before = this.windowsById.get(this.groups.activeOf(drop.target));
    const target = before && this.containerId(before);
    for (const id of ids) {
      const window = this.windowById(id);
      if (window) this.tileLayout.forget(this.containerId(window));
    }
    if (
      before &&
      shown.state[WIN_DESKTOP].peek() !== before.state[WIN_DESKTOP].peek()
    )
      this.moveGroup(
        shown,
        before.state[WIN_DESKTOP].peek(),
        this.outputOf(before),
        false,
      );
    ids.forEach((id, at) => {
      this.groups.join(id, drop.target, drop.index + at);
    });
    this.groups.activate(shown.id);
    if (before) {
      if (target) this.tileLayout.replace(target, this.containerId(shown));
      this.takePlace(shown, before);
    }
    this.reflowTiles();
    this.raise(shown);
    shown.focus();
  }

  /**
   * Dialogs keep their own frame so they can stay over their parent.
   */
  private canTab(ids: readonly string[]): boolean {
    return ids.every((id) => {
      const window = this.windowsById.get(id);
      return (
        window !== undefined &&
        !usesClientDecoration(window) &&
        !this.requiresFloating(window)
      );
    });
  }

  /**
   * The app id of each of `ids`, null when unknown: the one read while the
   * window lived when its client has gone.
   */
  private appIdsOf(ids: readonly string[]): (string | null)[] {
    return ids.map(
      (id) => this.windowsById.get(id)?.appId() ?? this.appIds.get(id) ?? null,
    );
  }

  /**
   * A new window of a program in TABBED_PROGRAMS opens as a tab of the
   * window used last, when that one is of the same program (its "new tab"
   * key opened it) and the Control Panel lets it (`opensAsTab`). Started from
   * elsewhere, it opens alone.
   */
  private openAsTab(window: WaylandWindow): void {
    const appId = window.appId();
    if (!appId || !opensAsTab(appId) || !this.canTab([window.id])) {
      return;
    }
    const host = this.recentWindows().find((other) => other !== window);
    if (
      !host ||
      host.appId() !== appId ||
      this.closing.has(host.id) ||
      host.state[WIN_MINIMIZED]()
    ) {
      return;
    }
    const members = this.groups.membersPeek(host.id);
    if (!this.canTab(members)) {
      return;
    }
    // The host can be in a group of other programs, made while "Group any
    // windows as tabs" was on: terminal tabs alone do not grow it.
    if (!canGroup([appId], this.appIdsOf(members))) {
      return;
    }
    const tabs = members.length;
    this.dropInto(
      [window.id],
      { dragged: window.id, target: host.id, index: tabs },
      window,
    );
  }

  /**
   * A press on a tab (themes/tabs.tsx). ShojiWM goes on with a move of the
   * frame's window (a press on a caption is one); `onWindowMove` turns it
   * into the tab's: a click shows it, a drag along the strip moves it among
   * its tabs, out of the strip the window leaves its group and follows the
   * pointer, and over another caption it would join that group.
   */
  public pressTab(tab: WaylandWindow): void {
    this.tabPress = tab.id;
  }

  /** The move of a frame started by a press on one of its tabs. */
  private moveTab(event: WindowMoveEvent, drag: TabDrag): void {
    const tab = drag.tab;
    const host = event.window;
    const point = event.currentPointer;
    const end = (): void => {
      this.groups.setDrop(null);
      this.tabDrag = null;
    };
    if (event.phase === "cancel") {
      end();
      return;
    }
    if (!drag.detached && this.isClick(event)) {
      if (event.phase === "end") {
        end();
        this.showTab(tab);
      }
      return;
    }
    if (!drag.detached) {
      const own = this.ownStripAt(point, tab, host);
      if (own) {
        this.groups.setDrop(own);
        if (event.phase === "end") {
          end();
          const container = this.containerId(tab);
          this.groups.reorder(tab.id, own.index);
          this.tileLayout.replace(container, this.containerId(tab));
          this.reflowTiles();
        }
        return;
      }
      // Out of the strip: the tab leaves its group, at the frame's size,
      // the pointer where it held the caption.
      const rect = snapshotRect(host.state[WIN_RECT]());
      drag.grabX = clamp(event.startPointer.x - rect.x, 0, rect.width);
      drag.grabY = clamp(event.startPointer.y - rect.y, 0, frameCaption(host));
      const wasAway = this.groups.isAwayPeek(tab.id);
      this.leaveGroup(tab);
      if (wasAway) {
        this.takePlace(tab, host);
        host.state[WIN_MINIMIZED].set(false);
      }
      if (this.tiling.peek()) {
        this.tileLayout.setFloating(tab.id, true);
        this.reflowTiles();
      }
      if (tab.state[WIN_MAXIMIZED]()) {
        const restore = tab.state[WIN_RESTORE_RECT]() ?? rect;
        tab.state[WIN_MAXIMIZED].set(false);
        tab.unmaximize();
        tab.state[WIN_RECT].set(snapshotRect(restore));
        drag.grabX = Math.min(drag.grabX, read(restore.width) / 2);
      }
      tab.state[WIN_SNAPPED].set(null);
      drag.detached = true;
      this.raise(tab);
      tab.focus();
    }
    const rect = snapshotRect(tab.state[WIN_RECT]());
    tab.state[WIN_RECT].set({
      ...rect,
      x: Math.round(point.x - drag.grabX),
      y: Math.round(point.y - drag.grabY),
    });
    const drop = this.dropAt(point, tab);
    this.groups.setDrop(drop);
    if (event.phase === "end") {
      end();
      if (drop) {
        this.dropInto([tab.id], drop, tab);
      } else {
        this.finishOutputDrag(tab, event.outputName);
      }
    }
  }

  /**
   * While a tab is dragged along its own strip: its new place there, as a
   * drop on its own group. null once the pointer is off the strip.
   */
  private ownStripAt(
    point: { x: number; y: number },
    window: WaylandWindow,
    shown: WaylandWindow,
  ): DropTarget | null {
    const metrics = frameMetrics();
    const rect = shown.state[WIN_RECT]();
    const x = read(rect.x);
    const y = read(rect.y);
    const width = read(rect.width);
    const caption = frameCaption(shown);
    // A little slack above and below, so a drag along the strip stays on it.
    if (
      point.x < x ||
      point.x >= x + width ||
      (metrics === I3_DESKTOP_METRICS &&
        point.x >= x + width - metrics.tabsRight) ||
      point.y < y - 12 ||
      point.y >= y + caption + 12
    ) {
      return null;
    }
    const members = this.groups.membersPeek(window.id);
    const others = members.length - 1;
    const scroll = this.groups.scrollPeek(window.id);
    const layout = stripLayout(
      width,
      others + 1,
      metrics,
      scroll.first,
      members.indexOf(shown.id),
      scroll.follow,
    );
    const index = tabAt(point.x - x, layout, others + 1);
    return { dragged: window.id, target: shown.id, index };
  }

  // ----- client requests --------------------------------------------------

  public onMaximizeRequest(event: WindowMaximizeRequestEvent): void {
    // The first commit reads the client's maximize state after placing the window.
    // Before then, the restore rectangle can have zero size.
    if (!event.window.state[WIN_PLACED].peek()) return;
    if (event.window.state[WIN_TILED].peek()) {
      if (event.maximized && event.source !== "api") event.window.unmaximize();
      return;
    }
    if (event.window.state[WIN_MAXIMIZED]() === event.maximized) {
      return;
    }
    this.applyMaximized(event.window, event.maximized);
  }

  public onMinimizeRequest(event: WindowMinimizeRequestEvent): void {
    if (
      !event.minimized &&
      !this.isWorkspaceVisible(event.window.state[WIN_DESKTOP].peek())
    ) {
      this.activate(event.window);
      return;
    }
    this.setMinimized(event.window, event.minimized);
  }

  public onFullscreenRequest(event: WindowFullscreenRequestEvent): void {
    if (event.window.state[WIN_FULLSCREEN]() === event.fullscreen) {
      return;
    }
    this.applyFullscreen(event.window, event.fullscreen, event.outputName);
  }

  public onActivateRequest(event: WindowActivateRequestEvent): void {
    this.activate(event.window);
  }
}
