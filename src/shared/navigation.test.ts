// Run with `npm test`.
import assert from "node:assert/strict";
import { test } from "node:test";
import { MAX_HISTORY, back, canGoBack, current, initialHistory, open } from "./navigation.ts";

test("starts at home and cannot go back", () => {
  assert.deepEqual(current(initialHistory), { name: "home" });
  assert.equal(canGoBack(initialHistory), false);
  assert.equal(back(initialHistory), initialHistory);
});

test("opening the current screen changes nothing", () => {
  const h = open(initialHistory, { name: "tool", id: "a" });
  assert.equal(open(h, { name: "tool", id: "a" }), h);
  assert.equal(open(initialHistory, { name: "home" }), initialHistory);
});

test("a different tool is a different screen", () => {
  const h = open(open(initialHistory, { name: "tool", id: "a" }), { name: "tool", id: "b" });
  assert.deepEqual(current(h), { name: "tool", id: "b" });
  assert.deepEqual(current(back(h)), { name: "tool", id: "a" });
});

test("back from settings returns to the tool", () => {
  const h = open(open(initialHistory, { name: "tool", id: "a" }), { name: "settings" });
  assert.equal(canGoBack(h), true);
  assert.deepEqual(current(back(h)), { name: "tool", id: "a" });
  assert.deepEqual(current(back(back(h))), { name: "home" });
});

test("opening home clears the history", () => {
  const h = open(open(initialHistory, { name: "jobs" }), { name: "settings" });
  const home = open(h, { name: "home" });
  assert.deepEqual(current(home), { name: "home" });
  assert.equal(canGoBack(home), false);
});

test("does not mutate the previous history", () => {
  const before = open(initialHistory, { name: "jobs" });
  const snapshot = [...before];
  open(before, { name: "settings" });
  back(before);
  assert.deepEqual([...before], snapshot);
});

test("history stays bounded and keeps the newest screens", () => {
  let h = initialHistory;
  for (let i = 0; i < MAX_HISTORY * 3; i++) h = open(h, { name: "tool", id: `t${i}` });
  assert.equal(h.length, MAX_HISTORY);
  assert.deepEqual(current(h), { name: "tool", id: `t${MAX_HISTORY * 3 - 1}` });
});
