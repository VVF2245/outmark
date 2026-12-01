// Run with `npm test`.
import assert from "node:assert/strict";
import { test } from "node:test";
import { createLatestRunner } from "./latestRunner.ts";

const tick = () => new Promise((resolve) => setTimeout(resolve, 0));

test("calls never overlap and the last value always runs", async () => {
  const seen: string[] = [];
  let active = 0;
  let overlapped = false;
  const run = createLatestRunner<string>(async (value) => {
    active++;
    if (active > 1) overlapped = true;
    await tick();
    seen.push(value);
    active--;
  });
  run("a");
  run("b");
  run("c");
  run("d");
  await new Promise((resolve) => setTimeout(resolve, 30));
  assert.equal(overlapped, false);
  assert.equal(seen[0], "a");
  assert.equal(seen[seen.length - 1], "d");
  assert.deepEqual(seen, ["a", "d"]);
});

test("a failing call, rejected or thrown, does not stop the next one", async () => {
  const seen: number[] = [];
  const run = createLatestRunner<number>((value) => {
    seen.push(value);
    if (value === 1) throw new Error("sync");
    if (value === 2) return Promise.reject(new Error("async"));
  });
  run(1);
  await tick();
  run(2);
  await tick();
  run(3);
  await tick();
  assert.deepEqual(seen, [1, 2, 3]);
});

test("runs again after going idle", async () => {
  const seen: number[] = [];
  const run = createLatestRunner<number>((value) => void seen.push(value));
  run(1);
  await tick();
  run(2);
  await tick();
  assert.deepEqual(seen, [1, 2]);
});
