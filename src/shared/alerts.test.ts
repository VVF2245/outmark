// Run with `npm test`.
import assert from "node:assert/strict";
import { test } from "node:test";
import type { Job } from "./ipc/bindings/Job.ts";
import { activeCounts, markSeen, unseenAlerts } from "./alerts.ts";

function job(id: string, status: Job["status"]): Job {
  return { id, toolId: "pdf_to_md", input: `f${id}.pdf`, batch: "a", createdAt: 0, status };
}

const done = (code?: string): Job["status"] => ({
  state: "succeeded",
  outcome: { outputs: ["o.md"], report: { warnings: code ? [{ code, detail: "", page: null }] : [] } },
});
const failed: Job["status"] = { state: "failed", error: { code: "corrupt" } };

test("failed jobs and jobs with real warnings alert; informative notes and cancelled do not", () => {
  const jobs = [
    job("1", failed),
    job("2", done("tableLowConfidence")),
    job("3", done("modeChosenNotes")),
    job("4", done()),
    job("5", { state: "cancelled" }),
    job("6", { state: "queued" }),
  ];
  assert.deepEqual(unseenAlerts(jobs, new Set()), { failed: 1, warnings: 1 });
});

test("seen jobs do not alert", () => {
  const jobs = [job("1", failed), job("2", done("tableLowConfidence"))];
  assert.deepEqual(unseenAlerts(jobs, new Set(["1"])), { failed: 0, warnings: 1 });
  assert.deepEqual(unseenAlerts(jobs, new Set(["1", "2"])), { failed: 0, warnings: 0 });
});

test("markSeen adds finished jobs only, and does not change its input", () => {
  const seen: ReadonlySet<string> = new Set(["9"]);
  const next = markSeen(
    [job("1", failed), job("2", { state: "running", progress: 0.5 }), job("3", { state: "queued" })],
    seen,
  );
  assert.deepEqual([...next].sort(), ["1", "9"]);
  assert.deepEqual([...seen], ["9"]);
});

test("markSeen returns the same set when there is nothing to add", () => {
  const seen: ReadonlySet<string> = new Set(["1"]);
  assert.equal(markSeen([job("1", failed), job("2", { state: "queued" })], seen), seen);
  assert.equal(markSeen([], seen), seen);
});

test("a retried job has a new id, so it alerts again if it fails again", () => {
  let seen = markSeen([job("1", failed)], new Set());
  assert.deepEqual(unseenAlerts([job("1", failed)], seen), { failed: 0, warnings: 0 });
  // retry: the old job is replaced by a queued copy with a new id
  assert.deepEqual(unseenAlerts([job("2", { state: "queued" })], seen), { failed: 0, warnings: 0 });
  assert.deepEqual(unseenAlerts([job("2", failed)], seen), { failed: 1, warnings: 0 });
  seen = markSeen([job("2", failed)], seen);
  assert.deepEqual(unseenAlerts([job("2", failed)], seen), { failed: 0, warnings: 0 });
});

test("activeCounts counts running and queued jobs", () => {
  assert.deepEqual(
    activeCounts([
      job("1", { state: "running", progress: 0.1 }),
      job("2", { state: "queued" }),
      job("3", { state: "queued" }),
      job("4", failed),
    ]),
    { running: 1, queued: 2 },
  );
  assert.deepEqual(activeCounts([]), { running: 0, queued: 0 });
});
