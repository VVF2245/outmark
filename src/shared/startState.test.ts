// Run with `npm test`.
import assert from "node:assert/strict";
import { test } from "node:test";
import { summarize } from "./batch.ts";
import type { Job } from "./ipc/bindings/Job.ts";
import { firstError, firstFailed, firstOutput, parentDir, retryableIds, startPhase } from "./startState.ts";

function job(id: string, status: Job["status"]): Job {
  return { id, toolId: "pdf_to_md", input: `C:\\docs\\${id}.pdf`, batch: "a", createdAt: 0, status };
}
const ok = (id: string, out = `C:\\out\\${id}.md`): Job =>
  job(id, { state: "succeeded", outcome: { outputs: [out], report: { warnings: [] } } });
const summary = (jobs: Job[]) => (jobs.length ? summarize("a", jobs) : null);

test("files in the list win over any batch state", () => {
  assert.equal(startPhase(2, false, summary([job("1", { state: "running", progress: 0.2 })])), "ready");
  assert.equal(startPhase(1, false, null), "ready");
});

test("starting wins over everything", () => {
  assert.equal(startPhase(0, true, null), "starting");
  assert.equal(startPhase(3, true, null), "starting");
});

test("empty list follows the last batch", () => {
  assert.equal(startPhase(0, false, null), "idle");
  assert.equal(startPhase(0, false, summary([job("1", { state: "queued" })])), "processing");
  assert.equal(startPhase(0, false, summary([ok("1"), job("2", { state: "running", progress: 0.5 })])), "processing");
  assert.equal(startPhase(0, false, summary([ok("1"), ok("2")])), "done");
  assert.equal(startPhase(0, false, summary([ok("1"), job("2", { state: "failed", error: { code: "corrupt" } })])), "error");
  // converted plus cancelled, no failures: the result stays visible
  assert.equal(startPhase(0, false, summary([ok("1"), job("2", { state: "cancelled" })])), "done");
  // nothing converted at all
  assert.equal(startPhase(0, false, summary([job("1", { state: "cancelled" })])), "idle");
});

test("retryableIds takes only failed jobs", () => {
  const jobs = [ok("1"), job("2", { state: "failed", error: { code: "corrupt" } }), job("3", { state: "cancelled" })];
  assert.deepEqual(retryableIds(jobs), ["2"]);
  assert.deepEqual(firstFailed(jobs), { input: "C:\\docs\\2.pdf", error: { code: "corrupt" } });
  assert.equal(firstFailed([ok("1")]), null);
  assert.deepEqual(firstError(jobs), { code: "corrupt" });
  assert.equal(firstError([ok("1")]), null);
});

test("firstOutput and parentDir", () => {
  assert.equal(firstOutput([job("1", { state: "queued" }), ok("2")]), "C:\\out\\2.md");
  assert.equal(firstOutput([job("1", { state: "queued" })]), null);
  assert.equal(parentDir("C:\\out\\a.md"), "C:\\out");
  assert.equal(parentDir("C:\\a.md"), "C:\\");
  assert.equal(parentDir("/home/ana/a.md"), "/home/ana");
  assert.equal(parentDir("/a.md"), "/");
});
