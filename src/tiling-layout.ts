import type { Rect } from "./window-manager";

export type Axis = "width" | "height";
export type Direction = "Left" | "Right" | "Up" | "Down";
export type Size = Pick<Rect, Axis>;
export type Tree = string | Split;

export interface Gaps {
  inner: number;
  outer: number;
}

export const DEFAULT_GAPS: Gaps = { inner: 4, outer: 4 };

interface Split {
  axis: Axis;
  weight: number;
  first: Tree;
  second: Tree;
}

export const directionAxis = (direction: Direction): Axis =>
  direction === "Left" || direction === "Right" ? "width" : "height";

export const directionStep = (direction: Direction): -1 | 1 =>
  direction === "Left" || direction === "Up" ? -1 : 1;

export const longerAxis = (rect: Rect): Axis =>
  rect.width >= rect.height ? "width" : "height";

export function leaves(tree: Tree): string[] {
  return typeof tree === "string"
    ? [tree]
    : [...leaves(tree.first), ...leaves(tree.second)];
}

export function mapLeaves(
  tree: Tree,
  map: (id: string) => Tree | undefined,
): Tree | undefined {
  if (typeof tree === "string") return map(tree);
  const first = mapLeaves(tree.first, map);
  const second = mapLeaves(tree.second, map);
  if (first === undefined || second === undefined) return first ?? second;
  return { ...tree, first, second };
}

export function split(first: Tree, second: Tree, axis: Axis): Split {
  return { axis, weight: 0.5, first, second };
}

interface Plan {
  tree: Tree;
  min: Size;
  children?: [Plan, Plan];
}

function plan(
  tree: Tree,
  sizes: ReadonlyMap<string, Size>,
  gap: number,
): Plan | undefined {
  if (typeof tree === "string") {
    const min = sizes.get(tree);
    return min && { tree, min };
  }
  const first = plan(tree.first, sizes, gap);
  const second = plan(tree.second, sizes, gap);
  if (!first || !second) return first ?? second;
  const min = {
    width: Math.max(first.min.width, second.min.width),
    height: Math.max(first.min.height, second.min.height),
  };
  min[tree.axis] = first.min[tree.axis] + gap + second.min[tree.axis];
  return { tree, min, children: [first, second] };
}

function fit(
  tree: Tree,
  area: Rect,
  sizes: ReadonlyMap<string, Size>,
  gaps: Gaps,
): { root: Plan; area: Rect; gap: number } | undefined {
  const max = Math.max(gaps.inner, gaps.outer);
  let low = 0;
  let high = max;
  let best: { root: Plan; area: Rect; gap: number } | undefined;
  while (low <= high) {
    const level = Math.floor((low + high) / 2);
    const ratio = max > 0 ? level / max : 0;
    const gap = Math.floor(ratio * gaps.inner);
    const outer = Math.floor(ratio * gaps.outer);
    const root = plan(tree, sizes, gap);
    if (!root) return undefined;
    const inner = {
      x: area.x + outer,
      y: area.y + outer,
      width: area.width - 2 * outer,
      height: area.height - 2 * outer,
    };
    if (root.min.width <= inner.width && root.min.height <= inner.height) {
      best = { root, area: inner, gap };
      low = level + 1;
    } else high = level - 1;
  }
  return best;
}

function firstExtent(
  tree: Split,
  first: Plan,
  second: Plan,
  total: number,
): number {
  return Math.max(
    first.min[tree.axis],
    Math.min(total - second.min[tree.axis], Math.round(total * tree.weight)),
  );
}

function partitions(
  rect: Rect,
  axis: Axis,
  extent: number,
  gap: number,
): [Rect, Rect] {
  const start = axis === "width" ? "x" : "y";
  return [
    { ...rect, [axis]: extent },
    {
      ...rect,
      [start]: rect[start] + extent + gap,
      [axis]: rect[axis] - extent - gap,
    },
  ];
}

// The compositor uses the xdg_toplevel resize edge bits.
const TOP = 1,
  BOTTOM = 2,
  LEFT = 4,
  RIGHT = 8;

export interface Tile {
  rect: Rect;
  edges: number;
}

export function solve(
  tree: Tree,
  area: Rect,
  sizes: ReadonlyMap<string, Size>,
  gaps = DEFAULT_GAPS,
): Map<string, Tile> | undefined {
  const result = new Map<string, Tile>();
  if (sizes.size === 0) return result;
  const fitted = fit(tree, area, sizes, gaps);
  if (!fitted) return undefined;
  const { gap } = fitted;
  function place(node: Plan, rect: Rect, edges: number): void {
    if (typeof node.tree === "string") {
      result.set(node.tree, { rect, edges });
      return;
    }
    const [first, second] = node.children!;
    const { axis } = node.tree;
    const [a, b] = partitions(
      rect,
      axis,
      firstExtent(node.tree, first, second, rect[axis] - gap),
      gap,
    );
    const movable = rect[axis] > node.min[axis];
    const end = axis === "width" ? RIGHT : BOTTOM;
    const start = axis === "width" ? LEFT : TOP;
    place(first, a, movable ? edges | end : edges & ~end);
    place(second, b, movable ? edges | start : edges & ~start);
  }
  place(fitted.root, fitted.area, 0);
  return result;
}

/** Adjust the nearest divider on this side. Keyboard resize can use the opposite side. */
export function resize(
  tree: Tree,
  area: Rect,
  sizes: ReadonlyMap<string, Size>,
  id: string,
  direction: Direction,
  delta: number,
  gaps = DEFAULT_GAPS,
  sharedOnly = false,
): Tree {
  const fitted = fit(tree, area, sizes, gaps);
  if (!fitted) return tree;
  const { gap } = fitted;
  const axis = directionAxis(direction);
  const step = directionStep(direction);
  let preferred: Split | undefined;
  let alternate: Split | undefined;
  const weights = new Map<Split, number>();
  function locate(node: Plan, rect: Rect): boolean {
    if (typeof node.tree === "string") return node.tree === id;
    const [first, second] = node.children!;
    const branch = node.tree;
    const total = rect[branch.axis] - gap;
    const extent = firstExtent(branch, first, second, total);
    const [a, b] = partitions(rect, branch.axis, extent, gap);
    const inFirst = locate(first, a);
    if (!inFirst && !locate(second, b)) return false;
    if (branch.axis === axis) {
      const next = Math.max(
        first.min[axis],
        Math.min(total - second.min[axis], extent + delta),
      );
      weights.set(branch, next / total);
      if ((inFirst ? 1 : -1) === step) preferred ??= branch;
      else alternate ??= branch;
    }
    return true;
  }
  locate(fitted.root, fitted.area);
  const divider = preferred ?? (sharedOnly ? undefined : alternate);
  if (!divider) return tree;
  function update(branch: Tree): Tree {
    if (typeof branch === "string") return branch;
    if (branch === divider)
      return { ...branch, weight: weights.get(divider!)! };
    return {
      ...branch,
      first: update(branch.first),
      second: update(branch.second),
    };
  }
  return update(tree);
}

export function neighbour(
  id: string,
  from: Rect,
  direction: Direction,
  rects: ReadonlyMap<string, Rect>,
): string | undefined {
  const axis = directionAxis(direction);
  const step = directionStep(direction);
  const [main, cross] =
    axis === "width" ? (["x", "y"] as const) : (["y", "x"] as const);
  const across = axis === "width" ? "height" : "width";
  const center = from[main] + from[axis] / 2;
  let best: string | undefined;
  let bestScore = Infinity;
  let bestOverlaps = false;
  for (const [candidate, rect] of rects) {
    if (candidate === id) continue;
    const distance = step * (rect[main] + rect[axis] / 2 - center);
    if (distance <= 0) continue;
    const gap = Math.max(
      0,
      rect[cross] - from[cross] - from[across],
      from[cross] - rect[cross] - rect[across],
    );
    const alignment = Math.abs(
      rect[cross] + rect[across] / 2 - from[cross] - from[across] / 2,
    );
    const overlaps = gap === 0;
    if (bestOverlaps && !overlaps) continue;
    const score = Math.hypot(distance, gap * 3) + alignment / 10;
    if (overlaps === bestOverlaps && score >= bestScore) continue;
    best = candidate;
    bestScore = score;
    bestOverlaps = overlaps;
  }
  return best;
}
