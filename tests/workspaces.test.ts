import assert from "node:assert/strict";
import { test } from "node:test";
import {
  DESKTOP_COUNT,
  desktopForKey,
  isDesktopIndex,
  occupiedFromMask,
  OVERVIEW_TITLE_HEIGHT,
  overviewLayout,
  overviewStep,
  wrapDesktop,
} from "../src/workspaces";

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
  const { cells } = overviewLayout(1280, 800, [0, 5, 9], 7);
  assert.deepEqual(
    cells.map(({ desktop, occupied }) => [desktop, occupied]),
    [
      [0, true],
      [5, true],
      [9, true],
      [7, false],
    ],
  );
  assert.equal(overviewLayout(1280, 800, [], 9).cells[0].desktop, 9);
  assert.equal(overviewLayout(1280, 800, [0, 5], 5).cells.at(-1)?.desktop, 1);
});

test("ten previews and their labels fit landscape and portrait outputs", () => {
  const occupied = occupiedFromMask(0b1111111111);
  for (const [width, height] of [
    [1280, 800],
    [800, 1280],
  ]) {
    const { cells } = overviewLayout(width, height, occupied, 9);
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
