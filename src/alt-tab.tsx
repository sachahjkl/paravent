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
  computed,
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
  WIN_FULLSCREEN,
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

interface Session {
  flip: boolean;
  fill?: { source: WaylandWindow; side: "left" | "right" };
  outputName: string;
  windows: WaylandWindow[];
  index: number;
  hovered?: number;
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

function panelLayout(
  output: OutputInfo,
  count: number,
  side?: "left" | "right",
): PanelLayout {
  const { width: outputWidth, height: outputHeight } =
    outputLogicalSize(output);
  const region = side ? outputWidth / 2 : outputWidth;
  const available = Math.max(
    PANEL.cellWidth,
    region * 0.92 - PANEL.padding * 2,
  );
  const perRow = Math.max(
    1,
    Math.floor((available + PANEL.gap) / (PANEL.cellWidth + PANEL.gap)),
  );
  const columns = Math.min(count, perRow);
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

/** What the shell draws over the panel: each cell's title, in the output's logical pixels. */
export interface AltTabTitles {
  output: string;
  selected: number;
  titleHeight: number;
  cells: { x: number; y: number; width: number; title: string }[];
}

export interface AltTab {
  enableDesktops(enabled: boolean): void;
  enableFlip(enabled: boolean): void;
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
  const overview = createOverview(manager, announce);

  /** Sets the panel's state and tells the shell its titles (null: closed). */
  function setSession(next: Session | null): void {
    setPanel(next);
    const output = next ? COMPOSITOR.output.get(next.outputName) : undefined;
    if (!next || !output) {
      announce(null);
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
    const cells = panelLayout(
      output,
      next.windows.length,
      next.fill?.side,
    ).cells;
    announce({
      output: next.outputName,
      selected: next.index,
      titleHeight: PANEL.titleHeight,
      cells: next.windows.map((window, index) => ({
        x: cells[index].x,
        y: cells[index].y + PANEL.cellHeight,
        width: cells[index].width,
        title: window.title.peek(),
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
      setSession(current);
    }
  });
  let layout: PanelLayout | null = null;
  let pickStack: ((x: number, y: number) => number | null) | null = null;

  function close(activate: boolean, clicked?: number): void {
    const current = session.peek();
    setSession(null);
    layout = null;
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
    const index = (((current.index + delta) % count) + count) % count;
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
    if (!layout) return null;
    for (const [index, cell] of layout.cells.entries()) {
      if (
        localX >= cell.x &&
        localX < cell.x + cell.width &&
        localY >= cell.y &&
        localY < cell.y + cell.height
      ) {
        return index;
      }
    }
    return null;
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

    const windows = manager
      .recentWindows()
      .filter(
        (w) =>
          !fill ||
          (w !== fill.source &&
            w.isResizable.peek() &&
            !w.isTransient.peek() &&
            !w.state[WIN_FULLSCREEN].peek()),
      )
      .slice(0, MAX_WINDOWS);
    if (windows.length < (fill || flip ? 1 : 2)) {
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
    setSession({
      flip,
      fill,
      outputName,
      windows,
      index: ((delta % count) + count) % count,
    });

    let scroll = 0;
    grab = COMPOSITOR.input.grab({
      onKey(event) {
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
        const index = selectAt(event.position.x, event.position.y);
        const current = session.peek();
        if (!current) return;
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
        const index = selectAt(event.position.x, event.position.y);
        if (index === null || (flip && event.button !== 272)) {
          close(false);
          return;
        }
        close(true, index);
      },
      onCancel() {
        grab = null;
        setSession(null);
        layout = null;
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
    const count = Math.min(6, current.windows.length);
    const camera = screenCamera(output);
    const planes = Array.from({ length: count }, (_, i) => {
      const depth = count - 1 - i;
      const index = (current.index + depth) % current.windows.length;
      const window = current.windows[index];
      const { texture, textureWidth, textureHeight } = preview(output, window);
      const scale = Math.min(
        (width * 0.57) / textureWidth,
        (height * 0.61) / textureHeight,
        1.5,
      );
      const transform = transform3d()
        .translate(
          width * (0.105 - depth * 0.094),
          height * (depth * 0.055 - 0.045),
          -height * (0.08 + depth * 0.092),
        )
        .rotateY(-25);
      return {
        index,
        depth,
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
    const targets = planes.map((plane) => plane.hit);
    pickStack = (x, y) => {
      const hit = pickPlane(camera, { width, height }, targets, x, y);
      return hit === null ? null : planes[hit].index;
    };
    return (
      <>
        <Layers layers={["background", "bottom"]} />
        <Solid color="#061526aa" />
        <Scene3D camera={camera}>
          {planes.map((plane) => (
            <Plane
              texture={plane.texture}
              width={plane.width}
              height={plane.height}
              opacity={
                current.hovered === undefined
                  ? 1 - plane.depth * 0.08
                  : current.hovered === plane.index
                    ? 1
                    : 0.65
              }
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
    const current = session();
    if (!current || current.outputName !== output.name) {
      return null;
    }

    if (current.flip) return stack(output, current);
    const panel = panelLayout(
      output,
      current.windows.length,
      current.fill?.side,
    );
    layout = panel;
    const selected = panel.cells[current.index];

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
        {current.windows.map((window, index) =>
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
    blurSuspended: computed(() => session() !== null),
    selectedWindowId: computed(() => {
      const current = session();
      return current ? (current.windows[current.index]?.id ?? null) : null;
    }),
  };
}
