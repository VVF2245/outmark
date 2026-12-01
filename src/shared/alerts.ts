// What the header tells about jobs that ended badly and were not seen yet. Pure functions,
// so `npm test` covers them. Types come from the generated bindings: importing the IPC
// module would load Tauri.
import type { Job } from "./ipc/bindings/Job.ts";
import { hasWarnings } from "./batch.ts";
import { isFinished } from "./jobs.ts";

/** Failed jobs, and succeeded ones with warnings, that are not in `seen`. */
export function unseenAlerts(
  jobs: readonly Job[],
  seen: ReadonlySet<string>,
): { failed: number; warnings: number } {
  let failed = 0;
  let warnings = 0;
  for (const job of jobs) {
    if (seen.has(job.id)) continue;
    if (job.status.state === "failed") failed += 1;
    else if (hasWarnings(job)) warnings += 1;
  }
  return { failed, warnings };
}

/**
 * `seen` plus the ids of all finished jobs. Returns the same set when there is nothing to
 * add (the caller keeps it in state: a new set every time would render forever), and never
 * changes its input. Ids of jobs that are gone stay in the set: ids are never reused.
 */
export function markSeen(jobs: readonly Job[], seen: ReadonlySet<string>): ReadonlySet<string> {
  const added = jobs.filter((job) => isFinished(job) && !seen.has(job.id));
  if (added.length === 0) return seen;
  const next = new Set(seen);
  for (const job of added) next.add(job.id);
  return next;
}

/** Jobs running now and jobs waiting in the queue. */
export function activeCounts(jobs: readonly Job[]): { running: number; queued: number } {
  let running = 0;
  let queued = 0;
  for (const job of jobs) {
    if (job.status.state === "running") running += 1;
    else if (job.status.state === "queued") queued += 1;
  }
  return { running, queued };
}
