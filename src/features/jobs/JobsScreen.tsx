import { useEffect, useId, useRef, useState } from "react";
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

/** Where the focus goes if the button the user pressed disappears. */
interface FocusRequest {
  batch?: string;
  jobId?: string;
  input?: string;
  /** The button that was pressed. */
  origin: HTMLElement;
  at: number;
}

/** A request older than this is forgotten: what happens later is not the user's action. */
const FOCUS_REQUEST_MS = 30_000;

interface ActOptions {
  replacesList?: boolean;
  focus?: Omit<FocusRequest, "at">;
}

function findTarget(root: HTMLElement, request: FocusRequest): HTMLElement | null {
  const rows = [...root.querySelectorAll<HTMLElement>("li.job-row")].filter(
    (row) => row.dataset.batch === request.batch,
  );
  const row =
    rows.find((r) => request.jobId !== undefined && r.dataset.jobId === request.jobId) ??
    rows.find((r) => request.input !== undefined && r.dataset.input === request.input);
  const inRow = row?.querySelector<HTMLElement>("button");
  if (inRow) return inRow;
  const section = [...root.querySelectorAll<HTMLElement>("section.jobs-batch")].find(
    (s) => s.dataset.batch === request.batch,
  );
  return section?.querySelector<HTMLElement>(".jobs-band button") ?? root.querySelector<HTMLElement>("h1");
}

export function JobsScreen({ jobs, tools, onReplace }: Props) {
  const root = useRef<HTMLDivElement>(null);
  const [notices, setNotices] = useState<Readonly<Record<string, Notice>>>({});
  const focusRequest = useRef<FocusRequest | null>(null);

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

  // After the user's own action removed the button they pressed, the focus would fall to the
  // page. Move it to a sensible place. Never for changes that happen on their own.
  useEffect(() => {
    const request = focusRequest.current;
    if (!request || !root.current) return;
    if (performance.now() - request.at > FOCUS_REQUEST_MS) {
      focusRequest.current = null;
      return;
    }
    const active = document.activeElement;
    const lost = !active || active === document.body;
    if (!lost) {
      // still on the pressed button: wait for the result; anywhere else: the user moved on
      if (active !== request.origin) focusRequest.current = null;
      return;
    }
    focusRequest.current = null;
    findTarget(root.current, request)?.focus();
  }, [jobs]);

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
  const act = (scope: string, action: Promise<unknown>, options: ActOptions = {}) => {
    setNotice(scope, null);
    if (options.focus) focusRequest.current = { ...options.focus, at: performance.now() };
    action
      .then((result) => {
        if (options.replacesList) onReplace(result as Job[]);
      })
      .catch((reason) => setNotice(scope, { kind: "actionFailed", error: toConversionError(reason) }));
  };

  const cancelOne = (job: Job, button: HTMLElement) =>
    act(job.id, cancelJob(job.id), { focus: { batch: job.batch, jobId: job.id, input: job.input, origin: button } });
  const retryOne = (job: Job, button: HTMLElement) =>
    act(job.id, retryJob(job.id), {
      replacesList: true,
      focus: { batch: job.batch, jobId: job.id, input: job.input, origin: button },
    });
  const reveal = (job: Job, path: string) => {
    setNotice(job.id, null);
    // inside a promise chain, so a synchronous throw is caught too
    Promise.resolve()
      .then(() => revealInFolder(path))
      .catch(() => setNotice(job.id, { kind: "revealFailed" }));
  };
  const cancelWholeBatch = (batch: string, button: HTMLElement) =>
    act(batch, cancelBatch(batch), { focus: { batch, origin: button } });
  const copy = (batch: string, group: Job[]) => {
    const text = reportText(group, t, errorMessage, baseName);
    setNotice(batch, null);
    Promise.resolve()
      .then(() => navigator.clipboard.writeText(text))
      .then(() => setNotice(batch, { kind: "copied" }))
      .catch(() => setNotice(batch, { kind: "copyFailed" }));
  };
  const clear = (button: HTMLElement) =>
    act(SCREEN, clearFinished(), { replacesList: true, focus: { origin: button } });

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
            <button type="button" className="btn-quiet" onClick={(e) => clear(e.currentTarget)}>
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
  onCancelJob: (job: Job, button: HTMLElement) => void;
  onRetryJob: (job: Job, button: HTMLElement) => void;
  onReveal: (job: Job, path: string) => void;
  onCancelBatch: (batch: string, button: HTMLElement) => void;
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
              onClick={(e) => onCancelBatch(batch, e.currentTarget)}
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
