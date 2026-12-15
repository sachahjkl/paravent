/** The compositor also has defaults for sessions without a shell. */
export const TIMING = {
  open: 110,
  close: 110,
  minimize: 130,
  management: 160,
} as const;

const EVENTS = [
  "open",
  "close",
  "minimize",
  "restore",
  "rearrange",
  "workspace",
] as const;

export type MotionEvent = (typeof EVENTS)[number];
export type MotionCurve = readonly [number, number, number, number];

type Transition = {
  durationMs: number;
  opacity: number;
  scale: number;
  translateX: number;
  translateY: number;
  originX: number;
  originY: number;
  curve: MotionCurve;
};

export type MotionTransition = Transition & { classic: boolean };
type Profile = Record<MotionEvent, Transition> & {
  speed: number;
  classic: boolean;
};

function classicTransition(event: MotionEvent, durationMs: number): Transition {
  return {
    durationMs,
    opacity: 0,
    scale: 1,
    translateX: 0,
    translateY: event === "minimize" || event === "restore" ? 0.25 : 0.1,
    originX: 0.5,
    originY: 0.5,
    curve:
      event === "close" || event === "minimize"
        ? [0.4, 0, 1, 1]
        : [0, 0, 0.6, 1],
  };
}

function defaultProfile(off: boolean): Profile {
  return {
    classic: !off,
    speed: off ? 0 : 1,
    open: classicTransition("open", off ? 0 : TIMING.open),
    close: classicTransition("close", off ? 0 : TIMING.close),
    minimize: classicTransition("minimize", off ? 0 : TIMING.minimize),
    restore: classicTransition("restore", off ? 0 : TIMING.minimize),
    rearrange: classicTransition("rearrange", off ? 0 : TIMING.management),
    workspace: classicTransition("workspace", off ? 0 : TIMING.management),
  };
}

let desktop = defaultProfile(false);
let tiling = defaultProfile(true);
let tiled = false;
let animations = true;

export function setAnimations(on: boolean): void {
  animations = on;
}

export function setMotionMode(tiling: boolean): void {
  tiled = tiling;
}

function activeProfile(): Profile {
  return tiled ? tiling : desktop;
}

/** Unclassified shell and compositor transitions follow the active speed. */
export function motion(ms: number): number {
  const { speed } = activeProfile();
  return animations && speed > 0 ? Math.round(ms / speed) : 0;
}

export function windowMotion(event: MotionEvent): MotionTransition {
  const profile = activeProfile();
  const transition = profile[event];
  return {
    ...transition,
    durationMs: animations && profile.speed > 0 ? transition.durationMs : 0,
    classic: profile.classic,
  };
}

function object(value: unknown): Record<string, unknown> | undefined {
  return value !== null && typeof value === "object"
    ? (value as Record<string, unknown>)
    : undefined;
}

function finite(value: unknown, min: number, max: number): number | undefined {
  return typeof value === "number" &&
    Number.isFinite(value) &&
    value >= min &&
    value <= max
    ? value
    : undefined;
}

function readTransition(value: unknown): Transition | undefined {
  const fields = object(value);
  if (!fields) return undefined;
  const durationMs = finite(fields.durationMs, 0, 4000);
  const opacity = finite(fields.opacity, 0, 1);
  const scale = finite(fields.scale, 0.1 - Number.EPSILON, 2);
  const translateX = finite(fields.translateX, -1, 1);
  const translateY = finite(fields.translateY, -1, 1);
  const originX = finite(fields.originX, 0, 1);
  const originY = finite(fields.originY, 0, 1);
  const curve = fields.curve;
  if (!Array.isArray(curve) || curve.length !== 4) return undefined;
  const x1 = finite(curve[0], 0, 1);
  const y1 = finite(curve[1], -1, 2);
  const x2 = finite(curve[2], 0, 1);
  const y2 = finite(curve[3], -1, 2);
  if (
    durationMs === undefined ||
    opacity === undefined ||
    scale === undefined ||
    translateX === undefined ||
    translateY === undefined ||
    originX === undefined ||
    originY === undefined ||
    x1 === undefined ||
    y1 === undefined ||
    x2 === undefined ||
    y2 === undefined
  )
    return undefined;
  return {
    durationMs,
    opacity,
    scale,
    translateX,
    translateY,
    originX,
    originY,
    curve: [x1, y1, x2, y2],
  };
}

function readProfile(value: unknown): Profile | undefined {
  const fields = object(value);
  if (!fields || typeof fields.classic !== "boolean") return undefined;
  const speed = fields.speed === 0 ? 0 : finite(fields.speed, 0.25, 3);
  if (speed === undefined) return undefined;
  const profile = defaultProfile(speed === 0);
  profile.classic = fields.classic;
  profile.speed = speed;
  for (const event of EVENTS) {
    const transition = readTransition(fields[event]);
    if (!transition) return undefined;
    profile[event] = transition;
  }
  return profile;
}

/** Keep the last complete pair if the socket sends an invalid value. */
export function setMotionProfile(value: unknown): void {
  const payload = object(value);
  const nextDesktop = readProfile(payload?.desktop);
  const nextTiling = readProfile(payload?.tiling);
  if (nextDesktop && nextTiling) {
    desktop = nextDesktop;
    tiling = nextTiling;
  }
}
