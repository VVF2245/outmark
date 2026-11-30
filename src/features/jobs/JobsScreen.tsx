import { useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { errorMessage } from "../../shared/errors";
import { baseName } from "../../shared/files";
import { formatTime } from "../../shared/format";
import { currentLanguage, t, tn } from "../../shared/i18n";
import {
  cancelBatch,
  cancelJob,
  clearFinished,
  retryJob,
  revealInFolder,
  toConversionError,
  type Job,
  type ToolDescriptor,
} from "../../shared/ipc";
import { activeCounts } from "../../shared/alerts";
import { groupByBatch, reportText, stableOrder, summarize, waitingJobs, type BatchSummary } from "../../shared/batch";
import { isFinished } from "../../shared/jobs";
import { BatchCounts } from "../../shared/ui/BatchCounts";
import { ScreenTitle } from "../../shared/ui/ScreenTitle";
import { JobRow } from "./JobRow";
import { isFailure, noticeText, type Notice } from "./notices";
import "./jobs.css";

interface Props {
  jobs: Job[];
  /** To show the name of each batch's tool. */
  tools: ToolDescriptor[];
  /** Replaces the whole list: retry and clear answer with the full list. */
  onReplace: (jobs: Job[]) => void;
}

/** Where the notices go: a job id, a batch id, or the whole screen. */
const SCREEN = "screen";

/**
 * The engine lists jobs by id and a retry gives a new id, so the order shown is remembered.
 * It is kept for the whole session and not in the component: leaving the screen and coming
 * back must not move anything. A retry only starts here, so its batch is already known.
 */
const order = { batches: [] as readonly string[], inputs: new Map<string, readonly string[]>() };

/** The button that has the focus and where it is, to find a replacement if it disappears. */
interface FocusedButton {
  button: HTMLElement;
  batch: string | undefined;
  /** File of the row. A retried job has a new id but the same file. */
  input: string | undefined;
}

function focusedButton(root: HTMLElement | null): FocusedButton | null {
  const button = document.activeElement;
  if (!(button instanceof HTMLButtonElement) || !root?.contains(button)) return null;
  return {
    button,
    batch: button.closest<HTMLElement>("section.jobs-batch")?.dataset.batch,
    input: button.closest<HTMLElement>("li.job-row")?.dataset.input,
  };
}

/** Another button of the same row, else one of the batch's band, else the title. */
function replacementFor({ batch, input }: FocusedButton, root: HTMLElement): HTMLElement | null {
  const row = [...root.querySelectorAll<HTMLElement>("li.job-row")].find(
    (r) => input !== undefined && r.dataset.batch === batch && r.dataset.input === input,
  );
  const inRow = row?.querySelector<HTMLElement>("button");
  if (inRow) return inRow;
  const section = [...root.querySelectorAll<HTMLElement>("section.jobs-batch")].find(
    (s) => s.dataset.batch === batch,
  );
  return section?.querySelector<HTMLElement>(".jobs-band button") ?? root.querySelector<HTMLElement>("h1");
}

export function JobsScreen({ jobs, tools, onReplace }: Props) {
  const root = useRef<HTMLDivElement>(null);
  const [notices, setNotices] = useState<Readonly<Record<string, Notice>>>({});

  const groups = groupByBatch(jobs);
  order.batches = stableOrder(order.batches, [...groups.keys()]);
  const ordered = new Map<string, Job[]>();
  for (const [batch, group] of groups) {
    const inputs = stableOrder(order.inputs.get(batch) ?? [], group.map((job) => job.input));
    order.inputs.set(batch, inputs);
    ordered.set(batch, [...group].sort((a, b) => inputs.indexOf(a.input) - inputs.indexOf(b.input)));
  }
  for (const batch of order.inputs.keys()) if (!groups.has(batch)) order.inputs.delete(batch);
  const newestFirst = [...order.batches].reverse();

  const waiting = waitingJobs(jobs);
  const { running, queued } = activeCounts(jobs);
  const anyFinished = jobs.some(isFinished);

  // Notices must not point to jobs or batches that are gone.
  useEffect(() => {
    const valid = new Set<string>([SCREEN, ...jobs.map((job) => job.id), ...jobs.map((job) => job.batch)]);
    setNotices((current) => {
      const stale = Object.keys(current).filter((scope) => !valid.has(scope));
      if (stale.length === 0) return current;
      const next = { ...current };
      for (const scope of stale) delete next[scope];
      return next;
    });
  }, [jobs]);

  // Buttons come and go with the state of the jobs (Cancel is gone when a job ends). If the
  // one with the focus disappears, the focus would fall back to the start of the page: give
  // it to a button nearby. This only replaces a lost focus, it never takes it from elsewhere.
  // It is read while rendering because then the page still has the old buttons.
  const focused = focusedButton(root.current);
  useLayoutEffect(() => {
    if (!focused || !root.current || focused.button.isConnected) return;
    const active = document.activeElement;
    if (!active || active === document.body) replacementFor(focused, root.current)?.focus();
  });

  const setNotice = (scope: string, notice: Notice | null) =>
    setNotices((current) => {
      if (notice === null) {
        if (!(scope in current)) return current;
        const { [scope]: _removed, ...rest } = current;
        return rest;
      }
      return { ...current, [scope]: notice };
    });

  /** Runs an action on the engine. `replacesList` means it answers with the full list. */
  const act = (scope: string, action: Promise<unknown>, replacesList = false) => {
    setNotice(scope, null);
    action
      .then((result) => {
        if (replacesList) onReplace(result as Job[]);
      })
      .catch((reason) => setNotice(scope, { kind: "actionFailed", error: toConversionError(reason) }));
  };

  const cancelOne = (job: Job) => act(job.id, cancelJob(job.id));
  const retryOne = (job: Job) => act(job.id, retryJob(job.id), true);
  const reveal = (job: Job, path: string) => {
    setNotice(job.id, null);
    // inside a promise chain, so a synchronous throw is caught too
    Promise.resolve()
      .then(() => revealInFolder(path))
      .catch(() => setNotice(job.id, { kind: "revealFailed" }));
  };
  const cancelWholeBatch = (batch: string) => act(batch, cancelBatch(batch));
  const copy = (batch: string, group: Job[]) => {
    const text = reportText(group, t, errorMessage, baseName);
    setNotice(batch, null);
    Promise.resolve()
      .then(() => navigator.clipboard.writeText(text))
      .then(() => setNotice(batch, { kind: "copied" }))
      .catch(() => setNotice(batch, { kind: "copyFailed" }));
  };
  const clear = () => act(SCREEN, clearFinished(), true);

  const screenNotice = notices[SCREEN];

  return (
    <div ref={root} className="jobs-screen">
      <ScreenTitle title={t("jobs.title")} subtitle={t("jobs.subtitle")}>
        <div className="jobs-title-extra">
          {/* Polite, and its text only changes with the counts, not with every progress tick. */}
          <span role="status" className="jobs-counts">
            {running > 0 && (
              <span className="jobs-count">
                <span className="dot dot-run" aria-hidden="true" /> {t("jobs.runningCount", { n: running })}
              </span>
            )}
            {queued > 0 && (
              <span className="jobs-count">
                <span className="dot dot-off" aria-hidden="true" /> {t("jobs.queuedCount", { n: queued })}
              </span>
            )}
          </span>
          {anyFinished && (
            <button type="button" className="btn-quiet" onClick={clear}>
              {t("jobs.clearFinished")}
            </button>
          )}
        </div>
      </ScreenTitle>
      <div role="status" className={`jobs-notice ${screenNotice && isFailure(screenNotice) ? "jobs-notice-err" : ""}`}>
        {screenNotice ? noticeText(screenNotice) : null}
      </div>

      {jobs.length === 0 && <p className="jobs-empty">{t("jobs.empty")}</p>}

      {newestFirst.map((batch) => {
        const group = ordered.get(batch) ?? [];
        const tool = tools.find((candidate) => candidate.id === group[0]?.toolId);
        return (
          <Batch
            key={batch}
            batch={batch}
            jobs={group}
            toolName={tool ? t(tool.name) : (group[0]?.toolId ?? "")}
            summary={summarize(batch, group)}
            notices={notices}
            waiting={waiting}
            onCancelJob={cancelOne}
            onRetryJob={retryOne}
            onReveal={reveal}
            onCancelBatch={cancelWholeBatch}
            onCopy={copy}
          />
        );
      })}
    </div>
  );
}

interface BatchProps {
  batch: string;
  jobs: Job[];
  toolName: string;
  summary: BatchSummary;
  notices: Readonly<Record<string, Notice>>;
  waiting: ReadonlySet<string>;
  onCancelJob: (job: Job) => void;
  onRetryJob: (job: Job) => void;
  onReveal: (job: Job, path: string) => void;
  onCancelBatch: (batch: string) => void;
  onCopy: (batch: string, jobs: Job[]) => void;
}

function Batch({
  batch,
  jobs,
  toolName,
  summary,
  notices,
  waiting,
  onCancelJob,
  onRetryJob,
  onReveal,
  onCancelBatch,
  onCopy,
}: BatchProps) {
  const id = useId();
  const headingId = `${id}-title`;
  const metaId = `${id}-meta`;
  const describedBy = `${headingId} ${metaId}`;
  const notice = notices[batch];
  const showCounts = summary.finished || summary.failed > 0 || summary.withWarnings > 0;

  return (
    <section className="jobs-batch" data-batch={batch} aria-labelledby={headingId}>
      <div className="jobs-band">
        <div className="jobs-band-text">
          <h2 id={headingId} className="jobs-batch-name">
            {toolName}
          </h2>
          <span id={metaId} className="jobs-batch-meta">
            {tn("batch.files", summary.total)} · {formatTime(jobs[0]?.createdAt ?? 0, currentLanguage())}
          </span>
        </div>
        <div className="jobs-band-side">
          {!summary.finished && (
            <>
              <span className="jobs-converting">
                {t("batch.converting", { done: summary.terminated, total: summary.total })}
              </span>
              <progress className="jobs-bar" max={1} value={summary.progress} aria-labelledby={headingId} />
            </>
          )}
          {showCounts && <BatchCounts summary={summary} />}
          {!summary.finished && (
            <button
              type="button"
              className="btn-quiet"
              aria-describedby={describedBy}
              onClick={() => onCancelBatch(batch)}
            >
              {t("batch.cancel")}
            </button>
          )}
          {summary.finished && (
            <button type="button" className="btn-quiet" aria-describedby={describedBy} onClick={() => onCopy(batch, jobs)}>
              {t("batch.copy")}
            </button>
          )}
        </div>
      </div>
      <div role="status" className={`jobs-notice ${notice && isFailure(notice) ? "jobs-notice-err" : ""}`}>
        {notice ? noticeText(notice) : null}
      </div>
      <ul className="jobs-list">
        {jobs.map((job) => (
          <JobRow
            key={job.id}
            job={job}
            waiting={waiting.has(job.id)}
            notice={notices[job.id]}
            onCancel={onCancelJob}
            onRetry={onRetryJob}
            onReveal={onReveal}
          />
        ))}
      </ul>
    </section>
  );
}
