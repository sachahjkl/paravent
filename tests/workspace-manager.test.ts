import assert from "node:assert/strict";
import { mock, test } from "bun:test";
import type { WaylandWindow } from "shoji_wm";
import type { FloatingWindowManager, Rect } from "../src/window-manager";

function signal<T>(value: T) {
  const get = () => value;
  return Object.assign(get, {
    peek: get,
    set(next: T) {
      value = next;
    },
    subscribe: () => () => {},
  });
}

const screens = {
  primary: { x: 0, y: 0, width: 900, height: 600 },
  second: { x: 900, y: 0, width: 700, height: 450 },
};
let outputs: Record<string, Rect>;
let pointer: string;
let pointerMoves: string[];
let focused: WaylandWindow | undefined;
const keys = new Map<PropertyKey, unknown>();

mock.module("shoji_wm", () => ({
  COMPOSITOR: {
    output: {
      get list() {
        return Object.keys(outputs);
      },
      get: (name: string) => {
        const area = outputs[name];
        return area && { position: area, resolution: area, scale: 1 };
      },
    },
    cursor: {
      getPosition: () => ({ outputName: pointer }),
      setPosition: ({ output }: { output: string }) => {
        pointer = output;
        pointerMoves.push(output);
      },
    },
    layer: { usableArea: (name: string) => outputs[name] },
    key: { bind() {} },
  },
  animationVariable: () => Symbol(),
  cubicBezier: () => undefined,
  createPollForEachOutput: () => ({ cancel() {} }),
  computed: (get: () => unknown) => Object.assign(get, { peek: get }),
  createWindowStack: () => {
    let windows: WaylandWindow[] = [];
    return {
      add: (window: WaylandWindow) => windows.push(window),
      front: () => windows.at(-1),
      raise: (window: WaylandWindow) => {
        windows = [...windows.filter((other) => other !== window), window];
      },
      windows: () => windows,
    };
  },
  createWindowState: (name: string, setting: { default: unknown }) => {
    const key = Symbol(name);
    keys.set(key, setting.default);
    return key;
  },
  read: (value: unknown) => (typeof value === "function" ? value() : value),
  signal,
}));

const {
  FloatingWindowManager: Manager,
  WIN_DESKTOP,
  WIN_MINIMIZED,
  WIN_RECT,
  WIN_TILED,
} = await import("../src/window-manager");
const { tilingMode } = await import("../src/themes/choice");
const { setAnimations } = await import("../src/motion");

function addWindow(manager: FloatingWindowManager, id: string, appId = id) {
  const x = outputs[pointer].x;
  const rect = { x, y: 0, width: 220, height: 160 };
  const window = {
    id,
    rect,
    position: rect,
    output: signal(pointer),
    title: signal(id),
    appId: signal(appId),
    parentId: signal(null),
    isTransient: signal(false),
    isResizable: signal(true),
    isFullscreen: signal(false),
    isMaximized: signal(false),
    isFocused: Object.assign(() => window === focused, {
      peek: () => window === focused,
    }),
    sizeConstraints: signal({ min: { width: 100, height: 80 } }),
    decoration: signal({ mode: "server" }),
    transform: {},
    setCloseAnimationDuration() {},
    animation: { set() {}, variable: () => signal(1) },
    state: new Proxy(
      {},
      {
        get(target, key) {
          if (!(key in target)) {
            const initial = keys.get(key);
            Reflect.set(
              target,
              key,
              signal(typeof initial === "function" ? initial(window) : initial),
            );
          }
          return Reflect.get(target, key);
        },
      },
    ),
    focus() {
      focused = window;
      manager.onFocus(window, true);
    },
    unfocus() {
      if (focused === window) focused = undefined;
    },
  } as unknown as WaylandWindow;
  manager.onFirstCommit(window);
  return window;
}

function setup(tiling: boolean) {
  outputs = { ...screens };
  pointer = "primary";
  pointerMoves = [];
  focused = undefined;
  tilingMode.set(false);
  setAnimations(false);
  const manager = new Manager();
  manager.desktopsEnabled = true;
  manager.setTiling(tiling);
  return manager;
}

for (const tiling of [false, true]) {
  test(`independent workspace selection and activation in ${tiling ? "Tiling" : "Desktop"}`, () => {
    const manager = setup(tiling);
    const left = addWindow(manager, "left");
    pointer = "second";
    const right = addWindow(manager, "right");
    assert.deepEqual(manager.workspaceOutputs(), { primary: 0, second: 1 });
    const leftFrame = left.state[WIN_RECT].peek();
    manager.selectDesktop(2, manager.pointerOutput());
    assert.deepEqual(manager.workspaceOutputs(), { primary: 0, second: 2 });
    assert.equal(manager.desktop.peek(), 2);
    assert.equal(manager.isWorkspaceVisible(1), false);
    assert.deepEqual(manager.workspaceOwners(), {
      0: "primary",
      1: "second",
      2: "second",
    });
    assert.deepEqual(left.state[WIN_RECT].peek(), leftFrame);

    manager.selectDesktop(0, "second");
    assert.equal(manager.desktop.peek(), 0);
    assert.equal(manager.focusedWindow(), left);
    assert.deepEqual(manager.workspaceOutputs(), { primary: 0, second: 2 });

    manager.selectDesktop(1, "primary");
    assert.equal(manager.focusedWindow(), right);
    assert.equal(manager.workspaceOwners()[1], "primary");
    assert.ok(Number(right.state[WIN_RECT].peek().x) < screens.second.x);
    manager.setMinimized(right, true);
    manager.stepWorkspace(1, "primary");
    assert.deepEqual(manager.workspaceOutputs(), { primary: 1, second: 2 });
    manager.stepWorkspace(1, "second");
    assert.equal(manager.desktop.peek(), 3);
    manager.activate(right);
    assert.equal(manager.desktop.peek(), 1);
    assert.equal(manager.focusedWindow(), right);
    assert.equal(right.state[WIN_MINIMIZED].peek(), false);
  });
}

test("reload and unplug keep hidden windows and their layouts", () => {
  const manager = setup(true);
  addWindow(manager, "left");
  pointer = "second";
  addWindow(manager, "tile");
  addWindow(manager, "floating", "cliche");
  const kept = manager.snapshot();
  outputs = { primary: screens.primary };
  pointer = "primary";
  focused = undefined;
  const reloaded = new Manager();
  reloaded.restoreSnapshot(kept);
  addWindow(reloaded, "left");
  const tile = addWindow(reloaded, "tile");
  const floating = addWindow(reloaded, "floating", "cliche");
  assert.deepEqual(reloaded.workspaceOutputs(), { primary: 0 });
  assert.equal(reloaded.workspaceOwners()[1], "second");
  assert.equal(reloaded.isWorkspaceVisible(1), false);
  assert.equal(reloaded.desktop.peek(), 0);
  reloaded.selectDesktop(1, "primary");
  assert.equal(tile.state[WIN_TILED].peek(), true);
  assert.equal(floating.state[WIN_TILED].peek(), false);
  assert.equal(
    floating.state[WIN_RECT].peek().x,
    kept.windows.floating.rect.x - screens.second.x,
  );
  assert.equal(reloaded.focusedWindow(), floating);
});

test("sending a tile to the neighboring workspace keeps the source visible", () => {
  const manager = setup(true);
  const left = addWindow(manager, "left");
  const moved = addWindow(manager, "moved");
  manager.moveToDesktop(1);
  assert.deepEqual(manager.workspaceOutputs(), { primary: 0, second: 1 });
  assert.equal(manager.focusedWindow(), left);
  assert.equal(moved.state[WIN_DESKTOP].peek(), 1);
  assert.equal(moved.state[WIN_RECT].peek().x, screens.second.x + 4);
});

test("selecting a visible empty workspace moves the pointer for the next number key", () => {
  const manager = setup(true);
  const left = addWindow(manager, "left");
  manager.selectDesktop(1, manager.pointerOutput());
  assert.deepEqual(manager.workspaceOutputs(), { primary: 0, second: 1 });
  assert.equal(manager.desktop.peek(), 1);
  assert.equal(manager.outputName(), "second");
  assert.equal(manager.pointerOutput(), "second");
  assert.equal(manager.focusedWindow(), undefined);
  assert.equal(left.isFocused(), false);
  manager.selectDesktop(2, manager.pointerOutput());
  assert.deepEqual(manager.workspaceOutputs(), { primary: 0, second: 2 });
  assert.deepEqual(pointerMoves, ["second"]);
  pointer = "primary";
  manager.selectDesktop(2, "second");
  assert.equal(manager.pointerOutput(), "second");
  assert.deepEqual(pointerMoves, ["second", "second"]);
  manager.selectDesktop(0, "second");
  assert.equal(manager.focusedWindow(), left);
});

test("enabling Desktop workspaces preserves each window's screen", () => {
  const manager = setup(false);
  manager.desktopsEnabled = false;
  const left = addWindow(manager, "left");
  pointer = "second";
  const right = addWindow(manager, "right");
  const before = [left.state[WIN_RECT].peek(), right.state[WIN_RECT].peek()];
  manager.desktopsEnabled = true;
  assert.deepEqual(manager.workspaceOutputs(), { primary: 0, second: 1 });
  assert.equal(left.output.peek(), "primary");
  assert.equal(left.state[WIN_DESKTOP].peek(), 0);
  assert.equal(right.state[WIN_DESKTOP].peek(), 1);
  assert.deepEqual(
    [left.state[WIN_RECT].peek(), right.state[WIN_RECT].peek()],
    before,
  );
});

test("the configured primary receives workspace one before connector order", () => {
  const manager = setup(false);
  manager.desktopsEnabled = false;
  outputs = { second: screens.second, primary: screens.primary };
  manager.onLayoutChange();
  assert.deepEqual(manager.workspaceOutputs(), {});
  manager.primaryScreen = "primary";
  manager.desktopsEnabled = true;
  assert.deepEqual(manager.workspaceOutputs(), { primary: 0, second: 1 });
  manager.primaryScreen = "second";
  manager.onLayoutChange();
  assert.deepEqual(manager.workspaceOutputs(), { primary: 0, second: 1 });
});

test("pointer focus and Show Desktop stay local to the visible workspace", () => {
  const manager = setup(true);
  const left = addWindow(manager, "left");
  pointer = "second";
  const right = addWindow(manager, "right");
  const hover = (window: WaylandWindow, outputName: string) => {
    manager.onPointerMove({
      delta: { x: 1, y: 0 },
      outputName,
      target: { kind: "window", windowId: window.id },
    } as Parameters<FloatingWindowManager["onPointerMove"]>[0]);
  };
  hover(left, "primary");
  assert.equal(manager.desktop.peek(), 0);
  manager.toggleShowDesktop();
  assert.equal(left.state[WIN_MINIMIZED].peek(), true);
  assert.equal(right.state[WIN_MINIMIZED].peek(), false);
  hover(right, "second");
  assert.equal(manager.desktop.peek(), 1);
  manager.selectDesktop(0, "primary");
  assert.equal(manager.focusedWindow(), undefined);
  manager.toggleShowDesktop();
  assert.equal(manager.focusedWindow(), left);
});
