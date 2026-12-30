/**
 * The screens: their modes and scales.
 *
 * The session sets the starting layout in PARAVENT_OUTPUTS, Hyprland
 * monitor rules `name,mode,position,scale` separated by `;`, for example
 * `DP-2,2560x1440@180,0x0,1.25;HDMI-A-1,preferred,auto,1.875`. Without it,
 * ShojiWM picks the best mode of each output at scale 1.
 *
 * The Control Panel's Screen Resolution page can then choose another mode
 * and scale for a screen. Its choices replace the rule's mode and scale, and
 * the screens are then placed side by side from left to right, in the order
 * of their current positions, so a new scale leaves no gap or overlap.
 */
import { COMPOSITOR, type DisplayConfigDraft, type OutputInfo } from "shoji_wm";
import { hasVirtualOutputPolicy } from "./virtual-outputs";

/** The mode and scale the Control Panel chose for one screen. */
export interface DisplayChoice {
  x?: number;
  y?: number;
  width: number;
  height: number;
  refreshRate?: number;
  scale: number;
}

/** What the Control Panel shows of a screen. */
export interface ScreenInfo {
  name: string;
  description: string;
  width: number;
  height: number;
  refreshRate: number;
  scale: number;
  x: number;
  y: number;
  modes: { width: number; height: number; refreshRate: number }[];
}

function parseRules(rules: string): DisplayConfigDraft {
  const layout: DisplayConfigDraft = {};
  for (const rule of rules.split(";")) {
    const [name, mode, position, scale] = rule.split(",");
    if (!name || !mode || !position || !scale) {
      throw new Error(`PARAVENT_OUTPUTS: invalid rule "${rule}"`);
    }
    const [size, refresh] = mode.split("@");
    const [width, height] = (size ?? "").split("x").map(Number);
    const [x, y] = position.split("x").map(Number);
    layout[name] = {
      resolution:
        mode === "preferred"
          ? "best"
          : {
              width: width ?? 0,
              height: height ?? 0,
              ...(refresh ? { refreshRate: Number(refresh) } : {}),
            },
      position: position === "auto" ? "auto" : { x: x ?? 0, y: y ?? 0 },
      scale: Number(scale),
    };
  }
  return layout;
}

const RULES = COMPOSITOR.env.get("PARAVENT_OUTPUTS");
const base: DisplayConfigDraft = RULES ? parseRules(RULES) : {};
type Layout = Record<string, DisplayChoice>;
let choices: Layout = {};
let manual: Layout | undefined;
let profiles: Record<string, Layout> = {};
let lastConnectors = "";

function matchingProfile(
  connected: OutputInfo[],
  key: string,
): Layout | undefined {
  const profile = profiles[key];
  if (!profile || Object.keys(profile).length !== connected.length) return;
  for (const output of connected) {
    const choice = profile[output.name];
    if (!choice || choice.x === undefined || choice.y === undefined) return;
    if (
      !output.availableModes.some(
        (mode) =>
          mode.width === choice.width &&
          mode.height === choice.height &&
          Math.round(mode.refreshRate) === choice.refreshRate,
      )
    )
      return;
  }
  return profile;
}

function layout(connected: OutputInfo[]): DisplayConfigDraft {
  const names = Object.keys(choices);
  if (names.length === 0) {
    // The rules, and for a screen they do not name, ShojiWM's own choice
    // said out loud: a draft that leaves a screen out keeps what it shows,
    // so a reverted scale would stay.
    const draft: DisplayConfigDraft = { ...base };
    for (const output of connected) {
      if (!(output.name in draft)) {
        draft[output.name] = { resolution: "best", position: "auto", scale: 1 };
      }
    }
    return draft;
  }
  // Every connected screen, left to right as they are now, each with its
  // mode and scale: the choice, else what it shows now.
  const screens = [...connected].sort((a, b) => a.position.x - b.position.x);
  const positioned =
    screens.length === names.length &&
    screens.every(
      ({ name }) =>
        choices[name]?.x !== undefined && choices[name]?.y !== undefined,
    );
  const draft: DisplayConfigDraft = { ...base };
  let x = 0;
  for (const output of screens) {
    const choice = choices[output.name];
    if (!choice && (!output.enabled || !output.resolution)) {
      draft[output.name] = base[output.name] ?? {
        resolution: "best",
        position: "auto",
        scale: 1,
      };
      continue;
    }
    const mode = choice ?? {
      width: output.resolution?.width ?? 0,
      height: output.resolution?.height ?? 0,
      refreshRate: output.resolution?.refreshRate,
      scale: output.scale || 1,
    };
    const entry = base[output.name];
    draft[output.name] = {
      ...(entry && !("mode" in entry) ? entry : {}),
      resolution: {
        width: mode.width,
        height: mode.height,
        ...(mode.refreshRate ? { refreshRate: mode.refreshRate } : {}),
      },
      position: positioned ? { x: choice.x!, y: choice.y! } : { x, y: 0 },
      scale: mode.scale,
    };
    x += Math.round(mode.width / mode.scale);
  }
  return draft;
}

interface Projection {
  source: string;
  mode: "mirror" | "only";
  extended: DisplayConfigDraft;
  connectors: string;
}

let projection: Projection | null = null;
let previous: Projection | null | undefined;

function connectors(outputs: OutputInfo[]): string {
  return JSON.stringify(outputs.map((o) => o.name).sort());
}

COMPOSITOR.output.configure(({ connected }) => {
  const displays = connected.filter(
    (output) => !hasVirtualOutputPolicy(output),
  );
  const key = connectors(displays);
  if (key !== lastConnectors) {
    lastConnectors = key;
    choices = matchingProfile(displays, key) ?? manual ?? {};
  }
  if (projection && projection.connectors !== key) {
    projection = null;
    previous = undefined;
  }
  const draft = projection ? { ...projection.extended } : layout(displays);
  if (projection) {
    for (const { name } of displays) {
      if (name !== projection.source) {
        draft[name] =
          projection.mode === "mirror"
            ? { mode: "mirror", source: projection.source }
            : { mode: "disabled" };
      }
    }
  }
  for (const output of connected) {
    if (hasVirtualOutputPolicy(output)) delete draft[output.name];
  }
  return draft;
});

export function project(params: unknown): boolean {
  if (!params || typeof params !== "object") return false;
  const { mode, source } = params as Record<string, unknown>;
  if (mode === "keep") {
    previous = undefined;
    return true;
  }
  if (mode === "revert") {
    if (previous === undefined) return false;
    projection = previous;
    previous = undefined;
  } else if (mode === "extend") {
    previous = undefined;
    projection = null;
  } else {
    const outputs = Object.values(COMPOSITOR.output.current).filter(
      (output) => !hasVirtualOutputPolicy(output),
    );
    if (
      (mode !== "mirror" && mode !== "only") ||
      typeof source !== "string" ||
      outputs.length < 2 ||
      !outputs.some((o) => o.name === source && o.enabled)
    )
      return false;
    if (previous !== undefined) return false;
    previous = projection;
    projection = {
      source,
      mode,
      extended: projection?.extended ?? layout(outputs),
      connectors: connectors(outputs),
    };
  }
  COMPOSITOR.output.reconfigure();
  return true;
}

function cleanLayout(next: Layout): Layout {
  const clean: Record<string, DisplayChoice> = {};
  for (const [name, choice] of Object.entries(next ?? {})) {
    const width = Number(choice?.width);
    const height = Number(choice?.height);
    const scale = Number(choice?.scale);
    if (width > 0 && height > 0 && scale >= 0.5 && scale <= 4) {
      const refreshRate = Number(choice?.refreshRate);
      clean[name] = {
        ...(Number.isInteger(choice.x) && Number.isInteger(choice.y)
          ? { x: choice.x, y: choice.y }
          : {}),
        width,
        height,
        scale,
        ...(refreshRate > 0 ? { refreshRate } : {}),
      };
    }
  }
  return clean;
}

export function setDisplayChoices(next: Layout, saved?: unknown): void {
  profiles = {};
  if (saved && typeof saved === "object") {
    for (const [key, profile] of Object.entries(saved)) {
      if (profile && typeof profile === "object")
        profiles[key] = cleanLayout(profile);
    }
  }
  const clean = cleanLayout(next);
  if (JSON.stringify(manual) === JSON.stringify(clean)) return;
  if (!manual) lastConnectors = "";
  manual = clean;
  choices = clean;
  projection = null;
  previous = undefined;
  COMPOSITOR.output.reconfigure();
}

/** The connected screens, with their modes, for the Control Panel. */
export function screens(): ScreenInfo[] {
  return COMPOSITOR.output.outputs
    .filter((output) => output.enabled && !hasVirtualOutputPolicy(output))
    .map((output) => {
      const seen = new Set<string>();
      const modes = output.availableModes
        .map((mode) => ({
          width: mode.width,
          height: mode.height,
          refreshRate: Math.round(mode.refreshRate),
        }))
        .filter((mode) => {
          const key = `${mode.width}x${mode.height}@${mode.refreshRate}`;
          if (seen.has(key)) {
            return false;
          }
          seen.add(key);
          return true;
        })
        .sort(
          (a, b) =>
            b.width * b.height - a.width * a.height ||
            b.refreshRate - a.refreshRate,
        );
      return {
        name: output.name,
        description:
          [output.make, output.model].filter(Boolean).join(" ") ||
          output.description ||
          output.name,
        width: output.resolution?.width ?? 0,
        height: output.resolution?.height ?? 0,
        refreshRate: Math.round(output.resolution?.refreshRate ?? 0),
        scale: output.scale,
        x: output.position.x,
        y: output.position.y,
        modes,
      };
    });
}
