export const DESKTOP_KEYS = [
  ["1", "ampersand"],
  ["2", "eacute"],
  ["3", "quotedbl"],
  ["4", "apostrophe"],
  ["5", "parenleft"],
  ["6", "minus"],
  ["7", "egrave"],
  ["8", "underscore"],
  ["9", "ccedilla"],
  ["0", "agrave"],
] as const;
export const DESKTOP_COUNT = DESKTOP_KEYS.length;

export function desktopForKey(key: string): number {
  return DESKTOP_KEYS.findIndex((keys: readonly string[]) =>
    keys.includes(key),
  );
}

export function isDesktopIndex(index: number): boolean {
  return Number.isInteger(index) && index >= 0 && index < DESKTOP_COUNT;
}

export function wrapDesktop(index: number): number {
  return ((index % DESKTOP_COUNT) + DESKTOP_COUNT) % DESKTOP_COUNT;
}

export function occupiedFromMask(mask: number): number[] {
  return Array.from({ length: DESKTOP_COUNT }, (_, index) => index).filter(
    (index) => (mask & (1 << index)) !== 0,
  );
}

export function assignWorkspaces(
  outputs: readonly string[],
  previous: Readonly<Record<string, number>>,
  occupied: ReadonlySet<number>,
): Record<string, number> {
  const assignments = new Map<string, number>();
  const assigned = new Set<number>();
  for (const output of outputs) {
    const workspace = previous[output];
    if (!isDesktopIndex(workspace) || assigned.has(workspace)) continue;
    assignments.set(output, workspace);
    assigned.add(workspace);
  }
  const available = Array.from(
    { length: DESKTOP_COUNT },
    (_, index) => index,
  ).filter((index) => !assigned.has(index));
  const empty = available.filter((index) => !occupied.has(index));
  const hidden = available.filter((index) => occupied.has(index));
  const free = [...empty, ...hidden];
  for (const output of outputs) {
    if (assignments.has(output)) continue;
    const workspace = free.shift();
    if (workspace !== undefined) assignments.set(output, workspace);
  }
  return Object.fromEntries(assignments);
}

export function selectWorkspace(
  assignments: Readonly<Record<string, number>>,
  workspace: number,
  output: string,
): { output: string; assignments: Record<string, number> } {
  const visible = Object.keys(assignments).find(
    (name) => assignments[name] === workspace,
  );
  if (visible !== undefined) return { output: visible, assignments };
  return { output, assignments: { ...assignments, [output]: workspace } };
}

export const OVERVIEW_TITLE_HEIGHT = 22;
const PREVIEW_GAP = 12;

export function overviewLayout(
  width: number,
  height: number,
  occupied: number[],
  active: number,
  visible: readonly number[],
) {
  const entries = occupied.map((desktop) => ({ desktop, occupied: true }));
  const empty = !occupied.includes(active)
    ? active
    : Array.from({ length: DESKTOP_COUNT }, (_, desktop) => desktop).find(
        (desktop) => !occupied.includes(desktop) && !visible.includes(desktop),
      );
  if (empty !== undefined) entries.push({ desktop: empty, occupied: false });

  const availableWidth = Math.floor(width * 0.94);
  const availableHeight = Math.floor(height * 0.94);
  const titleSpace = OVERVIEW_TITLE_HEIGHT + 3;
  let columns = 1;
  let scale = 0;
  for (let count = 1; count <= entries.length; count++) {
    const rows = Math.ceil(entries.length / count);
    const fit = Math.min(
      (availableWidth - (count - 1) * PREVIEW_GAP) / (count * width),
      (availableHeight - rows * titleSpace - (rows - 1) * PREVIEW_GAP) /
        (rows * height),
    );
    if (fit > scale) {
      columns = count;
      scale = fit;
    }
  }
  const cellWidth = Math.max(1, Math.floor(width * scale));
  const cellHeight = Math.max(1, Math.floor(height * scale));
  const rowCount = Math.ceil(entries.length / columns);
  const rowHeight = cellHeight + titleSpace;
  const top = Math.floor(
    (height - rowCount * rowHeight - (rowCount - 1) * PREVIEW_GAP) / 2,
  );
  const cells = entries.map((entry, index) => {
    const row = Math.floor(index / columns);
    const count = Math.min(columns, entries.length - row * columns);
    const left = Math.floor(
      (width - count * cellWidth - (count - 1) * PREVIEW_GAP) / 2,
    );
    return {
      ...entry,
      x: left + (index % columns) * (cellWidth + PREVIEW_GAP),
      y: top + row * (rowHeight + PREVIEW_GAP),
      width: cellWidth,
      height: cellHeight,
    };
  });
  return { columns, cells };
}

export function overviewStep(
  index: number,
  count: number,
  columns: number,
  key: "Left" | "Right" | "Up" | "Down" | "Tab",
  shift = false,
): number {
  const wrap = (index: number, limit: number) => (index + limit) % limit;
  if (key === "Tab") return wrap(index + (shift ? -1 : 1), count);
  const row = Math.floor(index / columns);
  const column = index % columns;
  if (key === "Left" || key === "Right") {
    const size = Math.min(columns, count - row * columns);
    return row * columns + wrap(column + (key === "Left" ? -1 : 1), size);
  }
  const targetRow = wrap(
    row + (key === "Up" ? -1 : 1),
    Math.ceil(count / columns),
  );
  return Math.min(targetRow * columns + column, count - 1);
}
