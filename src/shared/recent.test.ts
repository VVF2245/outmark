// Run with `npm test`.
import assert from "node:assert/strict";
import { test } from "node:test";
import type { Job } from "./ipc/bindings/Job.ts";
import { recentBatches } from "./recent.ts";

function job(id: string, batch: string, toolId = "pdf_to_md"): Job {
  return { id, toolId, input: `C:\docs\${id}.pdf`, batch, createdAt: 0, status: { state: "queued" } };
}

test("recentBatches is empty without jobs", () => {
  assert.deepEqual(recentBatches([]), []);
});

test("recentBatches returns the newest batches first, at most the limit", () => {
  const jobs = [job("1", "a"), job("2", "b"), job("3", "a"), job("4", "c", "md_to_pdf"), job("5", "d")];
  const recent = recentBatches(jobs, 3);
  assert.deepEqual(recent.map((r) => r.batch), ["d", "c", "b"]);
  assert.equal(recent[1].toolId, "md_to_pdf");
  assert.equal(recentBatches(jobs, 10)[3].jobs.length, 2);
});

test("recentBatches orders by creation time: a retried batch with new ids stays where it was", () => {
  const at = (j: Job, createdAt: number): Job => ({ ...j, createdAt });
  // batch "a" is the oldest, but its jobs were retried and now are listed last (new ids)
  const jobs = [at(job("2", "b"), 20), at(job("3", "c"), 30), at(job("4", "a"), 10), at(job("5", "a"), 10)];
  assert.deepEqual(recentBatches(jobs, 3).map((r) => r.batch), ["c", "b", "a"]);
  assert.deepEqual(recentBatches(jobs, 2).map((r) => r.batch), ["c", "b"]);
});
