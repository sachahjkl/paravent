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

function container(id: string, desktop = 0, output = "left"): Container {
  return { id, desktop, output, minimum, members: [id], visible: true };
}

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
      ["a", { x: 100, y: 200, width: 50, height: 80 }],
      ["b", { x: 150, y: 200, width: 50, height: 80 }],
    ],
  );
});

test("default gaps apply once at the output and each split", () => {
  const tree = split(half, "c", "height");
  const rects = solve(tree, area, new Map([...sizes, ["c", minimum]]));
  assert.deepEqual(
    [...rects!],
    [
      ["a", { x: 104, y: 204, width: 44, height: 34 }],
      ["b", { x: 152, y: 204, width: 44, height: 34 }],
      ["c", { x: 104, y: 242, width: 92, height: 34 }],
    ],
  );
});

test("gaps shrink before a minimum size rejects a split", () => {
  const narrow = { ...area, width: 66 };
  assert.deepEqual(
    [...solve(half, narrow, sizes)!],
    [
      ["a", { x: 102, y: 202, width: 30, height: 76 }],
      ["b", { x: 134, y: 202, width: 30, height: 76 }],
    ],
  );
  assert.equal(solve(half, { ...narrow, width: 59 }, sizes), undefined);
});

test("floating and minimized containers keep their slot", () => {
  const layout = new TilingLayout();
  const a = container("a");
  const b = container("b");
  const areas = new Map([["left", area]]);
  layout.reconcile([a], areas, [], true);
  layout.prepareSplit("height");
  layout.reconcile([a, b], areas, ["a"], false);
  const both = [...layout.rectangles];
  assert.ok(layout.rectangles.get("a")!.y < layout.rectangles.get("b")!.y);
  layout.setFloating("a", true);
  layout.reconcile([a, b], areas, [], false);
  assert.deepEqual([...layout.rectangles.keys()], ["b"]);
  layout.setFloating("a", false);
  layout.reconcile([a, { ...b, visible: false }], areas, [], false);
  assert.deepEqual([...layout.rectangles.keys()], ["a"]);
  layout.reconcile([a, b], areas, [], false);
  assert.deepEqual([...layout.rectangles], both);
});

test("a new leaf that cannot fit leaves the existing split usable", () => {
  const layout = new TilingLayout();
  const a = container("a");
  const b = container("b");
  const large = { ...container("large"), minimum: { width: 99, height: 79 } };
  const areas = new Map([["left", area]]);
  layout.reconcile([a, b], areas, [], false);
  assert.deepEqual([...layout.rectangles.keys()], ["a", "b"]);
  layout.reconcile([a, b, large], areas, ["a"], false);
  assert.deepEqual([...layout.rectangles.keys()], ["a", "b"]);
});

test("the floating shortcut keeps a slot on its new output", () => {
  const layout = new TilingLayout();
  const a = container("a");
  const right = { ...area, x: -160 };
  const areas = new Map([
    ["left", area],
    ["right", right],
  ]);
  layout.reconcile([a], areas, [], false);
  assert.equal(layout.moveToOutput("a", "right", right), true);
  layout.reconcile([a], areas, [], false);
  const tile = layout.rectangles.get("a");
  assert.equal(tile?.x, right.x + layout.gaps.outer);

  assert.equal(layout.toggleFloating("a"), true);
  layout.reconcile([a], areas, [], false);
  assert.equal(layout.rectangles.has("a"), false);
  assert.equal(layout.output("a"), "right");

  assert.equal(layout.toggleFloating("a"), false);
  layout.reconcile([a], areas, [], false);
  assert.deepEqual(layout.rectangles.get("a"), tile);
});

test("the floating shortcut does not lock out a window that did not fit", () => {
  const layout = new TilingLayout();
  const a = container("a");
  const narrow = new Map([["left", { ...area, width: minimum.width - 1 }]]);
  layout.reconcile([a], narrow, [], false);
  assert.equal(layout.rectangles.has("a"), false);

  assert.equal(layout.toggleFloating("a"), false);
  layout.reconcile([a], new Map([["left", area]]), [], false);
  assert.equal(layout.rectangles.has("a"), true);
});

test("an unplugged output migrates its tree on the same workspace", () => {
  const layout = new TilingLayout();
  const a = container("a", 1, "right");
  const b = container("b", 1, "right");
  const c = container("c", 2);
  const areas = new Map([
    ["left", area],
    ["right", { ...area, x: 300 }],
  ]);
  layout.reconcile([a, b, c], areas, [], false);
  const snapshot = layout.snapshot();
  const reloaded = new TilingLayout();
  reloaded.restore(snapshot);
  areas.delete("right");
  reloaded.reconcile([a, b, c], areas, [], false);
  assert.equal(reloaded.output("a"), "left");
  assert.equal(reloaded.output("b"), "left");
  assert.deepEqual(
    reloaded.snapshot().workspaces.map(({ desktop }) => desktop),
    [1, 2],
  );
  assert.ok(
    reloaded.rectangles.get("a")!.width < reloaded.rectangles.get("c")!.width,
  );
});

test("moving a group to an empty output preserves the other split and its workspace", () => {
  const layout = new TilingLayout();
  const group = { ...container("active", 1), members: ["active", "tab"] };
  const other = container("other", 1);
  const right = { ...area, x: 300 };
  const areas = new Map([
    ["left", area],
    ["right", right],
  ]);
  layout.reconcile([group, other], areas, [], false);
  assert.equal(layout.moveToOutput("active", "right", right), true);
  layout.reconcile([group, other], areas, [], false);
  assert.equal(layout.output("active"), "right");
  assert.deepEqual(
    [...layout.rectangles].map(([, rect]) => rect.width),
    [92, 92],
  );
  assert.deepEqual(
    layout.snapshot().workspaces.map(({ desktop }) => desktop),
    [1, 1],
  );
});

test("pointer resize is relative to the starting split and can be undone", () => {
  const layout = new TilingLayout();
  const windows = [container("a"), container("b")];
  const areas = new Map([["left", area]]);
  const reflow = () => layout.reconcile(windows, areas, [], false);
  reflow();
  const original = [...layout.rectangles];
  assert.equal(layout.beginResize("a", area, "Left"), undefined);
  const drag = layout.beginResize("a", area, "Right")!;
  drag(100);
  reflow();
  assert.equal(layout.rectangles.get("b")!.width, 30);
  drag(2);
  reflow();
  assert.equal(layout.rectangles.get("a")!.width, 46);
  drag(0);
  reflow();
  assert.deepEqual([...layout.rectangles], original);
});

test("directional focus prefers the neighbouring tile in the same row", () => {
  const rects = new Map([
    ["b", { x: 146, y: 201, width: 40, height: 18 }],
    ["c", { x: 185, y: 235, width: 40, height: 40 }],
  ]);
  const from = { x: 105, y: 235, width: 40, height: 40 };
  assert.equal(neighbour("a", from, "Right", rects), "c");
});
