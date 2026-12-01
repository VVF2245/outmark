import type { BatchSummary } from "../batch";
import { tn } from "../i18n";

/** Results of a batch: "● 2 OK ● 1 with warnings ● 1 failed". Zero counts are left out. */
export function BatchCounts({ summary }: { summary: BatchSummary }) {
  const counts = [
    { kind: "ok", key: "batch.ok", n: summary.succeeded },
    { kind: "warn", key: "batch.withWarnings", n: summary.withWarnings },
    { kind: "err", key: "batch.failed", n: summary.failed },
    { kind: "off", key: "batch.cancelled", n: summary.cancelled },
  ].filter(({ n }) => n > 0);

  return (
    <span className="counts">
      {counts.map(({ kind, key, n }) => (
        <span key={kind} className="counts-item">
          <span className={`dot dot-${kind}`} aria-hidden="true" /> {tn(key, n)}
        </span>
      ))}
    </span>
  );
}
