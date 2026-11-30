import { useId } from "react";
import { isInfo } from "../../shared/batch";
import { baseName } from "../../shared/files";
import { errorMessage } from "../../shared/errors";
import { t } from "../../shared/i18n";
import type { Job } from "../../shared/ipc";
import { progressPercent } from "../../shared/jobs";
import { ErrorIcon, WarningIcon } from "../../shared/ui/icons";
import { InfoIcon } from "./InfoIcon";
import { isFailure, noticeText, type Notice } from "./notices";

interface Props {
  job: Job;
  /** A job that is running or queued comes before this queued one. */
  waiting: boolean;
  notice: Notice | undefined;
  onCancel: (job: Job, button: HTMLElement) => void;
  onRetry: (job: Job, button: HTMLElement) => void;
  onReveal: (job: Job, path: string) => void;
}

function dotClass(job: Job, warnings: boolean): string {
  switch (job.status.state) {
    case "running":
      return "dot-run";
    case "succeeded":
      return warnings ? "dot-warn" : "dot-ok";
    case "failed":
      return "dot-err";
    default:
      return "dot-off";
  }
}

/** One file: a row with its state and actions, and under it everything the report says. */
export function JobRow({ job, waiting, notice, onCancel, onRetry, onReveal }: Props) {
  const { status } = job;
  const id = useId();
  const nameId = `${id}-name`;
  const warnings = status.state === "succeeded" && status.outcome.report.warnings.some((w) => !isInfo(w.code));
  const outputs = status.state === "succeeded" ? status.outcome.outputs : [];
  const inline = outputs.length === 1 ? outputs[0] : undefined;
  const cancellable = status.state === "queued" || status.state === "running";
  const retryable = status.state === "failed" || status.state === "cancelled";
  const stateKey = warnings ? "jobs.withWarnings" : `jobs.${status.state}`;
  const percent = status.state === "running" ? progressPercent(status.progress) : 0;

  return (
    <li className="job-row" data-job-id={job.id} data-batch={job.batch} data-input={job.input}>
      <span className={`dot ${dotClass(job, warnings)}`} aria-hidden="true" />

      <div className="job-main">
        <span id={nameId} className="job-file" title={job.input}>
          {baseName(job.input)}
        </span>
        {inline !== undefined && (
          <span className="job-path mono" title={inline}>
            <span aria-hidden="true">→ </span>
            {inline}
          </span>
        )}
        {status.state === "queued" && waiting && <span className="job-hint">{t("jobs.waiting")}</span>}
        {status.state === "failed" && <span className="job-hint">{t("jobs.notConverted")}</span>}
      </div>

      <div className="job-status">
        {status.state === "running" ? (
          <>
            <progress className="jobs-bar" max={1} value={status.progress} aria-labelledby={nameId} />
            <span className="sr-only">{t("jobs.running")}</span>
            <span className="job-percent">{t("jobs.progress", { n: percent })}</span>
          </>
        ) : (
          t(stateKey)
        )}
      </div>

      <div className="job-actions">
        {cancellable && (
          <button
            type="button"
            className="btn-quiet"
            aria-describedby={nameId}
            onClick={(e) => onCancel(job, e.currentTarget)}
          >
            {t("jobs.cancel")}
          </button>
        )}
        {retryable && (
          <button
            type="button"
            className="btn-quiet"
            aria-describedby={nameId}
            onClick={(e) => onRetry(job, e.currentTarget)}
          >
            {t("jobs.retry")}
          </button>
        )}
        {inline !== undefined && (
          <button type="button" className="btn-quiet" aria-describedby={nameId} onClick={() => onReveal(job, inline)}>
            {t("jobs.reveal")}
          </button>
        )}
      </div>

      <div className="job-under">
        {(outputs.length > 1 || status.state === "succeeded" || status.state === "failed") && (
          <ul className="job-notes">
            {outputs.length > 1 &&
              outputs.map((path) => (
                <li key={path} className="job-note job-out-line">
                  <span className="job-path mono" title={path}>
                    <span aria-hidden="true">→ </span>
                    {path}
                  </span>
                  <button type="button" className="btn-quiet" aria-describedby={nameId} onClick={() => onReveal(job, path)}>
                    {t("jobs.reveal")}
                  </button>
                </li>
              ))}
            {status.state === "succeeded" &&
              status.outcome.report.warnings.map((w, i) => {
                const info = isInfo(w.code);
                return (
                  <li key={i} className={`job-note ${info ? "job-info" : "job-warn"}`}>
                    {info ? <InfoIcon /> : <WarningIcon size={14} />}
                    <span>{t(`warning.${w.code}`, { detail: w.detail, page: w.page ?? "" })}</span>
                  </li>
                );
              })}
            {status.state === "failed" && (
              <li className="job-note job-error-note">
                <ErrorIcon size={14} />
                <span>{errorMessage(status.error)}</span>
              </li>
            )}
          </ul>
        )}
        {/* Always in the page, so screen readers announce what is put in it. */}
        <div role="status" className={`job-notice ${notice && isFailure(notice) ? "job-notice-err" : ""}`}>
          {notice ? noticeText(notice) : null}
        </div>
      </div>
    </li>
  );
}
