// Run with `npm test`.
import assert from "node:assert/strict";
import { test } from "node:test";
import type { Job } from "./ipc/bindings/Job.ts";
import { groupByBatch, hasWarnings, isInfo, reportText, stableOrder, summarize, waitingJobs } from "./batch.ts";

function job(id: string, batch: string, status: Job["status"], input = `C:\\docs\\f${id}.pdf`): Job {
  return { id, toolId: "pdf_to_md", input, batch, createdAt: 0, status };
}

const outcome = (warnings: { code: string; detail: string; page: number | null }[] = []) => ({
  outputs: ["C:\\out\\f.md"],
  report: { warnings },
});

test("groupByBatch keeps batches and their jobs in arrival order", () => {
  const groups = groupByBatch([
    job("1", "a", { state: "queued" }),
    job("2", "b", { state: "queued" }),
    job("3", "a", { state: "queued" }),
  ]);
  assert.deepEqual([...groups.keys()], ["a", "b"]);
  assert.deepEqual(groups.get("a")?.map((j) => j.id), ["1", "3"]);
});

test("summarize counts every state and the global progress", () => {
  const jobs = [
    job("1", "a", { state: "succeeded", outcome: outcome([{ code: "emptySlide", detail: "", page: 2 }]) }),
    job("2", "a", { state: "failed", error: { code: "corrupt" } }),
    job("3", "a", { state: "running", progress: 0.5 }),
    job("4", "a", { state: "queued" }),
    job("5", "a", { state: "cancelled" }),
  ];
  const s = summarize("a", jobs);
  assert.equal(s.total, 5);
  assert.equal(s.succeeded, 0);
  assert.equal(s.withWarnings, 1);
  assert.equal(s.failed, 1);
  assert.equal(s.cancelled, 1);
  assert.equal(s.running, 1);
  assert.equal(s.queued, 1);
  assert.equal(s.terminated, 3);
  // done: 1 + 1 + 1 + 0.5 + 0 over 5 jobs
  assert.equal(s.progress, 3.5 / 5);
  assert.equal(s.finished, false);
});

test("explanations do not count as warnings, and the counts add up to the total", () => {
  const info = { code: "modeChosenNotes", detail: "", page: null };
  const real = { code: "imagesSkipped", detail: "3", page: null };
  const jobs = [
    job("1", "a", { state: "succeeded", outcome: outcome() }),
    job("2", "a", { state: "succeeded", outcome: outcome([info]) }),
    job("3", "a", { state: "succeeded", outcome: outcome([info, real]) }),
    job("4", "a", { state: "failed", error: { code: "corrupt" } }),
  ];
  assert.deepEqual(jobs.map(hasWarnings), [false, false, true, false]);
  const s = summarize("a", jobs);
  assert.equal(s.succeeded, 2);
  assert.equal(s.withWarnings, 1);
  assert.equal(s.succeeded + s.withWarnings + s.failed + s.cancelled, s.total);
});

test("a joined table header only explains what was done; an unclear table is a warning", () => {
  assert.equal(isInfo("tableHeaderJoined"), true);
  assert.equal(isInfo("repeatedTextRemoved"), true);
  assert.equal(isInfo("tableLowConfidence"), false);
});

test("a batch is finished when nothing is queued or running", () => {
  const s = summarize("a", [
    job("1", "a", { state: "succeeded", outcome: outcome() }),
    job("2", "a", { state: "cancelled" }),
  ]);
  assert.equal(s.finished, true);
  assert.equal(s.progress, 1);
  assert.equal(summarize("empty", []).progress, 0);
});

test("stableOrder keeps known keys in place and adds new ones at the end", () => {
  assert.deepEqual(stableOrder([], ["a", "b"]), ["a", "b"]);
  assert.deepEqual(stableOrder(["a", "b"], ["b", "a", "c"]), ["a", "b", "c"]);
  assert.deepEqual(stableOrder(["a", "b", "c"], ["c", "a"]), ["a", "c"]);
});

test("stableOrder returns the same array when nothing changed", () => {
  const previous = ["a", "b"];
  assert.equal(stableOrder(previous, ["b", "a"]), previous);
});

test("waitingJobs marks queued jobs that have a running or queued job before them", () => {
  const jobs = [
    job("1", "a", { state: "queued" }),
    job("2", "a", { state: "queued" }),
    job("3", "b", { state: "running", progress: 0.2 }),
    job("4", "b", { state: "queued" }),
  ];
  assert.deepEqual([...waitingJobs(jobs)], ["2", "4"]);
  assert.deepEqual([...waitingJobs([job("1", "a", { state: "queued" })])], []);
  assert.deepEqual(
    [...waitingJobs([job("1", "a", { state: "cancelled" }), job("2", "a", { state: "queued" })])],
    [],
  );
});

test("the report lists each file with its result, warnings and errors", () => {
  const text = reportText(
    [
      job("1", "a", { state: "succeeded", outcome: outcome([{ code: "pageRendered", detail: "", page: 4 }]) }, "C:\\docs\\a.pdf"),
      job("2", "a", { state: "failed", error: { code: "corrupt" } }, "C:\\docs\\b.pdf"),
    ],
    (key) => key,
    (e) => `error:${e.code}`,
    (path) => path.split("\\").pop() ?? path,
  );
  assert.equal(
    text,
    [
      "a.pdf: jobs.succeeded",
      "  jobs.output: C:\\out\\f.md",
      "  warning.pageRendered",
      "b.pdf: jobs.failed",
      "  error:corrupt",
    ].join("\n"),
  );
});
