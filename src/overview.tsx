import {
  COMPOSITOR,
  LayerPopups,
  Layers,
  Solid,
  TextureView,
  Windows,
  outputLogicalSize,
  renderTexture,
  signal,
  type CompositionRenderable,
  type InputGrab,
  type OutputInfo,
} from "shoji_wm";
import type { AltTabTitles } from "./alt-tab";
import { WIN_MINIMIZED, type FloatingWindowManager } from "./window-manager";

function cells(output: OutputInfo) {
  const { width, height } = outputLogicalSize(output);
  const w = Math.floor(width * 0.43),
    h = Math.floor(height * 0.43);
  return [0, 1, 2, 3].map((index) => ({
    x: Math.round(width * (index % 2 ? 0.52 : 0.05)),
    y: Math.round(height * (index < 2 ? 0.03 : 0.53)),
    width: w,
    height: h,
  }));
}

export function createOverview(
  manager: FloatingWindowManager,
  announce: (data: AltTabTitles | null) => void,
) {
  const selected = signal<number | null>(null);
  let grab: InputGrab | null = null;
  let screen = "";
  COMPOSITOR.event.onOutputChange(({ outputs, changed }) => {
    const index = selected.peek();
    if (index === null) return;
    if (!outputs.some((output) => output.name === screen)) close(false);
    else if (changed.some((output) => output.name === screen)) show(index);
  });
  function show(index: number) {
    const output = COMPOSITOR.output.get(screen);
    if (!output) {
      close(false);
      return;
    }
    selected.set(index);
    announce({
      output: screen,
      selected: index,
      titleHeight: 22,
      cells: cells(output).map((cell, i) => ({
        x: cell.x,
        y: cell.y + cell.height + 3,
        width: cell.width,
        title: `Desktop ${i + 1}`,
      })),
    });
  }
  function close(accept: boolean) {
    const index = selected.peek();
    if (index === null) return;
    selected.set(null);
    const old = grab;
    grab = null;
    old?.release();
    announce(null);
    if (accept) manager.selectDesktop(index);
  }
  function at(point: { x: number; y: number }) {
    const output = COMPOSITOR.output.get(screen);
    if (!output) return -1;
    const x = point.x - output.position.x,
      y = point.y - output.position.y;
    return cells(output).findIndex(
      (c) =>
        x >= c.x && y >= c.y && x < c.x + c.width && y < c.y + c.height + 22,
    );
  }
  function open() {
    if (grab) return;
    const output = manager.outputName();
    if (!output || !COMPOSITOR.output.get(output)) return;
    screen = output;
    show(manager.desktop.peek());
    grab = COMPOSITOR.input.grab({
      onKey(e) {
        if (e.state !== "pressed") return;
        const i = selected.peek() ?? 0;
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
            show(i ^ 1);
            break;
          case "Up":
          case "Down":
            show(i ^ 2);
            break;
          case "Tab":
            show((i + (e.modifiers.shift ? 3 : 1)) % 4);
            break;
          case "1":
          case "2":
          case "3":
          case "4":
            show(Number(e.key) - 1);
            close(true);
            break;
        }
      },
      onPointerMotion(e) {
        const index = at(e.position);
        if (index >= 0 && index !== selected.peek()) show(index);
      },
      onPointerButton(e) {
        if (e.state !== "pressed") return;
        const index = at(e.position);
        if (index >= 0) show(index);
        close(index >= 0 && e.button === 272);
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
      manager.mergeDesktops();
    }
    COMPOSITOR.key.bind("overview", enabled ? "Super+W" : "VoidSymbol", open);
    for (const direction of [-1, 1]) {
      const key = direction < 0 ? "Left" : "Right";
      for (const move of [false, true]) {
        const shortcut = `Ctrl+Alt+${move ? "Shift+" : ""}${key}`;
        COMPOSITOR.key.bind(
          `desktop-${move ? "move" : "switch"}-${key}`,
          enabled ? shortcut : "VoidSymbol",
          () => manager.selectDesktop(manager.desktop.peek() + direction, move),
        );
      }
    }
  }
  function compose(output: OutputInfo): CompositionRenderable | null {
    const index = selected();
    if (index === null || screen !== output.name) return null;
    const { width, height } = outputLogicalSize(output);
    return (
      <>
        <Solid color="#0b1725ff" />
        {cells(output).map((cell, i) => {
          const windows = manager
            .recentWindows(i)
            .filter((w) => !w.state[WIN_MINIMIZED]());
          const texture = renderTexture({
            key: `desktop-${i}`,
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
                color={i === index ? "#79caffff" : "#43617aff"}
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
