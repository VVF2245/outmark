import assert from "node:assert/strict";
import { test } from "node:test";
import type { FileInfo } from "../../shared/ipc/bindings/FileInfo.ts";
import { createInfoQueue } from "./infoQueue.ts";

/** A `load` whose answers the test settles by hand. */
function harness(concurrency = 2) {
  const calls: string[] = [];
  const pending = new Map<string, { resolve: (i: FileInfo) => void; reject: (e: unknown) => void }>();
  const results: [string, FileInfo | null][] = [];
  const queue = createInfoQueue({
    concurrency,
    load: (path) => {
      calls.push(path);
      return new Promise<FileInfo>((resolve, reject) => pending.set(path, { resolve, reject }));
    },
    onResult: (path, info) => results.push([path, info]),
  });
  return { queue, calls, pending, results };
}

const info = (size: number): FileInfo => ({ size, pages: null });
const tick = () => new Promise((resolve) => setImmediate(resolve));

test("asks for at most `concurrency` files at a time and for each one once", async () => {
  const { queue, calls, pending } = harness(2);
  const files = ["a", "b", "c", "d"];
  queue.sync(files);
  queue.sync(files); // again: nothing new
  assert.deepEqual(calls, ["a", "b"]);
  pending.get("a")!.resolve(info(1));
  await tick();
  assert.deepEqual(calls, ["a", "b", "c"]);
  queue.sync(files);
  assert.deepEqual(calls, ["a", "b", "c"]);
});

test("a rejected promise counts as unreadable and the queue goes on", async () => {
  const { queue, calls, pending, results } = harness(1);
  queue.sync(["a", "b"]);
  pending.get("a")!.reject(new Error("boom"));
  await tick();
  assert.deepEqual(results, [["a", null]]);
  assert.deepEqual(calls, ["a", "b"]);
});

test("a load that throws is unreadable too", async () => {
  const results: [string, FileInfo | null][] = [];
  const queue = createInfoQueue({
    concurrency: 1,
    load: () => {
      throw new Error("sync");
    },
    onResult: (path, info) => results.push([path, info]),
  });
  queue.sync(["a"]);
  await tick();
  assert.deepEqual(results, [["a", null]]);
});

test("a file removed while waiting is never asked for", async () => {
  const { queue, calls, pending } = harness(1);
  queue.sync(["a", "b", "c"]);
  queue.sync(["a", "c"]);
  pending.get("a")!.resolve(info(1));
  await tick();
  assert.deepEqual(calls, ["a", "c"]);
});

test("the answer for a file removed while in flight is ignored", async () => {
  const { queue, pending, results } = harness(2);
  queue.sync(["a"]);
  queue.sync([]);
  pending.get("a")!.resolve(info(1));
  await tick();
  assert.deepEqual(results, []);
});

test("a file removed and added again is read again, and only the new answer counts", async () => {
  const { queue, calls, pending, results } = harness(2);
  queue.sync(["a"]);
  const first = pending.get("a")!;
  queue.sync([]);
  queue.sync(["a"]);
  assert.deepEqual(calls, ["a", "a"]);
  const second = pending.get("a")!;
  first.resolve(info(1)); // stale
  second.resolve(info(2));
  await tick();
  assert.deepEqual(results, [["a", info(2)]]);
});

test("nothing is reported or started after dispose", async () => {
  const { queue, calls, pending, results } = harness(1);
  queue.sync(["a", "b"]);
  queue.dispose();
  pending.get("a")!.resolve(info(1));
  await tick();
  queue.sync(["c"]);
  assert.deepEqual(calls, ["a"]);
  assert.deepEqual(results, []);
});
