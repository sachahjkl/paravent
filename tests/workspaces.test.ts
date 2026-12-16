import assert from "node:assert/strict";
import { test } from "node:test";
import {
  assignWorkspaces,
  DESKTOP_COUNT,
  desktopForKey,
  isDesktopIndex,
  occupiedFromMask,
  OVERVIEW_TITLE_HEIGHT,
  overviewLayout,
  overviewStep,
  selectWorkspace,
  wrapDesktop,
} from "../src/workspaces";

test("workspace switches change only the requested output", () => {
  const initial = assignWorkspaces(["primary", "second"], {}, new Set());
  assert.deepEqual(initial, { primary: 0, second: 1 });
  const third = selectWorkspace(initial, 2, "second");
  assert.deepEqual(third, {
    output: "second",
    assignments: { primary: 0, second: 2 },
  });
  const first = selectWorkspace(third.assignments, 0, "second");
  assert.equal(first.output, "primary");
  assert.equal(first.assignments, third.assignments);
  assert.deepEqual(selectWorkspace(first.assignments, 1, "primary"), {
    output: "primary",
    assignments: { primary: 1, second: 2 },
  });
});

test("hotplug preserves visible assignments and leaves occupied workspaces hidden", () => {
  const saved = { primary: 4, second: 1 };
  const occupied = new Set([0, 1, 4]);
  const unplugged = assignWorkspaces(["primary"], saved, occupied);
  assert.deepEqual(unplugged, { primary: 4 });
  const plugged = assignWorkspaces(["new", "primary"], unplugged, occupied);
  assert.deepEqual(plugged, { primary: 4, new: 2 });
  assert.deepEqual(selectWorkspace(plugged, 1, "new").assignments, {
    primary: 4,
    new: 1,
  });
});

test("no more than ten outputs receive a workspace", () => {
  const outputs = Array.from({ length: 11 }, (_, i) => String(i));
  const assignments = assignWorkspaces(outputs, {}, new Set());
  assert.equal(Object.keys(assignments).length, DESKTOP_COUNT);
  assert.equal(new Set(Object.values(assignments)).size, DESKTOP_COUNT);
  assert.equal(assignments[outputs[10]], undefined);
});

test("the digit row reaches all ten desktops on QWERTY and AZERTY", () => {
  assert.equal(DESKTOP_COUNT, 10);
  assert.deepEqual(
    [..."1234567890"].map(desktopForKey),
    Array.from({ length: 10 }, (_, index) => index),
  );
  assert.equal(desktopForKey("agrave"), 9);
  assert.equal(desktopForKey("ampersand"), 0);
  assert.equal(desktopForKey("Escape"), -1);
});

test("desktop navigation wraps and session validation accepts workspace ten", () => {
  assert.equal(wrapDesktop(-1), 9);
  assert.equal(wrapDesktop(10), 0);
  assert.equal(isDesktopIndex(9), true);
  for (const index of [-1, 10, 1.5, NaN]) {
    assert.equal(isDesktopIndex(index), false);
  }
});

test("occupied desktop IDs have no duplicates and retain sparse numbering", () => {
  assert.deepEqual(occupiedFromMask(0), []);
  assert.deepEqual(occupiedFromMask((1 << 9) | (1 << 2) | 1), [0, 2, 9]);
});

test("the overview offers an unnumbered empty desktop", () => {
  const { cells } = overviewLayout(1280, 800, [0, 5, 9], 7, [1, 7]);
  assert.deepEqual(
    cells.map(({ desktop, occupied }) => [desktop, occupied]),
    [
      [0, true],
      [5, true],
      [9, true],
      [7, false],
    ],
  );
  assert.equal(overviewLayout(1280, 800, [], 9, [9]).cells[0].desktop, 9);
  assert.equal(
    overviewLayout(1280, 800, [0, 5], 5, [5]).cells.at(-1)?.desktop,
    1,
  );
});

test("the overview offers a new empty workspace only if it is hidden", () => {
  const visible = [0, 1, 3];
  const { cells } = overviewLayout(1280, 800, [1, 2], 1, visible);
  assert.deepEqual(
    cells.filter((cell) => !cell.occupied).map((cell) => cell.desktop),
    [4],
  );

  const full = overviewLayout(1280, 800, [1, 2, 4, 5, 6, 7, 8, 9], 1, visible);
  assert.ok(full.cells.every((cell) => cell.occupied));
});

test("ten previews and their labels fit landscape and portrait outputs", () => {
  const occupied = occupiedFromMask(0b1111111111);
  for (const [width, height] of [
    [1280, 800],
    [800, 1280],
  ]) {
    const { cells } = overviewLayout(width, height, occupied, 9, [9]);
    assert.equal(cells.length, 10);
    for (const [index, cell] of cells.entries()) {
      assert.ok(cell.x >= 0 && cell.y >= 0);
      assert.ok(cell.x + cell.width <= width);
      assert.ok(cell.y + cell.height + OVERVIEW_TITLE_HEIGHT + 3 <= height);
      for (const other of cells.slice(index + 1)) {
        assert.ok(
          cell.x + cell.width <= other.x ||
            other.x + other.width <= cell.x ||
            cell.y + cell.height + OVERVIEW_TITLE_HEIGHT + 3 <= other.y ||
            other.y + other.height + OVERVIEW_TITLE_HEIGHT + 3 <= cell.y,
        );
      }
    }
  }
});

test("overview navigation stays inside an incomplete grid", () => {
  assert.equal(overviewStep(3, 10, 4, "Down"), 7);
  assert.equal(overviewStep(7, 10, 4, "Down"), 9);
  assert.equal(overviewStep(9, 10, 4, "Right"), 8);
  assert.equal(overviewStep(9, 10, 4, "Tab"), 0);
  assert.equal(overviewStep(0, 10, 4, "Tab", true), 9);
  assert.equal(overviewStep(0, 1, 1, "Up"), 0);
});
