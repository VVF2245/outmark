// Recent batches for the home screen. Pure, so `npm test` covers it.
import type { Job } from "./ipc/bindings/Job.ts";
import { groupByBatch } from "./batch.ts";

export interface RecentBatch {
  batch: string;
  toolId: string;
  jobs: Job[];
}

/**
 * The newest `limit` batches of this session, by the creation time of the batch. The engine lists
 * jobs by id and a retry gets new ids, so list order would push a retried batch to the top;
 * `createdAt` is kept on retry. Equal times: the batch listed later is newer.
 */
export function recentBatches(jobs: Job[], limit = 3): RecentBatch[] {
  const groups = [...groupByBatch(jobs)].map(([batch, group], index) => ({
    batch,
    group,
    index,
    createdAt: Math.min(...group.map((j) => j.createdAt)),
  }));
  return groups
    .sort((a, b) => b.createdAt - a.createdAt || b.index - a.index)
    .slice(0, limit)
    .map(({ batch, group }) => ({ batch, toolId: group[0].toolId, jobs: group }));
}
