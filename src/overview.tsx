import {
  COMPOSITOR,
  LayerPopups,
  Layers,
  Solid,
  TextureView,
  Windows,
  effect,
  outputLogicalSize,
  renderTexture,
  signal,
  type CompositionRenderable,
  type InputGrab,
  type OutputInfo,
} from "shoji_wm";
import type { AltTabTitles } from "./alt-tab";
import { WIN_MINIMIZED, type FloatingWindowManager } from "./window-manager";
import {
  desktopForKey,
  OVERVIEW_TITLE_HEIGHT,
  overviewLayout,
  overviewStep,
} from "./workspaces";

export function createOverview(
  manager: FloatingWindowManager,
  announce: (data: AltTabTitles | null) => void,
) {
  const selected = signal<number | null>(null);
  let grab: InputGrab | null = null;
  let screen = "";
  COMPOSITOR.event.onOutputChange(({ outputs, changed }) => {
    if (selected.peek() === null) return;
    if (!outputs.some((output) => output.name === screen)) close(false);
    else if (changed.some((output) => output.name === screen)) publish();
  });
  function layout(output: OutputInfo) {
    const { width, height } = outputLogicalSize(output);
    return overviewLayout(
      width,
      height,
      manager.occupiedDesktops(),
      manager.workspaceOn(screen),
      Object.values(manager.workspaceOutputs()),
    );
  }
  function cardIndex(
    cells: ReturnType<typeof layout>["cells"],
    desktop: number,
  ) {
    const index = cells.findIndex((cell) => cell.desktop === desktop);
    return index >= 0
      ? index
      : cells.findIndex((cell) => cell.desktop === manager.workspaceOn(screen));
  }
  function publish() {
    const desktop = selected();
    if (desktop === null) return;
    const output = COMPOSITOR.output.get(screen);
    if (!output) return;
    const { cells } = layout(output);
    announce({
      output: screen,
      selected: cardIndex(cells, desktop),
      titleHeight: OVERVIEW_TITLE_HEIGHT,
      cells: cells.map((cell) => ({
        x: cell.x,
        y: cell.y + cell.height + 3,
        width: cell.width,
        title: cell.occupied ? `Desktop ${cell.desktop + 1}` : "Empty desktop",
      })),
    });
  }
  effect(publish);
  function close(accept: boolean, destination?: number) {
    const desktop = selected.peek();
    if (desktop === null) return;
    const output = COMPOSITOR.output.get(screen);
    if (accept && destination === undefined && output) {
      const { cells } = layout(output);
      destination = cells[cardIndex(cells, desktop)]?.desktop;
    }
    selected.set(null);
    const old = grab;
    grab = null;
    old?.release();
    announce(null);
    if (accept && destination !== undefined)
      manager.selectDesktop(destination, screen);
  }
  function at(point: { x: number; y: number }) {
    const output = COMPOSITOR.output.get(screen);
    if (!output) return undefined;
    const x = point.x - output.position.x,
      y = point.y - output.position.y;
    return layout(output).cells.find(
      (c) =>
        x >= c.x &&
        y >= c.y &&
        x < c.x + c.width &&
        y < c.y + c.height + 3 + OVERVIEW_TITLE_HEIGHT,
    )?.desktop;
  }
  function open() {
    if (grab) return;
    const output = manager.pointerOutput();
    if (!output || !COMPOSITOR.output.get(output)) return;
    screen = output;
    selected.set(manager.workspaceOn(screen));
    grab = COMPOSITOR.input.grab({
      onKey(e) {
        if (e.state !== "pressed") return;
        const desktop = desktopForKey(e.key);
        if (desktop >= 0) {
          close(true, desktop);
          return;
        }
        switch (e.key) {
          case "Escape":
            close(false);
            break;
          case "space":
          case "Return":
            close(true);
            break;
          case "Left":
          case "Right":
          case "Up":
          case "Down":
          case "Tab": {
            const output = COMPOSITOR.output.get(screen);
            if (!output) break;
            const { cells, columns } = layout(output);
            const current = cardIndex(
              cells,
              selected.peek() ?? manager.workspaceOn(screen),
            );
            const next = overviewStep(
              current,
              cells.length,
              columns,
              e.key,
              e.modifiers.shift,
            );
            selected.set(cells[next].desktop);
            break;
          }
        }
      },
      onPointerMotion(e) {
        const index = at(e.position);
        if (index !== undefined) selected.set(index);
      },
      onPointerButton(e) {
        if (e.state !== "pressed") return;
        const index = at(e.position);
        close(index !== undefined && e.button === 272, index);
      },
      onCancel() {
        grab = null;
        close(false);
      },
    });
  }
  function enable(enabled: boolean) {
    manager.desktopsEnabled = enabled;
    if (!enabled) {
      close(false);
    }
    COMPOSITOR.key.bind("overview", enabled ? "Super+W" : "VoidSymbol", open);
    for (const direction of [-1, 1]) {
      const key = direction < 0 ? "Left" : "Right";
      for (const move of [false, true]) {
        const shortcut = `Ctrl+Alt+${move ? "Shift+" : ""}${key}`;
        COMPOSITOR.key.bind(
          `desktop-${move ? "move" : "switch"}-${key}`,
          enabled ? shortcut : "VoidSymbol",
          () => {
            if (move) manager.stepWorkspaceWindow(direction);
            else manager.stepWorkspace(direction, manager.pointerOutput());
          },
        );
      }
    }
  }
  function compose(output: OutputInfo): CompositionRenderable | null {
    const desktop = selected();
    if (desktop === null || screen !== output.name) return null;
    const { width, height } = outputLogicalSize(output);
    const { cells } = layout(output);
    const current = cardIndex(cells, desktop);
    return (
      <>
        <Solid color="#0b1725ff" />
        {cells.map(({ desktop, occupied, ...cell }, i) => {
          const windows = occupied
            ? manager
                .recentWindows(desktop)
                .filter((w) => !w.state[WIN_MINIMIZED]())
            : [];
          const texture = renderTexture({
            key: `desktop-${desktop}`,
            width,
            height,
            scale: 0.5,
            content: (
              <>
                <Layers layers={["background", "bottom"]} />
                <Windows windows={windows} />
              </>
            ),
          });
          return (
            <>
              <Solid
                color={i === current ? "#79caffff" : "#43617aff"}
                x={cell.x - 3}
                y={cell.y - 3}
                width={cell.width + 6}
                height={cell.height + 6}
              />
              <TextureView texture={texture} {...cell} />
            </>
          );
        })}
        <Layers layers={["overlay"]} />
        <LayerPopups />
      </>
    );
  }
  return { enable, compose };
}
