/** With no focused window, start at the first entry in the chosen direction. */
export function switcherInitialIndex(
  count: number,
  focusedIndex: number,
  step: number,
): number {
  if (focusedIndex < 0) return step < 0 ? count - 1 : 0;
  return (((focusedIndex + step) % count) + count) % count;
}

/** Keep the focus-history order while limiting the textures on one page. */
export function switcherPage(
  count: number,
  selected: number,
  capacity: number,
): { first: number; count: number } {
  const first = Math.floor(selected / capacity) * capacity;
  return { first, count: Math.min(capacity, count - first) };
}
