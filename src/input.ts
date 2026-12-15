import { COMPOSITOR } from "shoji_wm";
import type { ReadonlySignal } from "shoji_wm";
import type { InputDeviceConfig } from "shoji_wm/types";

const REPEAT_RATE = 50;
const REPEAT_DELAY = 200;

type Action = "terminal" | "files" | "browser" | "run" | "tasks";
const bindings: Record<Action, [string, string]> = {
  terminal: ["Super+Return", "Ctrl+Alt+T"],
  files: ["Super+E", "Ctrl+Alt+E"],
  browser: ["Super+B", "Ctrl+Alt+B"],
  run: ["Super+R", "Ctrl+Alt+R"],
  tasks: ["Ctrl+Shift+Escape", "Ctrl+Alt+Escape"],
};

export function installInput(
  actions: Record<Action, () => void>,
  tiling: ReadonlySignal<boolean>,
  tilingActions: { splitBelow: () => void; resize: () => void },
) {
  const choice = COMPOSITOR.env.get("PARAVENT_NUM_LOCK");
  const numLock = choice === "on" || choice === "off" ? choice : "restore";
  let devices: InputDeviceConfig = { keyboard: { numLock } };
  COMPOSITOR.input.configure((input) => {
    input.global = devices;
  });
  let selected = bindings;
  function bindKeys(): void {
    for (const action of Object.keys(bindings) as Action[]) {
      const [shortcut] = selected[action];
      const override = action === "browser" && tiling.peek();
      const normal = bindings[action][0];
      COMPOSITOR.key.bind(
        action === "tasks" ? "task-manager" : action,
        override && shortcut === normal ? "VoidSymbol" : shortcut,
        actions[action],
      );
    }
    COMPOSITOR.key.bind(
      "tiling-browser",
      tiling.peek() ? bindings.browser[0] : "VoidSymbol",
      tilingActions.splitBelow,
    );
    COMPOSITOR.key.bind(
      "tiling-resize",
      tiling.peek() ? "Super+Ctrl+R" : "VoidSymbol",
      tilingActions.resize,
    );
  }
  tiling.subscribe(bindKeys);
  function apply(params: unknown) {
    const values =
      params && typeof params === "object"
        ? (params as Record<string, unknown>)
        : {};
    function pick<T>(key: string, options: readonly T[]): T | undefined {
      const index = values[key];
      return typeof index === "number" && Number.isInteger(index)
        ? options[index - 1]
        : undefined;
    }
    const speed = [-0.8, -0.4, 0, 0.4, 0.8];
    const toggle = [true, false];
    function repeat(key: string, maximum: number, fallback: number) {
      const value = values[key];
      return typeof value === "number" &&
        Number.isInteger(value) &&
        value >= 0 &&
        value <= maximum
        ? value
        : fallback;
    }
    devices = {
      keyboard: {
        numLock,
        repeatRate: repeat("repeatRate", 200, REPEAT_RATE),
        repeatDelay: repeat("repeatDelay", 2000, REPEAT_DELAY),
      },
      pointer: {
        pointerAccel: pick("speed", speed),
        accelProfile: pick("profile", ["adaptive", "flat"] as const),
        leftHanded: pick("left", toggle),
        naturalScroll: pick("scroll", toggle),
      },
      touchpad: {
        pointerAccel: pick("padSpeed", speed),
        tapToClick: pick("tap", toggle),
        naturalScroll: pick("padScroll", toggle),
        disableWhileTyping: pick("typing", toggle),
      },
    };
    COMPOSITOR.input.reconfigure();
    selected = { ...bindings };
    for (const action of Object.keys(bindings) as Action[]) {
      const [normal, alternative] = bindings[action];
      selected[action] = [
        pick(action, [alternative, "VoidSymbol"]) ?? normal,
        alternative,
      ];
    }
    bindKeys();
    return true;
  }
  apply({});
  return apply;
}
