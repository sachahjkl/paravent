/**
 * Alt+Tab: a panel of live window thumbnails, as on Windows 7.
 *
 * The panel is built with ShojiWM's output composition: one render texture
 * per window, drawn in a grid over a translucent card. While it is open an
 * input grab takes the keyboard and the pointer, so Tab, the arrow keys, the
 * wheel and a click all pick a window without reaching the windows below.
 *
 * A composition draws no text: each window's title, under its thumbnail, is
 * the shell's (crates/shell, dialogs/alt_tab.rs), on the overlay layer, which the panel's
 * composition draws over itself. The panel tells the shell where its cells
 * are and their titles (`announce`).
 */

import { createOverview } from "./overview";
import { motion } from "./motion";
import { switcherInitialIndex, switcherPage } from "./window-switching";
import {
  COMPOSITOR,
  LayerPopups,
  Plane,
  Scene3D,
  pickPlane,
  screenCamera,
  transform3d,
  Layers,
  Solid,
  TextureView,
  Windows,
  animationVariable,
  computed,
  createAnimationController,
  cubicBezier,
  markRuntimeDirty,
  outputLogicalSize,
  renderTexture,
  signal,
  type CompositionRenderable,
  type InputGrab,
  type OutputInfo,
  type ReadonlySignal,
  type WaylandWindow,
} from "shoji_wm";
import {
  WIN_DESKTOP,
  WIN_FULLSCREEN,
  WIN_MAXIMIZED,
  WIN_MINIMIZED,
  WIN_SNAPPED,
  type FloatingWindowManager,
} from "./window-manager";

/** Sizes of the panel, in logical pixels. */
const PANEL = {
  cellWidth: 168,
  /** The thumbnail's part of a cell. */
  cellHeight: 126,
  /** The title's part, under the thumbnail. */
  titleHeight: 22,
  gap: 8,
  padding: 16,
  /** Space kept between a thumbnail and the edge of its cell. */
  cellInset: 7,
} as const;

/** Margin left around a window inside its texture, for the drop shadow. */
const TEXTURE_MARGIN = 40;
/** A composition may declare at most 64 textures. Stay well under it. */
const MAX_WINDOWS = 24;
const REVEAL = animationVariable("flip-reveal");
const POSITION = animationVariable("flip-position");
const glide = cubicBezier(0.32, 0.18, 0.28, 1);

function wrap(index: number, count: number): number {
  return ((index % count) + count) % count;
}

interface Session {
  flip: boolean;
  fill?: { source: WaylandWindow; side: "left" | "right" };
  showWorkspaces: boolean;
  outputName: string;
  windows: WaylandWindow[];
  index: number;
  hovered?: number;
  menu?: ActionMenu;
}

interface ActionMenu {
  x: number;
  y: number;
  width: number;
  row: number;
  selected: number;
  window: WaylandWindow;
  actions: { title: string; icon: string; run: () => void }[];
}

interface CellLayout {
  x: number;
  y: number;
  width: number;
  height: number;
}

interface PanelLayout {
  x: number;
  y: number;
  width: number;
  height: number;
  cells: CellLayout[];
}

function panelColumns(region: number): number {
  const available = Math.max(
    PANEL.cellWidth,
    region * 0.92 - PANEL.padding * 2,
  );
  return Math.max(
    1,
    Math.floor((available + PANEL.gap) / (PANEL.cellWidth + PANEL.gap)),
  );
}

function panelLayout(
  output: OutputInfo,
  count: number,
  side?: "left" | "right",
): PanelLayout {
  const { width: outputWidth, height: outputHeight } =
    outputLogicalSize(output);
  const region = side ? outputWidth / 2 : outputWidth;
  const columns = Math.min(count, panelColumns(region));
  const rows = Math.ceil(count / columns);

  const width =
    PANEL.padding * 2 + columns * PANEL.cellWidth + (columns - 1) * PANEL.gap;
  const cellHeight = PANEL.cellHeight + PANEL.titleHeight;
  const height = PANEL.padding * 2 + rows * cellHeight + (rows - 1) * PANEL.gap;
  const x = Math.round((side === "right" ? region : 0) + (region - width) / 2);
  const y = Math.round((outputHeight - height) / 2);

  const cells: CellLayout[] = [];
  for (let index = 0; index < count; index++) {
    const column = index % columns;
    const row = Math.floor(index / columns);
    cells.push({
      x: x + PANEL.padding + column * (PANEL.cellWidth + PANEL.gap),
      y: y + PANEL.padding + row * (cellHeight + PANEL.gap),
      width: PANEL.cellWidth,
      height: cellHeight,
    });
  }

  return { x, y, width, height, cells };
}

function grid(output: OutputInfo, current: Session) {
  const { width, height } = outputLogicalSize(output);
  const rows = Math.max(
    1,
    Math.floor(
      (height - PANEL.padding * 2 + PANEL.gap) /
        (PANEL.cellHeight + PANEL.titleHeight + PANEL.gap),
    ),
  );
  const page = current.fill
    ? { first: 0, count: current.windows.length }
    : switcherPage(
        current.windows.length,
        current.index,
        Math.min(MAX_WINDOWS, panelColumns(width) * rows),
      );
  return {
    ...panelLayout(output, page.count, current.fill?.side),
    first: page.first,
    windows: current.windows.slice(page.first, page.first + page.count),
  };
}

/** What the shell draws over the panel: each cell's title, in the output's logical pixels. */
export interface AltTabTitles {
  output: string;
  selected: number;
  titleHeight: number;
  cells: {
    x: number;
    y: number;
    width: number;
    title: string;
    icon?: string;
    workspace?: number;
  }[];
}

export interface AltTab {
  enableDesktops(enabled: boolean): void;
  enableFlip(enabled: boolean): void;
  setCurrentWorkspaceOnly(enabled: boolean): void;
  /** Open the panel, or step through it when it is already open. */
  open(step: number): void;
  /** The composition of one output, or `null` when the panel is closed. */
  compose(output: OutputInfo): CompositionRenderable | null;
  /** `true` while window blur must be left out (see the module comment). */
  blurSuspended: ReadonlySignal<boolean>;
  /** Id of the window the panel has selected, or `null`. */
  selectedWindowId: ReadonlySignal<string | null>;
}

export function createAltTab(
  manager: FloatingWindowManager,
  announce: (titles: AltTabTitles | null) => void,
): AltTab {
  const [session, setPanel] = signal<Session | null>(null);
  const [leaving, setLeaving] = signal<Session | null>(null);
  const animation = createAnimationController(markRuntimeDirty);
  const reveal = animation.variable(REVEAL);
  const position = animation.variable(POSITION);
  let currentWorkspaceOnly = false;
  let destination = 0;
  const overview = createOverview(manager, announce);

  function resetFlip(): void {
    animation.stop(REVEAL);
    animation.stop(POSITION);
    setLeaving(null);
  }

  function exitFlip(current: Session): void {
    const duration = motion(190 * reveal.peek());
    if (!duration || !COMPOSITOR.output.get(current.outputName)) {
      resetFlip();
      return;
    }
    setLeaving(current);
    void animation
      .start(REVEAL, { duration, to: 0, easing: glide })
      .then((done) => {
        if (done && leaving.peek() === current) resetFlip();
      });
  }

  /** Sets the panel's state and tells the shell its titles (null: closed). */
  function setSession(next: Session | null): void {
    setPanel(next);
    const output = next ? COMPOSITOR.output.get(next.outputName) : undefined;
    if (!next || !output) {
      announce(null);
      return;
    }
    if (next.menu) {
      const { x, y, width, row, window, actions, selected } = next.menu;
      announce({
        output: output.name,
        selected: selected + 1,
        titleHeight: row,
        cells: [
          { title: window.title.peek(), icon: "heading" },
          ...actions,
        ].map(({ title, icon }, i) => ({
          x,
          y: y + i * row,
          width,
          title,
          icon,
        })),
      });
      return;
    }
    if (next.flip) {
      const { width, height } = outputLogicalSize(output);
      announce({
        output: output.name,
        selected: 0,
        titleHeight: PANEL.titleHeight,
        cells: [
          {
            x: Math.round(width * 0.2),
            y: Math.round(height * 0.91),
            width: Math.round(width * 0.6),
            title: next.windows[next.hovered ?? next.index].title.peek(),
          },
        ],
      });
      return;
    }
    const { cells, first, windows } = grid(output, next);
    announce({
      output: next.outputName,
      selected: next.index - first,
      titleHeight: PANEL.titleHeight,
      cells: windows.map((window, index) => ({
        x: cells[index].x,
        y: cells[index].y + PANEL.cellHeight,
        width: cells[index].width,
        title: window.title.peek(),
        workspace: next.showWorkspaces
          ? window.state[WIN_DESKTOP].peek() + 1
          : undefined,
      })),
    });
  }
  let grab: InputGrab | null = null;
  COMPOSITOR.event.onOutputChange(({ outputs, changed }) => {
    const current = session.peek();
    if (!current) return;
    if (!outputs.some((output) => output.name === current.outputName)) {
      close(false);
    } else if (changed.some((output) => output.name === current.outputName)) {
      if (current.menu) close(false);
      else setSession(current);
    }
  });
  let pickStack: ((x: number, y: number) => number | null) | null = null;

  function close(activate: boolean, clicked?: number): void {
    const current = session.peek();
    if (current?.flip) exitFlip({ ...current, menu: undefined });
    setSession(null);
    pickStack = null;
    grab?.release();
    grab = null;
    if (!current) {
      return;
    }
    const window = current.windows[clicked ?? current.index];
    if (activate && window && manager.windowById(window.id) === window) {
      if (current.fill) {
        const { source, side } = current.fill;
        if (
          !COMPOSITOR.output.get(current.outputName) ||
          manager.windowById(source.id) !== source ||
          source.state[WIN_SNAPPED].peek() !==
            (side === "left" ? "right" : "left") ||
          window.state[WIN_FULLSCREEN].peek()
        )
          return;
        manager.snap(window, side, current.outputName);
      }
      manager.activate(window);
    }
  }

  function step(delta: number): void {
    const current = session.peek();
    if (!current) {
      return;
    }
    const count = current.windows.length;
    if (count === 1) return;
    const index = wrap(current.index + delta, count);
    if (current.flip) {
      // Keep the destination unwrapped so a step across zero travels one slot.
      destination += delta;
      const duration = motion(285);
      if (duration) {
        void animation.start(POSITION, {
          to: destination,
          duration,
          easing: glide,
        });
      } else {
        animation.set(POSITION, destination);
      }
    }
    setSession({ ...current, index, hovered: undefined });
  }

  function selectAt(x: number, y: number): number | null {
    const current = session.peek();
    if (!current) {
      return null;
    }
    const output = COMPOSITOR.output.get(current.outputName);
    if (!output) {
      return null;
    }
    const localX = x - output.position.x;
    const localY = y - output.position.y;
    if (current.flip) return pickStack?.(localX, localY) ?? null;
    const { cells, first } = grid(output, current);
    for (const [index, cell] of cells.entries()) {
      if (
        localX >= cell.x &&
        localX < cell.x + cell.width &&
        localY >= cell.y &&
        localY < cell.y + cell.height
      ) {
        return first + index;
      }
    }
    return null;
  }

  function showMenu(
    current: Session,
    index: number,
    x: number,
    y: number,
  ): void {
    const output = COMPOSITOR.output.get(current.outputName);
    const window = current.windows[index];
    if (!output || manager.windowById(window.id) !== window)
      return close(false);
    const actions: ActionMenu["actions"] = [
      {
        title: "Switch to",
        icon: "switch",
        run: () => manager.activate(window),
      },
    ];
    if (!window.state[WIN_MINIMIZED].peek()) {
      actions.push({
        title: "Minimize",
        icon: "minimize",
        run: () => manager.setMinimized(window, true),
      });
    }
    if (window.state[WIN_FULLSCREEN].peek()) {
      actions.push({
        title: "Exit full screen",
        icon: "exit-fullscreen",
        run: () => manager.setFullscreen(window, false),
      });
    } else if (window.isResizable.peek() && !window.isTransient.peek()) {
      const maximized = window.state[WIN_MAXIMIZED].peek();
      actions.push({
        title: maximized ? "Restore" : "Maximize",
        icon: maximized ? "restore" : "maximize",
        run: () => {
          manager.activate(window);
          manager.setMaximized(window, !maximized);
        },
      });
      for (const side of ["left", "right"] as const) {
        actions.push({
          title: "Snap " + side,
          icon: "snap-" + side,
          run: () => {
            manager.activate(window);
            manager.snap(window, side, current.outputName);
          },
        });
      }
    }
    actions.push({
      title: "Close window",
      icon: "close",
      run: () => window.close(),
    });
    const size = outputLogicalSize(output);
    const width = Math.min(224, size.width - 12);
    const row = Math.min(
      30,
      Math.floor((size.height - 12) / (actions.length + 1)),
    );
    const menu = {
      x: Math.max(6, Math.min(x - output.position.x, size.width - width - 6)),
      y: Math.max(
        6,
        Math.min(
          y - output.position.y,
          size.height - row * (actions.length + 1) - 6,
        ),
      ),
      width,
      row,
      window,
      actions,
      selected: -1,
    };
    setSession({ ...current, hovered: index, menu });
  }

  function menuRow(menu: ActionMenu, x: number, y: number): number {
    const current = session.peek();
    const output = current && COMPOSITOR.output.get(current.outputName);
    if (!output) return -1;
    const dx = x - output.position.x - menu.x;
    const index = Math.floor((y - output.position.y - menu.y) / menu.row) - 1;
    return dx >= 0 && dx < menu.width && menu.actions[index] ? index : -1;
  }

  function choose(menu: ActionMenu, index: number): void {
    close(false);
    if (manager.windowById(menu.window.id) === menu.window)
      menu.actions[index]?.run();
  }

  manager.suggest = (source, side, output) => {
    if (!session.peek()) open(0, { source, side }, output);
  };

  function open(
    delta: number,
    fill?: Session["fill"],
    outputName = manager.outputName(),
    flip = false,
  ): void {
    const current = session.peek();
    if (current) {
      step(delta);
      return;
    }

    const altTab = !fill && !flip;
    const showWorkspaces =
      altTab && manager.desktopsEnabled && !currentWorkspaceOnly;
    let windows = manager.recentWindows(showWorkspaces ? "all" : undefined);
    if (fill) {
      windows = windows.filter(
        (w) =>
          w !== fill.source &&
          w.isResizable.peek() &&
          !w.isTransient.peek() &&
          !w.state[WIN_FULLSCREEN].peek(),
      );
    }
    if (!altTab) windows = windows.slice(0, MAX_WINDOWS);
    const focused = altTab ? manager.focusedWindow() : undefined;
    if (
      windows.length === 0 ||
      (altTab && windows.length === 1 && windows[0] === focused)
    ) {
      return;
    }
    if (!outputName) {
      return;
    }

    if (fill) {
      const output = COMPOSITOR.output.get(outputName);
      if (!output) return;
      const { height } = outputLogicalSize(output);
      const available = height - PANEL.padding * 2;
      const panel = panelLayout(output, windows.length, fill.side);
      const visible = panel.cells.filter(
        (c) => c.y + c.height - panel.y - PANEL.padding <= available,
      );
      if (!visible.length) return;
      windows.length = visible.length;
    }
    const count = windows.length;
    resetFlip();
    if (flip) {
      destination = wrap(delta, count);
      animation.set(POSITION, destination);
      const duration = motion(300);
      if (duration) {
        void animation.start(REVEAL, {
          from: 0,
          to: 1,
          duration,
          easing: glide,
        });
      } else {
        animation.set(REVEAL, 1);
      }
    }
    setSession({
      flip,
      fill,
      showWorkspaces,
      outputName,
      windows,
      index: altTab
        ? switcherInitialIndex(
            count,
            focused ? windows.indexOf(focused) : -1,
            delta,
          )
        : wrap(delta, count),
    });

    let scroll = 0;
    grab = COMPOSITOR.input.grab({
      onKey(event) {
        const current = session.peek();
        if (current?.menu) {
          if (event.state === "released") return;
          const menu = current.menu;
          const count = menu.actions.length;
          if (event.key === "Escape") {
            if (event.modifiers.super)
              setSession({ ...current, menu: undefined, hovered: undefined });
            else close(false);
          } else if (event.key === "Return" || event.key === "space") {
            choose(menu, Math.max(0, menu.selected));
          } else if (event.key === "Down" || event.key === "Up") {
            const selected =
              event.key === "Down"
                ? wrap(menu.selected + 1, count)
                : wrap(Math.max(0, menu.selected) - 1, count);
            setSession({ ...current, menu: { ...menu, selected } });
          }
          return;
        }
        if (event.state === "released") {
          const modifier = flip ? "Super" : "Alt";
          if (
            !fill &&
            (event.key === modifier + "_L" || event.key === modifier + "_R")
          ) {
            close(true);
          }
          return;
        }
        switch (event.key) {
          case "Tab":
          case "ISO_Left_Tab":
            step(event.modifiers.shift ? -1 : 1);
            break;
          case "Right":
          case "Down":
            step(1);
            break;
          case "Left":
          case "Up":
            step(-1);
            break;
          case "Return":
          case "space":
            close(true);
            break;
          case "Escape":
            close(false);
            break;
          default:
            break;
        }
      },
      onScroll(event) {
        if (session.peek()?.menu) return;
        const vertical = Math.abs(event.deltaY) >= Math.abs(event.deltaX);
        const ticks = vertical ? event.discreteY : event.discreteX;
        const pixels = vertical ? event.deltaY : event.deltaX;
        const delta = ticks ? ticks / 120 : pixels / 48;
        if (scroll * delta < 0 || !delta) scroll = 0;
        scroll += delta;
        const steps = Math.trunc(scroll);
        if (steps) {
          scroll -= steps;
          step(steps);
        }
      },
      onPointerMotion(event) {
        const current = session.peek();
        if (!current) return;
        if (current.menu) {
          const selected = menuRow(
            current.menu,
            event.position.x,
            event.position.y,
          );
          if (selected !== current.menu.selected)
            setSession({ ...current, menu: { ...current.menu, selected } });
          return;
        }
        const index = selectAt(event.position.x, event.position.y);
        if (current.flip) {
          const hovered = index ?? undefined;
          if (current.hovered !== hovered) setSession({ ...current, hovered });
        } else if (index !== null && index !== current.index) {
          setSession({ ...current, index });
        }
      },
      onPointerButton(event) {
        if (event.state !== "pressed") {
          return;
        }
        const current = session.peek();
        if (!current) return;
        const { x, y } = event.position;
        if (current.menu) {
          choose(
            current.menu,
            event.button === 272 ? menuRow(current.menu, x, y) : -1,
          );
          return;
        }
        const index = selectAt(x, y);
        if (flip && event.button === 273 && index !== null) {
          showMenu(current, index, x, y);
          return;
        }
        if (index === null || (flip && event.button !== 272)) {
          close(false);
          return;
        }
        close(true, index);
      },
      onCancel() {
        grab = null;
        resetFlip();
        setSession(null);
        pickStack = null;
      },
    });
  }

  function preview(output: OutputInfo, window: WaylandWindow) {
    const rect = window.rect;
    const textureWidth = rect.width + TEXTURE_MARGIN * 2;
    const textureHeight = rect.height + TEXTURE_MARGIN * 2;
    const texture = renderTexture({
      key: `alt-tab-${window.id}`,
      width: textureWidth,
      height: textureHeight,
      content: (
        // ShojiWM culls explicit windows against the shifted texture bounds.
        <Windows
          windows={[window]}
          offsetX={output.position.x - rect.x + TEXTURE_MARGIN}
          offsetY={output.position.y - rect.y + TEXTURE_MARGIN}
        />
      ),
    });

    return { texture, textureWidth, textureHeight };
  }

  function thumbnail(
    output: OutputInfo,
    window: WaylandWindow,
    cell: CellLayout,
  ): CompositionRenderable {
    const { texture, textureWidth, textureHeight } = preview(output, window);
    const boxWidth = cell.width - PANEL.cellInset * 2;
    // (the thumbnail's part of the cell: the title is under it)
    const boxHeight = PANEL.cellHeight - PANEL.cellInset * 2;
    const scale = Math.min(
      boxWidth / Math.max(1, textureWidth),
      boxHeight / Math.max(1, textureHeight),
      1,
    );
    const width = Math.round(textureWidth * scale);
    const height = Math.round(textureHeight * scale);

    return (
      <TextureView
        texture={texture}
        x={Math.round(cell.x + (cell.width - width) / 2)}
        y={Math.round(cell.y + (PANEL.cellHeight - height) / 2)}
        width={width}
        height={height}
      />
    );
  }

  function stack(output: OutputInfo, current: Session): CompositionRenderable {
    const { width, height } = outputLogicalSize(output);
    const progress = reveal();
    const cursor = position();
    const front = Math.floor(cursor);
    const count = Math.min(6, current.windows.length);
    const last = cursor === front ? count - 1 : count;
    const camera = screenCamera(output);
    const previews = new Map<number, ReturnType<typeof preview>>();
    const planes = Array.from({ length: last + 1 }, (_, i) => {
      const slot = front + last - i;
      const depth = slot - cursor;
      const index = wrap(slot, current.windows.length);
      const window = current.windows[index];
      const image = previews.get(index) ?? preview(output, window);
      previews.set(index, image);
      const { texture, textureWidth, textureHeight } = image;
      const fit = Math.min(
        (width * 0.57) / textureWidth,
        (height * 0.61) / textureHeight,
        1.5,
      );
      const scale = 1 + (fit - 1) * progress;
      const fly = Math.max(0, -depth);
      const rect = window.rect;
      const x = rect.x - output.position.x + rect.width / 2 - width / 2;
      const y = height / 2 - (rect.y - output.position.y + rect.height / 2);
      const opacity = Math.min(1, count - depth, 1 - fly * fly);
      const transform = transform3d()
        .translate(
          x * (1 - progress) +
            width * (0.105 - depth * 0.094 + fly * 0.32) * progress,
          y * (1 - progress) +
            height * (depth * 0.055 - 0.045 - fly * 0.14) * progress,
          -height * (0.08 + depth * 0.092 - fly * 0.16) * progress,
        )
        .rotateY((-25 - fly * 18) * progress);
      return {
        index,
        opacity:
          opacity *
          progress *
          (current.hovered === undefined
            ? 1 - Math.max(0, depth) * 0.08
            : current.hovered === index
              ? 1
              : 0.65),
        texture,
        transform,
        width: textureWidth * scale,
        height: textureHeight * scale,
        hit: {
          transform,
          width: window.rect.width * scale,
          height: window.rect.height * scale,
        },
      };
    });
    if (!leaving()) {
      const visible = planes.filter((plane) => plane.opacity > 0.1);
      const targets = visible.map((plane) => plane.hit);
      pickStack = (x, y) => {
        const hit = pickPlane(camera, { width, height }, targets, x, y);
        return hit === null ? null : visible[hit].index;
      };
    }
    return (
      <>
        <Layers layers={["background", "bottom"]} />
        {progress < 1 ? (
          <TextureView
            texture={renderTexture({
              key: "flip-desktop",
              content: (
                <>
                  <Windows />
                  <Layers layers={["top"]} />
                </>
              ),
            })}
            width={width}
            height={height}
            opacity={1 - progress}
          />
        ) : null}
        <Solid color={[0.024, 0.082, 0.149, (progress * 2) / 3]} />
        <Scene3D camera={camera}>
          {planes.map((plane) => (
            <Plane
              texture={plane.texture}
              width={plane.width}
              height={plane.height}
              opacity={plane.opacity}
              transform={plane.transform}
            />
          ))}
        </Scene3D>
        <Layers layers={["overlay"]} />
        <LayerPopups />
      </>
    );
  }

  function compose(output: OutputInfo): CompositionRenderable | null {
    const desktops = overview.compose(output);
    if (desktops) return desktops;
    const current = session() ?? leaving();
    if (!current || current.outputName !== output.name) {
      return null;
    }

    if (current.flip) return stack(output, current);
    const panel = grid(output, current);
    const selected = panel.cells[current.index - panel.first];

    return (
      <>
        <Layers layers={["background", "bottom"]} />
        <Windows />
        <Solid color="#0a1c2b4d" />
        {/* The panel goes over the taskbar, as the one on Windows does. */}
        <Layers layers={["top"]} />
        <Solid
          color="#ffffff59"
          x={panel.x - 1}
          y={panel.y - 1}
          width={panel.width + 2}
          height={panel.height + 2}
        />
        <Solid
          color="#102c44e6"
          x={panel.x}
          y={panel.y}
          width={panel.width}
          height={panel.height}
        />
        {selected ? (
          <Solid
            color="#ffffff38"
            x={selected.x}
            y={selected.y}
            width={selected.width}
            height={selected.height}
          />
        ) : null}
        {panel.windows.map((window, index) =>
          thumbnail(output, window, panel.cells[index]),
        )}
        {/* The titles (the shell's, on the overlay layer) over the panel. */}
        <Layers layers={["overlay"]} />
        <LayerPopups />
      </>
    );
  }

  return {
    enableDesktops: overview.enable,
    setCurrentWorkspaceOnly(enabled) {
      currentWorkspaceOnly = enabled;
    },
    enableFlip(enabled) {
      if (!enabled && session.peek()?.flip) close(false);
      COMPOSITOR.key.bind(
        "flip-forward",
        enabled ? "Super+Tab" : "VoidSymbol",
        () => open(1, undefined, manager.outputName(), true),
      );
      COMPOSITOR.key.bind(
        "flip-back",
        enabled ? "Super+Shift+Tab" : "VoidSymbol",
        () => open(-1, undefined, manager.outputName(), true),
      );
    },
    open,
    compose,
    blurSuspended: computed(() => session() !== null || leaving() !== null),
    selectedWindowId: computed(() => {
      const current = session();
      return current ? (current.windows[current.index]?.id ?? null) : null;
    }),
  };
}
