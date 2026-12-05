// Batches: the jobs created by one conversion. Pure functions, so `npm test` covers them.
// Types come from the generated bindings: importing the IPC module would load Tauri.
import type { Job } from "./ipc/bindings/Job";
import type { ConversionError } from "./ipc/bindings/ConversionError";
import type { ConversionWarning } from "./ipc/bindings/ConversionWarning";

export interface BatchSummary {
  batch: string;
  total: number;
  queued: number;
  running: number;
  /** Succeeded without warnings: the counts add up to the total. */
  succeeded: number;
  /** Succeeded with at least one warning (see `hasWarnings`). */
  withWarnings: number;
  failed: number;
  cancelled: number;
  /** Jobs that ended: succeeded, failed or cancelled. */
  terminated: number;
  /** 0..1: finished jobs count 1, the running one its own progress, queued ones 0. */
  progress: number;
  finished: boolean;
}

/** Report entries that only explain what was done. They are always shown, but a file that
 * has nothing else is not "with warnings" (with automatic mode, almost every PDF has one). */
const INFO_CODES: readonly string[] = [
  "modeChosenNotes",
  "modeChosenSlides",
  "pageRendered",
  "tableHeaderJoined",
  "repeatedTextRemoved",
];

export function isInfo(code: string): boolean {
  return INFO_CODES.includes(code);
}

/** The job succeeded, but its report has something the user should check. */
export function hasWarnings(job: Job): boolean {
  return (
    job.status.state === "succeeded" &&
    job.status.outcome.report.warnings.some((warning) => !isInfo(warning.code))
  );
}

/** A line of a report: one warning, or the same one on several pages. */
export interface ReportEntry {
  code: string;
  detail: string;
  /** Pages it is about, ascending and without repeats; empty for a warning about no page. */
  pages: number[];
}

/** Puts together the warnings that differ only in their page, where the first of them was.
 * Warnings about no page are left as they are. */
export function groupWarnings(warnings: readonly ConversionWarning[]): ReportEntry[] {
  const entries: ReportEntry[] = [];
  const byKind = new Map<string, ReportEntry>();
  for (const { code, detail, page } of warnings) {
    if (page === null) {
      entries.push({ code, detail, pages: [] });
      continue;
    }
    const kind = JSON.stringify([code, detail]);
    const entry = byKind.get(kind);
    if (!entry) {
      const first = { code, detail, pages: [page] };
      byKind.set(kind, first);
      entries.push(first);
    } else if (!entry.pages.includes(page)) {
      entry.pages.push(page);
      entry.pages.sort((a, b) => a - b);
    }
  }
  return entries;
}

/** The text of a report line. Several pages use the key `warning.<code>.pages`. */
export function warningText(
  { code, detail, pages }: ReportEntry,
  translate: (key: string, params?: Record<string, string | number>) => string,
): string {
  if (pages.length < 2) return translate(`warning.${code}`, { detail, page: pages[0] ?? "" });
  const list = `${pages.slice(0, -1).join(", ")}${translate("list.and")}${pages[pages.length - 1]}`;
  return translate(`warning.${code}.pages`, { detail, pages: list });
}

/** Groups jobs by batch. Batches and the jobs inside them keep the order they arrived in. */
export function groupByBatch(jobs: Job[]): Map<string, Job[]> {
  const groups = new Map<string, Job[]>();
  for (const job of jobs) {
    const group = groups.get(job.batch);
    if (group) group.push(job);
    else groups.set(job.batch, [job]);
  }
  return groups;
}

export function summarize(batch: string, jobs: Job[]): BatchSummary {
  const summary: BatchSummary = {
    batch,
    total: jobs.length,
    queued: 0,
    running: 0,
    succeeded: 0,
    withWarnings: 0,
    failed: 0,
    cancelled: 0,
    terminated: 0,
    progress: 0,
    finished: false,
  };
  let done = 0;
  for (const job of jobs) {
    const { status } = job;
    switch (status.state) {
      case "queued":
        summary.queued += 1;
        break;
      case "running":
        summary.running += 1;
        done += status.progress;
        break;
      case "succeeded":
        if (hasWarnings(job)) summary.withWarnings += 1;
        else summary.succeeded += 1;
        summary.terminated += 1;
        done += 1;
        break;
      case "failed":
        summary.failed += 1;
        summary.terminated += 1;
        done += 1;
        break;
      case "cancelled":
        summary.cancelled += 1;
        summary.terminated += 1;
        done += 1;
        break;
    }
  }
  summary.progress = jobs.length === 0 ? 0 : done / jobs.length;
  summary.finished = summary.queued === 0 && summary.running === 0;
  return summary;
}

/** Plain text report of a batch, one block per file. `t` translates keys, `error` a failure. */
export function reportText(
  jobs: Job[],
  translate: (key: string, params?: Record<string, string | number>) => string,
  error: (e: ConversionError) => string,
  fileName: (path: string) => string,
): string {
  const lines: string[] = [];
  for (const job of jobs) {
    const { status } = job;
    lines.push(`${fileName(job.input)}: ${translate(`jobs.${status.state}`)}`);
    if (status.state === "succeeded") {
      for (const path of status.outcome.outputs) lines.push(`  ${translate("jobs.output")}: ${path}`);
      for (const entry of groupWarnings(status.outcome.report.warnings)) {
        lines.push(`  ${warningText(entry, translate)}`);
      }
    }
    if (status.state === "failed") lines.push(`  ${error(status.error)}`);
  }
  return lines.join("\n");
}

/**
 * Keeps an order stable while the list changes: keys in `previous` that are still in `keys`
 * keep their place, and new keys go at the end in the order they come. Returns `previous`
 * itself when nothing changed. The engine lists jobs by id, and a retried job gets a new id,
 * so the list order alone is not stable.
 */
export function stableOrder(previous: readonly string[], keys: readonly string[]): readonly string[] {
  const present = new Set(keys);
  const kept = previous.filter((key) => present.has(key));
  const known = new Set(kept);
  const added: string[] = [];
  for (const key of keys) {
    if (!known.has(key)) {
      known.add(key);
      added.push(key);
    }
  }
  return added.length === 0 && kept.length === previous.length ? previous : [...kept, ...added];
}

/**
 * Ids of the queued jobs that wait for another one: some job that comes before them in
 * `jobs` (the order the engine runs them in) is running or queued.
 */
export function waitingJobs(jobs: Job[]): Set<string> {
  const waiting = new Set<string>();
  let busyBefore = false;
  for (const job of jobs) {
    const { state } = job.status;
    if (state === "queued" && busyBefore) waiting.add(job.id);
    if (state === "queued" || state === "running") busyBefore = true;
  }
  return waiting;
}
