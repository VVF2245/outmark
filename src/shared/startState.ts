// What the main button of a tool screen shows, from the file list and the last batch.
// Pure functions, so `npm test` covers them.
import type { BatchSummary } from "./batch.ts";
import type { ConversionError } from "./ipc/bindings/ConversionError.ts";
import type { Job } from "./ipc/bindings/Job.ts";

export type StartPhase =
  /** Nothing to convert and nothing to report. */
  | "idle"
  /** Files wait in the list. */
  | "ready"
  /** The batch is being sent to the engine. */
  | "starting"
  /** The list is empty and the last batch still runs. */
  | "processing"
  /** The list is empty and the last batch ended with files converted and none failed. */
  | "done"
  /** The list is empty and the last batch ended with failures. */
  | "error";

/**
 * Files in the list always win: the queue accepts more, so the button offers to convert them.
 * `batch` is the summary of the last batch of the tool, or null when there is none.
 */
export function startPhase(fileCount: number, starting: boolean, batch: BatchSummary | null): StartPhase {
  if (starting) return "starting";
  if (fileCount > 0) return "ready";
  if (!batch || batch.total === 0) return "idle";
  if (!batch.finished) return "processing";
  if (batch.failed > 0) return "error";
  // cancelled files are the user's own doing: only what was converted counts
  return batch.succeeded + batch.withWarnings > 0 ? "done" : "idle";
}

/** First file the batch wrote, for "show in folder". */
export function firstOutput(jobs: Job[]): string | null {
  for (const job of jobs) {
    if (job.status.state === "succeeded" && job.status.outcome.outputs.length > 0) {
      return job.status.outcome.outputs[0];
    }
  }
  return null;
}

/** Folder of a path, for either kind of separator. */
export function parentDir(path: string): string {
  const cut = Math.max(path.lastIndexOf("\\"), path.lastIndexOf("/"));
  if (cut < 0) return path;
  // keep the root: "C:\" and "/" are folders on their own
  return cut === 0 || path[cut - 1] === ":" ? path.slice(0, cut + 1) : path.slice(0, cut);
}

/** Ids of the jobs a retry would queue again: the failed ones, not what the user cancelled. */
export function retryableIds(jobs: Job[]): string[] {
  return jobs.filter((j) => j.status.state === "failed").map((j) => j.id);
}

/** The first failed job, to say which file failed and why. */
export function firstFailed(jobs: Job[]): { input: string; error: ConversionError } | null {
  for (const job of jobs) if (job.status.state === "failed") return { input: job.input, error: job.status.error };
  return null;
}

/** Error of the first failed job, to explain the failure in one line. */
export function firstError(jobs: Job[]): ConversionError | null {
  for (const job of jobs) if (job.status.state === "failed") return job.status.error;
  return null;
}
