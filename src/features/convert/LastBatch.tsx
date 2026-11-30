import { summarize, type BatchSummary } from "../../shared/batch";
import { formatTime } from "../../shared/format";
import { currentLanguage, t, tn } from "../../shared/i18n";
import type { Job } from "../../shared/ipc";
import { BatchCounts } from "../../shared/ui/BatchCounts";

/**
 * Text for screen readers. While the batch runs it only has the problems found so far, so it
 * does not change on every progress tick; the full counts come when it finishes.
 */
function announcement(summary: BatchSummary): string {
  const parts: string[] = [];
  if (summary.finished && summary.succeeded > 0) parts.push(tn("batch.ok", summary.succeeded));
  if (summary.withWarnings > 0) parts.push(tn("batch.withWarnings", summary.withWarnings));
  if (summary.failed > 0) parts.push(tn("batch.failed", summary.failed));
  if (summary.cancelled > 0) parts.push(tn("batch.cancelled", summary.cancelled));
  if (parts.length === 0) return "";
  return `${t("convert.lastBatch")}: ${parts.join(", ")}`;
}

/** Band with the last batch started from this tool: what it was, how it goes and a way to the jobs. */
export function LastBatch({ jobs, onOpenJobs }: { jobs: Job[]; onOpenJobs: () => void }) {
  if (jobs.length === 0) return null;
  const summary = summarize(jobs[0].batch, jobs);
  const showCounts =
    summary.finished || summary.failed + summary.withWarnings + summary.cancelled > 0;
  return (
    <div className="conv-batch">
      <div className="conv-batch-info">
        <div className="conv-batch-line">
          <strong>{t("convert.lastBatch")}</strong>
          <span className="muted">
            {tn("batch.files", summary.total)} · {formatTime(jobs[0].createdAt, currentLanguage())}
          </span>
        </div>
        <div className="conv-batch-line">
          {!summary.finished && (
            <>
              <span>
                {t("batch.converting", { done: summary.terminated, total: summary.total })}
              </span>
              <span className="conv-progress" aria-hidden="true">
                <span style={{ width: `${Math.round(summary.progress * 100)}%` }} />
              </span>
            </>
          )}
          {showCounts && (
            <span aria-hidden="true">
              <BatchCounts summary={summary} />
            </span>
          )}
        </div>
      </div>
      <span role="status" className="sr-only">
        {announcement(summary)}
      </span>
      <button type="button" className="btn btn-small" onClick={onOpenJobs}>
        {t("convert.seeJobs")} <span aria-hidden="true">›</span>
      </button>
    </div>
  );
}
