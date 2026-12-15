import assert from "node:assert/strict";
import { test } from "node:test";
import { switcherInitialIndex, switcherPage } from "../src/window-switching";

test("the first step uses the focused window in either direction", () => {
  assert.equal(switcherInitialIndex(4, 0, 1), 1);
  assert.equal(switcherInitialIndex(4, 0, -1), 3);
  assert.equal(switcherInitialIndex(4, 2, 1), 3);
});

test("an empty workspace starts at an end of the focus history", () => {
  assert.equal(switcherInitialIndex(4, -1, 1), 0);
  assert.equal(switcherInitialIndex(4, -1, -1), 3);
  assert.equal(switcherInitialIndex(1, -1, 1), 0);
});

test("a page keeps the selected window visible beyond the texture budget", () => {
  assert.deepEqual(switcherPage(30, 0, 12), { first: 0, count: 12 });
  assert.deepEqual(switcherPage(30, 12, 12), { first: 12, count: 12 });
  assert.deepEqual(switcherPage(30, 29, 12), { first: 24, count: 6 });
});
