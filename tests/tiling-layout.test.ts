import assert from "node:assert/strict";
import { test } from "node:test";
import { neighbour, solve, split } from "../src/tiling-layout";
import { requiresFloating, TilingLayout, type Container } from "../src/tiling";

const area = { x: 100, y: 200, width: 100, height: 80 };
const half = split("a", "b", "width");
const minimum = { width: 30, height: 24 };
const sizes = new Map([
  ["a", minimum],
  ["b", minimum],
]);
const noGaps = { inner: 0, outer: 0 };

function container(id: string, desktop = 0): Container {
  return { id, desktop, minimum, members: [id], visible: true };
}

test("Run floats without exempting other shell windows or matching titles", () => {
  assert.equal(requiresFloating("paravent-shell", false, "Run"), true);
  assert.equal(
    requiresFloating("paravent-shell", false, "Control Panel"),
    false,
  );
  assert.equal(requiresFloating("tower", false, "Run"), false);
});

test("Cliché and transient windows require floating placement", () => {
  assert.equal(requiresFloating("cliche", false), true);
  assert.equal(requiresFloating("tower", true), true);
  for (const appId of ["tower", "classeur", "ardoise", null])
    assert.equal(requiresFloating(appId, false), false);
});

test("zero gaps cover the work area edge to edge", () => {
  const rects = solve(half, area, sizes, noGaps);
  assert.deepEqual(
    [...rects!],
    [
      ["a", { rect: { x: 100, y: 200, width: 50, height: 80 }, edges: 8 }],
      ["b", { rect: { x: 150, y: 200, width: 50, height: 80 }, edges: 4 }],
    ],
  );
});

test("default gaps apply once at the output and each split", () => {
  const tree = split(half, "c", "height");
  const rects = solve(tree, area, new Map([...sizes, ["c", minimum]]));
  assert.deepEqual(
    [...rects!],
    [
      ["a", { rect: { x: 104, y: 204, width: 44, height: 34 }, edges: 10 }],
      ["b", { rect: { x: 152, y: 204, width: 44, height: 34 }, edges: 6 }],
      ["c", { rect: { x: 104, y: 242, width: 92, height: 34 }, edges: 1 }],
    ],
  );
});

test("gaps shrink before a minimum size rejects a split", () => {
  const narrow = { ...area, width: 66 };
  assert.deepEqual(
    [...solve(half, narrow, sizes)!],
    [
      ["a", { rect: { x: 102, y: 202, width: 30, height: 76 }, edges: 0 }],
      ["b", { rect: { x: 134, y: 202, width: 30, height: 76 }, edges: 0 }],
    ],
  );
  assert.equal(solve(half, { ...narrow, width: 59 }, sizes), undefined);
});

test("a lone tile has no handles, even when other slots exist", () => {
  for (const outer of [0, 12]) {
    const tiles = solve(half, area, new Map([["a", minimum]]), {
      inner: 4,
      outer,
    });
    assert.equal(tiles!.get("a")!.edges, 0);
  }
});

test("a fixed inner split replaces the inherited edge on that side", () => {
  const tree = split(split("a", "b", "width"), "c", "width");
  const tiles = solve(tree, area, new Map([...sizes, ["c", minimum]]), noGaps)!;
  assert.equal(tiles.get("a")!.edges, 0);
  assert.equal(tiles.get("b")!.edges, 8);
  assert.equal(tiles.get("c")!.edges, 4);
});

test("floating and minimized containers keep their slot", () => {
  const layout = new TilingLayout();
  const a = container("a");
  const b = container("b");
  const areas = new Map([[0, area]]);
  layout.reconcile([a], areas, []);
  layout.prepareSplit("height");
  layout.reconcile([a, b], areas, ["a"]);
  const both = [...layout.tiles];
  assert.ok(layout.tiles.get("a")!.rect.y < layout.tiles.get("b")!.rect.y);
  layout.setFloating("a", true);
  layout.reconcile([a, b], areas, []);
  assert.deepEqual([...layout.tiles.keys()], ["b"]);
  assert.equal(layout.tiles.get("b")!.edges, 0);
  layout.setFloating("a", false);
  layout.reconcile([a, { ...b, visible: false }], areas, []);
  assert.deepEqual([...layout.tiles.keys()], ["a"]);
  assert.equal(layout.tiles.get("a")!.edges, 0);
  layout.reconcile([a, b], areas, []);
  assert.deepEqual([...layout.tiles], both);
});

test("a new leaf that cannot fit leaves the existing split usable", () => {
  const layout = new TilingLayout();
  const a = container("a");
  const b = container("b");
  const large = { ...container("large"), minimum: { width: 99, height: 79 } };
  const areas = new Map([[0, area]]);
  layout.reconcile([a, b], areas, []);
  assert.deepEqual([...layout.tiles.keys()], ["a", "b"]);
  layout.reconcile([a, b, large], areas, ["a"]);
  assert.deepEqual([...layout.tiles.keys()], ["a", "b"]);
});

test("the floating shortcut keeps its slot when a workspace changes outputs", () => {
  const layout = new TilingLayout();
  const a = container("a");
  const right = { ...area, x: -160 };
  const areas = new Map([[0, area]]);
  layout.reconcile([a], areas, []);
  assert.equal(layout.toggleFloating("a"), true);
  areas.set(0, right);
  layout.reconcile([a], areas, []);
  assert.equal(layout.tiles.has("a"), false);
  assert.equal(layout.hasSlot("a"), true);

  assert.equal(layout.toggleFloating("a"), false);
  layout.reconcile([a], areas, []);
  assert.equal(layout.tiles.get("a")?.rect.x, right.x + layout.gaps.outer);
  assert.equal(layout.tiles.get("a")?.edges, 0);
});

test("the floating shortcut does not lock out a window that did not fit", () => {
  const layout = new TilingLayout();
  const a = container("a");
  const narrow = new Map([[0, { ...area, width: minimum.width - 1 }]]);
  layout.reconcile([a], narrow, []);
  assert.equal(layout.tiles.has("a"), false);

  assert.equal(layout.toggleFloating("a"), false);
  layout.reconcile([a], new Map([[0, area]]), []);
  assert.equal(layout.tiles.has("a"), true);
});

test("an unplugged output leaves its tree hidden across reload", () => {
  const layout = new TilingLayout();
  const a = container("a", 1);
  const b = container("b", 1);
  const c = container("c", 2);
  const areas = new Map([
    [2, area],
    [1, { ...area, x: 300 }],
  ]);
  layout.reconcile([a, b, c], areas, []);
  const snapshot = layout.snapshot();
  const reloaded = new TilingLayout();
  reloaded.restore(snapshot);
  areas.delete(1);
  reloaded.reconcile([a, b, c], areas, []);
  assert.deepEqual([...reloaded.tiles.keys()], ["c"]);
  assert.deepEqual(reloaded.snapshot().workspaces, snapshot.workspaces);
  reloaded.reconcile([a, b, c], new Map([[1, area]]), []);
  assert.deepEqual([...reloaded.tiles.keys()], ["a", "b"]);
  assert.equal(reloaded.tiles.get("a")?.rect.x, area.x + layout.gaps.outer);
  assert.equal(
    reloaded.tiles.get("b")?.rect.width,
    layout.tiles.get("b")?.rect.width,
  );
});

test("moving a group across outputs inserts it into the target workspace", () => {
  const layout = new TilingLayout();
  const group = { ...container("active", 1), members: ["active", "tab"] };
  const other = container("other", 1);
  const right = { ...area, x: 300 };
  const areas = new Map([
    [1, area],
    [2, right],
  ]);
  layout.reconcile([group, other], areas, []);
  layout.reconcile([{ ...group, desktop: 2 }, other], areas, []);
  assert.equal(layout.tiles.get("active")?.rect.x, right.x + layout.gaps.outer);
  assert.deepEqual(
    [...layout.tiles].map(([, tile]) => tile.rect.width),
    [92, 92],
  );
  assert.deepEqual(
    layout.snapshot().workspaces.map(({ desktop }) => desktop),
    [1, 2],
  );
});

test("pointer resize is relative to the starting split and can be undone", () => {
  const layout = new TilingLayout();
  const windows = [container("a"), container("b")];
  const areas = new Map([[0, area]]);
  const reflow = () => layout.reconcile(windows, areas, []);
  reflow();
  const original = [...layout.tiles];
  assert.equal(layout.beginResize("a", area, "Left"), undefined);
  const drag = layout.beginResize("a", area, "Right")!;
  drag(100);
  reflow();
  assert.equal(layout.tiles.get("b")!.rect.width, 30);
  drag(2);
  reflow();
  assert.equal(layout.tiles.get("a")!.rect.width, 46);
  drag(0);
  reflow();
  assert.deepEqual([...layout.tiles], original);
});

test("directional focus prefers the neighbouring tile in the same row", () => {
  const rects = new Map([
    ["b", { x: 146, y: 201, width: 40, height: 18 }],
    ["c", { x: 185, y: 235, width: 40, height: 40 }],
  ]);
  const from = { x: 105, y: 235, width: 40, height: 40 };
  assert.equal(neighbour("a", from, "Right", rects), "c");
});
