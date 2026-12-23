/**
 * The shell resolves the style of each surface before sending it. The
 * compositor uses the frame style for drawing and measuring window frames.
 *
 * This file holds the choices and the metrics: the window manager reads
 * them, and the frames (`frames.tsx`) import the window manager.
 */
import { computed, signal } from "shoji_wm";
import type { TabMetrics } from "../groups";
import { AERO_METRICS } from "./aero/metrics";
import { MODUS_METRICS, modusCaptionColors } from "./modus/metrics";

export type ThemeName = "aero" | "modus" | "i3";
export type ShellSurface = "bar" | "start" | "launcher" | "controls";

/**
 * The room a frame takes around the client surface, and its tab strip
 * (groups.ts), in logical pixels.
 */
export interface FrameMetrics extends TabMetrics {
  /** Window top to client top. */
  caption: number;
  /** The same, maximised. */
  captionMaximized: number;
  /** Left, right and bottom. */
  border: number;
  /** The same, maximised. */
  borderMaximized: number;
}

export const I3_METRICS: FrameMetrics = {
  caption: 17,
  captionMaximized: 17,
  border: 2,
  borderMaximized: 2,
  tabsLeft: 0,
  tabsRight: 0,
  tabMaxWidth: Infinity,
  tabMinWidth: 0,
  arrowWidth: 0,
};

export const I3_BUTTON_WIDTH = MODUS_METRICS.caption;
export const I3_DESKTOP_METRICS: FrameMetrics = {
  ...I3_METRICS,
  caption: MODUS_METRICS.caption,
  captionMaximized: MODUS_METRICS.captionMaximized,
  tabsRight: 3 * I3_BUTTON_WIDTH + I3_METRICS.border,
};

type TilingColors = readonly [
  background: string,
  rule: string,
  text: string,
  frame: string,
];

export type TilingState = "focus" | "selected" | "inactive" | "urgent";

const DEFAULT_TILING_COLORS: Record<TilingState, TilingColors> = {
  focus: ["#285577", "#4c7899", "#ffffff", "#285577"],
  selected: ["#5f676a", "#333333", "#ffffff", "#5f676a"],
  inactive: ["#222222", "#333333", "#888888", "#222222"],
  urgent: ["#900000", "#2f343a", "#ffffff", "#900000"],
};
const tilingPalette = signal(DEFAULT_TILING_COLORS);

export function tilingColors(state: TilingState): TilingColors {
  return tilingPalette()[state];
}

function isTilingColors(value: unknown): value is TilingColors {
  return (
    Array.isArray(value) &&
    value.length === 4 &&
    Array.from(value).every(
      (color) => typeof color === "string" && /^#[\da-f]{6}$/i.test(color),
    )
  );
}

/** Apply a complete palette. An invalid value leaves the current palette in place. */
export function setTilingColors(value: unknown): void {
  if (typeof value !== "object" || value === null) {
    return;
  }
  const { focus, selected, inactive, urgent } = value as Record<
    string,
    unknown
  >;
  if (
    isTilingColors(focus) &&
    isTilingColors(selected) &&
    isTilingColors(inactive) &&
    isTilingColors(urgent)
  ) {
    tilingPalette.set({
      focus: [...focus],
      selected: [...selected],
      inactive: [...inactive],
      urgent: [...urgent],
    });
  }
}

const METRICS: Record<ThemeName, FrameMetrics> = {
  aero: AERO_METRICS,
  modus: MODUS_METRICS,
  i3: I3_METRICS,
};

const chosen = signal<
  Record<"name" | ShellSurface, ThemeName> & {
    modusCaption: ReturnType<typeof modusCaptionColors>;
  }
>({
  name: "modus",
  bar: "modus",
  start: "modus",
  launcher: "modus",
  controls: "modus",
  modusCaption: modusCaptionColors(undefined),
});

export const frameTheme = computed(() => chosen().name);
export const modusCaption = computed(() => chosen().modusCaption);
export const tilingMode = signal(false);

export function surfaceTheme(surface: ShellSurface): ThemeName {
  return chosen()[surface];
}

function themeName(value: unknown): ThemeName {
  return value === "aero" || value === "i3" ? value : "modus";
}

/** Apply the shell's resolved appearance in one update. */
export function setTheme(params: unknown): ThemeName {
  const styles =
    typeof params === "object" && params !== null
      ? (params as Record<string, unknown>)
      : {};
  const name = themeName(styles.name);
  chosen.set({
    name,
    bar: themeName(styles.bar),
    start: themeName(styles.start),
    launcher: themeName(styles.launcher),
    controls: themeName(styles.controls),
    modusCaption: modusCaptionColors(styles.modusAccent),
  });
  return name;
}

/** The frame's room in the theme now (not followed: a window's rect is read when it moves). */
export function frameMetrics(): FrameMetrics {
  const theme = frameTheme.peek();
  return theme === "i3" && !tilingMode.peek()
    ? I3_DESKTOP_METRICS
    : METRICS[theme];
}
