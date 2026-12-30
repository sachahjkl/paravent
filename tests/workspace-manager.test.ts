import assert from "node:assert/strict";
import { mock, spyOn, test } from "bun:test";
import type {
  DisplayConfigDraft,
  OutputConfigureFactory,
  OutputInfo,
  WaylandWindow,
} from "shoji_wm";
import type { FloatingWindowManager, Rect } from "../src/window-manager";

function signal<T>(value: T) {
  const get = () => value;
  const listeners = new Set<() => void>();
  return Object.assign(get, {
    peek: get,
    set(next: T) {
      if (Object.is(value, next)) return;
      value = next;
      for (const listener of listeners) listener();
    },
    subscribe(listener: () => void) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
  });
}

const screens = {
  primary: { x: 0, y: 0, width: 900, height: 600 },
  second: { x: 900, y: 0, width: 700, height: 450 },
};
const PRESENTATION = "VIRTUAL-PRESENTATION";
const PREVIEW = "VIRTUAL-PREVIEW";
const virtualConfig = {
  [PREVIEW]: {
    rules: [
      { appId: "org.example.Preview.*", fullscreen: true },
      { appId: "org.example.Dashboard", fullscreen: false },
      { appId: "org.example.Shared" },
    ],
  },
  [PRESENTATION]: {
    rules: [
      { appId: "org.example.Slides", title: "Presentation" },
      { appId: "org.example.Shared" },
    ],
  },
  second: { rules: [{ appId: "org.example.Unrelated" }] },
};
let outputs: Record<string, Rect>;
let pointer: string;
let pointerMoves: string[];
let focused: WaylandWindow | undefined;
let configureOutputs: OutputConfigureFactory;
let displayDraft: DisplayConfigDraft;
const keys = new Map<PropertyKey, unknown>();

function outputInfo(name: string): OutputInfo | undefined {
  const area = outputs[name];
  if (!area) return undefined;
  const headless = name.startsWith("VIRTUAL-");
  const mode = { width: area.width, height: area.height, refreshRate: 60 };
  return {
    name,
    connector: name,
    make: headless ? "ShojiWM" : "Test",
    model: headless ? "Headless" : "Display",
    position: { x: area.x, y: area.y },
    resolution: mode,
    availableModes: [mode],
    scale: headless ? 2 : 1,
    enabled: true,
    transform: "normal",
    subpixel: "unknown",
    detectedSubpixel: "unknown",
    hdrSupported: false,
    vrrSupported: false,
  };
}

function applyDisplayConfig(): void {
  const connected = Object.keys(outputs).map((name) => outputInfo(name)!);
  displayDraft = configureOutputs({
    connected,
    outputs: connected,
    current: Object.fromEntries(
      connected.map((output) => [output.name, output]),
    ),
  });
}

mock.module("shoji_wm", () => ({
  COMPOSITOR: {
    output: {
      get list() {
        return Object.keys(outputs);
      },
      get: outputInfo,
      get current() {
        return Object.fromEntries(
          Object.keys(outputs).map((name) => [name, outputInfo(name)]),
        );
      },
      get outputs() {
        return Object.values(this.current);
      },
      configure: (factory: OutputConfigureFactory) => {
        configureOutputs = factory;
      },
      reconfigure: applyDisplayConfig,
    },
    env: {
      get: (name: string) =>
        name === "PARAVENT_VIRTUAL_OUTPUTS"
          ? JSON.stringify(virtualConfig)
          : undefined,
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
  naturalRect,
  WIN_DESKTOP,
  WIN_MAXIMIZED,
  WIN_MINIMIZED,
  WIN_RECT,
  WIN_RESIZE_EDGES,
  WIN_TILED,
  WIN_WORKSPACE_EXIT,
} = await import("../src/window-manager");
const { tilingMode } = await import("../src/themes/choice");
const { setAnimations, setMotionMode, setMotionProfile, windowMotion } =
  await import("../src/motion");
const {
  project,
  screens: displayScreens,
  setDisplayChoices,
} = await import("../src/display");
const { parseVirtualOutputs } = await import("../src/virtual-outputs");

function createWindow(
  manager: FloatingWindowManager,
  id: string,
  appId = id,
  rect = { x: outputs[pointer].x, y: 0, width: 220, height: 160 },
  maximized = signal(false),
) {
  const application = signal(appId);
  const title = signal(id);
  const fullscreen = signal(false);
  const parentId = signal<string | undefined>(undefined);
  const window = {
    id,
    rect,
    position: rect,
    output: signal(pointer),
    title,
    appId: application,
    parentId,
    isTransient: signal(false),
    isResizable: signal(true),
    isFullscreen: fullscreen,
    fullscreen: () => fullscreen.set(true),
    unfullscreen: () => fullscreen.set(false),
    isMaximized: maximized,
    maximize: () => maximized.set(true),
    unmaximize: () => maximized.set(false),
    isFocused: Object.assign(() => window === focused, {
      peek: () => window === focused,
    }),
    sizeConstraints: signal({ min: { width: 100, height: 80 } }),
    decoration: signal({ mode: "server" }),
    transform: {},
    setCloseAnimationDuration() {},
    animation: {
      set() {},
      variable: () => signal(1),
      running: () => true,
      start: () => new Promise<boolean>(() => {}),
    },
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
  return Object.assign(window, {
    appId: application,
    title,
    isFullscreen: fullscreen,
    parentId,
  });
}

function addWindow(manager: FloatingWindowManager, id: string, appId = id) {
  const window = createWindow(manager, id, appId);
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

test("configured headless outputs do not change a desktop profile or projection", () => {
  setup(false);
  const primary = {
    ...screens.primary,
    x: -720,
    y: 30,
    refreshRate: 60,
    scale: 1.25,
  };
  const second = {
    ...screens.second,
    x: 0,
    y: -200,
    refreshRate: 60,
    scale: 1,
  };
  setDisplayChoices(
    { primary: { ...primary, x: 0, y: 0 } },
    { '["primary","second"]': { primary, second } },
  );
  const extended = displayDraft;
  assert.ok(extended.primary && "position" in extended.primary);
  assert.ok(extended.second && "position" in extended.second);
  assert.deepEqual(extended.primary.position, { x: -720, y: 30 });
  assert.deepEqual(extended.second.position, { x: 0, y: -200 });
  outputs[PRESENTATION] = { x: 1600, y: 0, width: 2560, height: 1440 };
  outputs[PREVIEW] = { x: 2880, y: 0, width: 1920, height: 1080 };
  applyDisplayConfig();
  assert.deepEqual(displayDraft, extended);
  assert.deepEqual(
    displayScreens().map((output) => output.name),
    ["primary", "second"],
  );
  assert.equal(project({ mode: "mirror", source: PREVIEW }), false);
  assert.equal(project({ mode: "mirror", source: "primary" }), true);
  const mirrored = displayDraft;
  assert.deepEqual(mirrored.second, { mode: "mirror", source: "primary" });
  assert.equal(Object.hasOwn(mirrored, PRESENTATION), false);
  assert.equal(Object.hasOwn(mirrored, PREVIEW), false);
  delete outputs[PREVIEW];
  applyDisplayConfig();
  assert.deepEqual(displayDraft, mirrored);
  assert.equal(project({ mode: "revert" }), true);
  assert.deepEqual(displayDraft, extended);
  delete outputs[PRESENTATION];
  outputs["VIRTUAL-EXTRA"] = { x: 1600, y: 0, width: 1600, height: 900 };
  applyDisplayConfig();
  assert.ok(Object.hasOwn(displayDraft, "VIRTUAL-EXTRA"));
  assert.ok(displayScreens().some((output) => output.name === "VIRTUAL-EXTRA"));
});

test("invalid placement entries do not hide outputs or discard valid rules", () => {
  for (const json of [undefined, "{", "null", "[]", "true"])
    assert.equal(parseVirtualOutputs(json).size, 0);
  const policies = parseVirtualOutputs(
    JSON.stringify({
      Empty: { rules: [] },
      Invalid: { rules: [{ appId: 7 }, { appId: "*" }, { appId: "a*b" }] },
      Missing: {},
      Valid: {
        rules: [
          null,
          { appId: "org.example.App", fullscreen: "false" },
          { appId: "org.example.App", title: true },
          { appId: "ORG.Example.Tools.*", title: "Test", fullscreen: false },
        ],
      },
    }),
  );
  assert.deepEqual([...policies.keys()], ["Valid"]);
  assert.deepEqual(policies.get("Valid"), [
    {
      appId: "org.example.tools.",
      prefix: true,
      title: "test",
      fullscreen: false,
    },
  ]);
});

for (const tiling of [false, true]) {
  test(`named virtual outputs route windows independently in ${tiling ? "Tiling" : "Desktop"}`, () => {
    const manager = setup(tiling);
    const slides = addWindow(manager, "Editor", "ORG.EXAMPLE.SLIDES");
    const preview = addWindow(manager, "Preview", "org.example.Preview.Video");
    const shared = addWindow(manager, "Shared", "org.example.Shared");
    const dashboard = addWindow(manager, "Dashboard", "org.example.Dashboard");
    const other = addWindow(manager, "Presentation", "org.example.Unrelated");
    const dialog = createWindow(manager, "Details", "org.example.Shared");
    dialog.parentId.set(shared.id);
    manager.onFirstCommit(dialog);

    const desktop = manager.workspaceOutputs();
    const windows = [slides, preview, shared, dashboard, other, dialog];
    const rectangles = windows.map((window) => window.state[WIN_RECT].peek());
    assert.ok(windows.every((window) => !manager.virtualPlacement(window)));

    outputs[PREVIEW] = { x: 2880, y: 0, width: 1920, height: 1080 };
    outputs[PRESENTATION] = { x: 1600, y: 0, width: 2560, height: 1440 };
    const first = {
      output: PRESENTATION,
      rect: { x: 1600, y: 0, width: 1280, height: 720 },
    };
    const second = {
      output: PREVIEW,
      rect: { x: 2880, y: 0, width: 960, height: 540 },
    };
    manager.onLayoutChange();
    assert.deepEqual(manager.virtualPlacement(shared), first);
    assert.deepEqual(manager.virtualPlacement(dashboard), second);
    assert.ok(
      [slides, preview, other, dialog].every(
        (window) => !manager.virtualPlacement(window),
      ),
    );
    slides.title.set("PRESENTATION");
    assert.deepEqual(manager.virtualPlacement(slides), first);
    slides.title.set("Presentation notes");
    assert.equal(manager.virtualPlacement(slides), null);
    slides.title.set("Presentation");
    preview.isFullscreen.set(true);
    assert.deepEqual(manager.virtualPlacement(preview), second);
    dashboard.isFullscreen.set(true);
    assert.equal(manager.virtualPlacement(dashboard), null);
    pointer = PREVIEW;
    assert.notEqual(manager.pointerOutput(), PREVIEW);
    assert.deepEqual(manager.workspaceOutputs(), desktop);

    delete outputs[PRESENTATION];
    manager.onLayoutChange();
    assert.equal(manager.virtualPlacement(slides), null);
    assert.deepEqual(manager.virtualPlacement(shared), second);
    assert.deepEqual(manager.virtualPlacement(preview), second);
    delete outputs[PREVIEW];
    manager.onLayoutChange();
    assert.ok(windows.every((window) => !manager.virtualPlacement(window)));
    assert.deepEqual(
      windows.map((window) => window.state[WIN_RECT].peek()),
      rectangles,
    );

    outputs[PRESENTATION] = { x: 1600, y: 0, width: 3840, height: 2160 };
    manager.onLayoutChange();
    pointer = PRESENTATION;
    const resized = {
      ...first,
      rect: { ...first.rect, width: 1920, height: 1080 },
    };
    assert.deepEqual(manager.virtualPlacement(slides), resized);
    const newMatch = addWindow(
      manager,
      "Another presentation",
      "org.example.Shared",
    );
    const nearMatch = addWindow(
      manager,
      "Presentation",
      "org.example.SlidesExtra",
    );
    assert.deepEqual(manager.virtualPlacement(newMatch), resized);
    assert.equal(manager.virtualPlacement(nearMatch), null);
    assert.notEqual(manager.screenOf(nearMatch)?.name, PRESENTATION);
    nearMatch.appId.set("org.example.Slides");
    assert.deepEqual(manager.virtualPlacement(nearMatch), resized);
    assert.deepEqual(manager.workspaceOutputs(), desktop);
  });
}

test("an unconfigured headless output receives an ordinary desktop workspace", () => {
  const manager = setup(false);
  outputs["VIRTUAL-EXTRA"] = { x: 1600, y: 0, width: 1600, height: 900 };
  manager.onLayoutChange();
  assert.equal(manager.workspaceOutputs()["VIRTUAL-EXTRA"], 2);
  pointer = "VIRTUAL-EXTRA";
  const window = addWindow(manager, "Presentation", "org.example.Slides");
  assert.equal(manager.virtualPlacement(window), null);
  assert.equal(manager.screenOf(window)?.name, "VIRTUAL-EXTRA");
});

test("activating a window on a virtual output leaves the desktop workspace in place", () => {
  const manager = setup(false);
  const window = addWindow(manager, "Shared", "org.example.Shared");
  outputs[PRESENTATION] = { x: 1600, y: 0, width: 2560, height: 1440 };
  outputs[PREVIEW] = { x: 2880, y: 0, width: 1920, height: 1080 };
  manager.onLayoutChange();
  manager.selectDesktop(3, "primary");
  assert.equal(
    manager.isWorkspaceVisible(window.state[WIN_DESKTOP].peek()),
    false,
  );
  manager.activate(window);
  assert.equal(manager.desktop.peek(), 3);
  assert.equal(manager.focusedWindow(), window);
  delete outputs[PRESENTATION];
  manager.onLayoutChange();
  assert.equal(manager.virtualPlacement(window)?.output, PREVIEW);
  assert.equal(manager.focusedWindow(), window);
  delete outputs[PREVIEW];
  manager.onLayoutChange();
  assert.equal(manager.desktop.peek(), 3);
  assert.equal(focused, undefined);
});

for (const tiling of [false, true]) {
  test(`a maximize request before first commit keeps usable restore bounds in ${tiling ? "Tiling" : "Desktop"}`, () => {
    const manager = setup(tiling);
    pointer = "second";
    const initial = { x: screens.second.x, y: 0, width: 0, height: 0 };
    const maximized = signal(false);
    const window = createWindow(manager, "foot", "foot", initial, maximized);
    manager.onOpen(window);
    assert.deepEqual(window.state[WIN_RECT].peek(), initial);
    manager.onMaximizeRequest({
      window,
      maximized: true,
      source: "client-csd",
      timestamp: 0,
    });
    maximized.set(true);
    Object.assign(initial, { width: 220, height: 160 });
    const natural = naturalRect(window);
    manager.onFirstCommit(window);

    if (tiling) {
      assert.equal(window.state[WIN_TILED].peek(), true);
      manager.setTiling(false);
    } else {
      assert.equal(window.state[WIN_MAXIMIZED].peek(), true);
      assert.deepEqual(window.state[WIN_RECT].peek(), screens.second);
      manager.setMaximized(window, false);
    }

    const frame = window.state[WIN_RECT].peek();
    assert.equal(window.state[WIN_MAXIMIZED].peek(), false);
    assert.equal(frame.width, natural.width);
    assert.equal(frame.height, natural.height);
    assert.ok(Number(frame.x) >= screens.second.x);
    assert.ok(
      Number(frame.x) + natural.width <=
        screens.second.x + screens.second.width,
    );
  });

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

test("repeat workspace visits keep applied tiles and skip visual setup with motion off", () => {
  const manager = setup(true);
  const left = addWindow(manager, "left");
  const right = addWindow(manager, "right");
  manager.selectDesktop(2, "primary");
  const other = addWindow(manager, "other");

  const minimum = spyOn(left.sizeConstraints, "peek");
  const edges = spyOn(left.state[WIN_RESIZE_EDGES], "set");
  const variable = spyOn(left.animation, "variable");
  const reset = spyOn(left.animation, "set");
  manager.selectDesktop(0, "primary");
  assert.ok(minimum.mock.calls.length > 0);
  assert.ok(edges.mock.calls.length > 0);
  const frames = [left.state[WIN_RECT].peek(), right.state[WIN_RECT].peek()];
  minimum.mockClear();
  edges.mockClear();

  manager.selectDesktop(2, "primary");
  assert.equal(manager.focusedWindow(), other);
  manager.selectDesktop(0, "primary");
  assert.equal(manager.focusedWindow(), right);
  assert.deepEqual(
    [left.state[WIN_RECT].peek(), right.state[WIN_RECT].peek()],
    frames,
  );
  assert.equal(minimum.mock.calls.length, 0);
  assert.equal(edges.mock.calls.length, 0);
  assert.equal(variable.mock.calls.length, 0);
  assert.equal(reset.mock.calls.length, 0);

  manager.selectDesktop(2, "primary");
  manager.navigateTiles("Right", false);
  assert.equal(manager.outputName(), "second");
  assert.equal(right.isFocused.peek(), false);
  assert.equal(manager.focusedWindow(), undefined);
});

test("a hidden tile's changed constraints and output work area invalidate its layout", () => {
  const manager = setup(true);
  const left = addWindow(manager, "left");
  const right = addWindow(manager, "right");
  manager.selectDesktop(2, "primary");
  left.sizeConstraints.set({ min: { width: 850, height: 80 } });
  manager.selectDesktop(0, "primary");
  assert.equal(left.state[WIN_TILED].peek(), true);
  assert.equal(right.state[WIN_TILED].peek(), false);
  assert.equal(left.state[WIN_RECT].peek().width, 892);

  manager.selectDesktop(2, "primary");
  outputs.primary = { ...screens.primary, width: 1200 };
  manager.onLayoutChange();
  manager.selectDesktop(0, "primary");
  assert.equal(right.state[WIN_TILED].peek(), true);
  assert.ok(Number(left.state[WIN_RECT].peek().width) >= 850);
  const rightFrame = right.state[WIN_RECT].peek();
  assert.equal(Number(rightFrame.x) + Number(rightFrame.width), 1196);
});

test("reconnecting an output invalidates the layout of its hidden workspace", () => {
  const manager = setup(true);
  pointer = "second";
  const tile = addWindow(manager, "tile");
  manager.selectDesktop(2, "second");

  outputs = { primary: screens.primary };
  manager.onLayoutChange();
  outputs = { ...screens };
  manager.onLayoutChange();
  assert.equal(manager.isWorkspaceVisible(1), false);

  const minimum = spyOn(tile.sizeConstraints, "peek");
  manager.selectDesktop(1, "second");
  assert.ok(minimum.mock.calls.length > 0);
  assert.equal(tile.state[WIN_RECT].peek().x, screens.second.x + 4);
  assert.equal(manager.focusedWindow(), tile);
});

test("an instant return clears an interrupted exit without setting up a transition", () => {
  const manager = setup(true);
  const first = addWindow(manager, "first");
  const events = [
    "open",
    "close",
    "minimize",
    "restore",
    "rearrange",
    "workspace",
  ] as const;
  const profile = (tiling: boolean, speed: number) => {
    setMotionMode(tiling);
    return {
      ...Object.fromEntries(
        events.map((event) => [event, windowMotion(event)]),
      ),
      classic: !tiling,
      speed,
    };
  };
  setAnimations(true);
  const desktop = profile(false, 1);
  const tiling = profile(true, 0);
  setMotionProfile({
    desktop,
    tiling: {
      ...tiling,
      speed: 1,
      workspace: { ...windowMotion("workspace"), durationMs: 120 },
    },
  });
  try {
    manager.selectDesktop(2, "primary");
    assert.equal(first.state[WIN_WORKSPACE_EXIT].peek(), true);
    setAnimations(false);
    const reset = spyOn(first.animation, "set");
    const variable = spyOn(first.animation, "variable");
    manager.selectDesktop(0, "primary");
    assert.equal(first.state[WIN_WORKSPACE_EXIT].peek(), false);
    assert.equal(first.transform.opacity, 1);
    assert.equal(reset.mock.calls.length, 1);
    assert.equal(variable.mock.calls.length, 0);
    assert.equal(manager.focusedWindow(), first);
  } finally {
    setMotionProfile({ desktop, tiling });
    setAnimations(false);
  }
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
