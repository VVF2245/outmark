import { useEffect, useLayoutEffect, useRef, useState, type MouseEvent } from "react";
import {
  onFileDrop,
  pickFiles,
  revealInFolder,
  startJobs,
  toConversionError,
  type ConversionError,
  type FileInfo,
  type Job,
  type ToolDescriptor,
} from "../../shared/ipc";
import { addFiles, destinationGroups, removeFiles, saveInFolder, setValue, startGroups, type Draft } from "../../shared/drafts";
import { errorMessage } from "../../shared/errors";
import { summarize } from "../../shared/batch";
import { baseName, extensionOf, mergeFiles, splitAccepted } from "../../shared/files";
import { formatSize } from "../../shared/format";
import { currentLanguage, t, tn } from "../../shared/i18n";
import { defaultValues, type OptionValues } from "../../shared/options";
import { changedCount, sameSaved } from "../../shared/savedOptions";
import { firstFailed, firstOutput, parentDir, retryableIds, startPhase } from "../../shared/startState";
import type { Incoming } from "../../shared/launch";
import { DocIcon } from "../../shared/ui/DocIcon";
import { CheckIcon, ErrorIcon, RetryIcon, SlidersIcon, XIcon } from "../../shared/ui/icons";
import { ScreenTitle } from "../../shared/ui/ScreenTitle";
import { OutputFolderField } from "../output/OutputFolderField";
import type { OutputFolder } from "../output/useOutputFolder";
import { LastBatch } from "./LastBatch";
import { OptionsForm } from "./OptionsForm";
import { OptionsSummary } from "./OptionsSummary";
import { SheetIcon } from "./SheetIcon";
import { useFileInfo } from "./useFileInfo";
import { useIncomingFiles } from "./useIncomingFiles";
import "./convert.css";

interface Props {
  tool: ToolDescriptor;
  draft: Draft;
  /** The default options saved for this tool (the usual values for what was never saved). */
  saved: OptionValues;
  /** Saves `values` as the tool's default (the usual ones forget it); false when it failed. */
  onSaveDefault: (values: OptionValues) => Promise<boolean>;
  /** Functional update, because answers can arrive late. Stable identity is NOT guaranteed. */
  onDraft: (update: (draft: Draft) => Draft) => void;
  /** Whether the options panel is unfolded. App keeps it, so it survives screen changes. */
  advancedOpen: boolean;
  onToggleAdvanced: () => void;
  output: OutputFolder;
  /** Jobs of the last batch started from this tool; empty when there is none (or it was cleared). */
  lastBatch: Job[];
  onStarted: (jobs: Job[]) => void;
  onOpenJobs: () => void;
  /** Queues again the given failed jobs; rejects if the engine refuses. */
  onRetry: (ids: string[]) => Promise<void>;
  /** Files that came from outside (the command line), waiting to be added like a drop. */
  incoming?: Incoming;
  onIncomingTaken: (id: number) => void;
}

/** Kept as data and translated while rendering, so it follows the language. */
type Failure =
  | { kind: "browseFailed"; error: ConversionError }
  | { kind: "startFailed"; error: ConversionError }
  // one of the two batches started and the other did not: `notStarted` files stay in the list
  | { kind: "startPartly"; notStarted: number; error: ConversionError }
  | { kind: "retryFailed"; error: ConversionError }
  | { kind: "revealFailed" };

/** How long the "files added" feedback stays on screen. */
const ADDED_MS = 1500;

/** Splits "README.md" into the stem and ".md"; names without extension (or dotfiles) have none. */
function splitName(name: string): { stem: string; ext: string } {
  const dot = name.lastIndexOf(".");
  return dot > 0 ? { stem: name.slice(0, dot), ext: name.slice(dot) } : { stem: name, ext: "" };
}

function failureText(failure: Failure): string {
  if (failure.kind === "revealFailed") return t("output.revealFailed");
  if (failure.kind === "startPartly") {
    return `${tn("convert.startPartly", failure.notStarted)}: ${errorMessage(failure.error)}`;
  }
  const key =
    failure.kind === "browseFailed"
      ? "convert.browseFailed"
      : failure.kind === "startFailed"
        ? "convert.startFailed"
        : "convert.retryFailed";
  return `${t(key)}: ${errorMessage(failure.error)}`;
}

interface Rejected {
  extensions: string[];
  names: string[];
}

/** A cell of the table that depends on `fileInfo`: "…" while loading, "—" when unreadable. */
function InfoCell({
  info,
  loaded,
  read,
}: {
  info: FileInfo | null | undefined;
  loaded: boolean;
  read: (info: FileInfo) => string | null;
}) {
  if (!loaded) return <span className="muted">…</span>;
  const text = info ? read(info) : null;
  if (text !== null) return <>{text}</>;
  return (
    <span className="muted" title={t("convert.unknown")}>
      <span aria-hidden="true">—</span>
      <span className="sr-only">{t("convert.unknown")}</span>
    </span>
  );
}

/** Drop files, tweak the options, convert. Works for any tool through its descriptor. */
export function ToolScreen({
  tool,
  draft,
  saved,
  onSaveDefault,
  onDraft,
  advancedOpen,
  onToggleAdvanced,
  output,
  lastBatch,
  onStarted,
  onOpenJobs,
  onRetry,
  incoming,
  onIncomingTaken,
}: Props) {
  const [hovering, setHovering] = useState(false);
  const [rejected, setRejected] = useState<Rejected | null>(null);
  const [failure, setFailure] = useState<Failure | null>(null);
  const [browsing, setBrowsing] = useState(false);
  const [starting, setStarting] = useState(false);
  const [retrying, setRetrying] = useState(false);
  // feedback of the last add that put files in the list; cleared by a timer
  const [added, setAdded] = useState<{ count: number; ignored: number } | null>(null);
  const [fresh, setFresh] = useState<ReadonlySet<string>>(new Set());
  const addedTimer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);

  const { files, values } = draft;
  const besideOriginal = new Set(draft.beside);
  const infos = useFileInfo(files);
  const showPages = tool.inputs.includes("pdf");

  // Result of the last save, tied to the values it was for: any later change drops the message.
  const [saveResult, setSaveResult] = useState<{ values: OptionValues; ok: boolean } | null>(null);
  const hasOptions = tool.options.length > 0;
  const showOptions = hasOptions && advancedOpen;
  const changes = changedCount(tool.options, values);

  // Async answers and the drop handler (subscribed once) must see the current props.
  const latest = useRef({ tool, draft, onDraft, output, onStarted });
  latest.current = { tool, draft, onDraft, output, onStarted };

  const mounted = useRef(false);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
      clearTimeout(addedTimer.current);
    };
  }, []);

  // The list as of the last add, updated at once: two adds can happen before a render.
  const knownFiles = useRef(files);
  useEffect(() => {
    knownFiles.current = files;
  }, [files]);

  const root = useRef<HTMLDivElement>(null);
  const statusBlock = useRef<HTMLDivElement>(null);
  const browseButton = useRef<HTMLButtonElement>(null);
  const table = useRef<HTMLTableElement>(null);
  // index of the row to give the focus to once a removal has been rendered
  const focusAfterRemoval = useRef<number | "browse" | null>(null);

  /** Adds files from a drop, the file dialog or the right-click menu: same filter, same list,
   * same notice. Those from the menu (`beside`) are saved next to their originals. */
  function addPaths(paths: string[], beside = false) {
    const accepted = latest.current.tool.inputs;
    const { ok, rejected: refused } = splitAccepted(paths, accepted);
    const before = knownFiles.current;
    const next = mergeFiles(before, ok);
    const newOnes = next.slice(before.length);
    knownFiles.current = next;
    // a file already in the list that now comes from the menu changes destination: it is
    // highlighted like a new one, so the change does not go unnoticed
    const shown = latest.current.draft;
    const marked = beside ? addFiles(shown, ok, true).beside.slice(shown.beside.length) : [];
    latest.current.onDraft((current) => addFiles(current, ok, beside));
    if (newOnes.length > 0) setAdded({ count: newOnes.length, ignored: refused.length });
    if (newOnes.length > 0 || marked.length > 0) {
      setFresh(new Set([...newOnes, ...marked]));
      clearTimeout(addedTimer.current);
      addedTimer.current = setTimeout(() => {
        setAdded(null);
        setFresh(new Set());
      }, ADDED_MS);
    }
    setRejected(refused.length > 0 ? { extensions: accepted, names: refused.map(baseName) } : null);
  }
  const addPathsRef = useRef(addPaths);
  addPathsRef.current = addPaths;
  useIncomingFiles(incoming, onIncomingTaken, (paths) => addPaths(paths, true));

  const browsingRef = useRef(false);
  async function browse() {
    // one dialog at a time: a second click before the window shows would open another
    if (browsingRef.current) return;
    browsingRef.current = true;
    setBrowsing(true);
    setFailure(null);
    try {
      const paths = await pickFiles(tool.inputs, t("convert.fileTypes"));
      if (paths.length > 0) addPaths(paths); // an empty list means the user cancelled
    } catch (reason) {
      if (mounted.current) setFailure({ kind: "browseFailed", error: toConversionError(reason) });
    } finally {
      browsingRef.current = false;
      if (mounted.current) setBrowsing(false);
    }
  }

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let cancelled = false;
    onFileDrop((paths) => addPathsRef.current(paths), setHovering)
      .then((fn) => {
        if (cancelled) fn();
        else unlisten = fn;
      })
      .catch(() => {
        // no window events (outside the desktop app): the file dialog still works
      });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);

  // After a removal the focus goes to the next remove button, or to the browse button.
  useLayoutEffect(() => {
    const target = focusAfterRemoval.current;
    if (target === null) return;
    focusAfterRemoval.current = null;
    const buttons = table.current?.querySelectorAll<HTMLButtonElement>("button.conv-remove");
    const next = target === "browse" || !buttons?.length ? null : buttons[Math.min(target, buttons.length - 1)];
    (next ?? browseButton.current)?.focus();
  }, [files]);

  function removeOne(path: string, index: number, event: MouseEvent<HTMLButtonElement>) {
    if (document.activeElement === event.currentTarget) focusAfterRemoval.current = index;
    onDraft((current) => removeFiles(current, [path]));
  }

  function removeAll() {
    focusAfterRemoval.current = "browse";
    const all = latest.current.draft.files;
    onDraft((current) => removeFiles(current, all));
  }

  // A double click must never start two batches: the ref answers at once, the state is for the UI.
  const startingRef = useRef(false);
  async function convert() {
    const { tool: current, draft: now, output: folder } = latest.current;
    if (startingRef.current || now.files.length === 0 || !folder.ready) return;
    startingRef.current = true;
    setStarting(true);
    setFailure(null);
    // files from the right-click menu go next to their originals (`outputDir: null`), the
    // others to the chosen folder: one batch each
    let started: Awaited<ReturnType<typeof startGroups<Job>>>;
    try {
      started = await startGroups(destinationGroups(now, now.files, folder.dir), (group) =>
        startJobs({ toolId: current.id, ...group, options: now.values }),
      );
    } finally {
      startingRef.current = false;
      if (mounted.current) setStarting(false);
    }
    const { jobs, sent, error } = started;
    if (error !== undefined && mounted.current) {
      const reason = toConversionError(error);
      setFailure(
        sent.length === 0
          ? { kind: "startFailed", error: reason }
          : { kind: "startPartly", notStarted: now.files.length - sent.length, error: reason },
      );
    }
    if (sent.length === 0) return; // the files stay in the list
    latest.current.onStarted(jobs);
    // only the files that were sent: others may have been added while it was starting, and
    // those of a group that failed to start stay
    latest.current.onDraft((d) => removeFiles(d, sent));
  }

  // Same idea as `startingRef`: a second click must not queue the jobs twice.
  const retryingRef = useRef(false);
  async function retry() {
    if (retryingRef.current) return;
    retryingRef.current = true;
    setRetrying(true);
    setFailure(null);
    const hadFocus = statusBlock.current?.contains(document.activeElement) ?? false;
    try {
      await onRetry(retryableIds(lastBatch));
      if (hadFocus) {
        // the error block goes away once the jobs run again: keep the focus on the screen
        requestAnimationFrame(() => {
          const active = document.activeElement;
          if (mounted.current && (!active || active === document.body || !document.body.contains(active))) {
            root.current?.querySelector<HTMLElement>("h1")?.focus();
          }
        });
      }
    } catch (reason) {
      if (mounted.current) setFailure({ kind: "retryFailed", error: toConversionError(reason) });
    } finally {
      retryingRef.current = false;
      if (mounted.current) setRetrying(false);
    }
  }

  function reveal() {
    const path = firstOutput(lastBatch);
    if (path === null) return;
    setFailure(null);
    // inside a promise chain, so a synchronous throw is caught too
    Promise.resolve()
      .then(() => revealInFolder(path))
      .catch(() => {
        if (mounted.current) setFailure({ kind: "revealFailed" });
      });
  }

  async function saveDefault() {
    const ok = await onSaveDefault(values);
    if (mounted.current) setSaveResult({ values, ok });
  }

  /** The usual values, page range included, and the saved default is forgotten at once. */
  async function resetUsual() {
    const usual = defaultValues(tool.options);
    onDraft((current) => ({ ...current, values: usual }));
    // saving the usual values removes what was saved
    const ok = await onSaveDefault(usual);
    if (mounted.current) setSaveResult(ok ? null : { values: usual, ok });
  }

  /** In a narrow window the panel opens below the file list: bring it into view. */
  function toggleAdvanced() {
    onToggleAdvanced();
    if (advancedOpen) return;
    // after the render that unfolds it; "nearest" does nothing when it is already in view
    requestAnimationFrame(() => document.getElementById("conv-options")?.scrollIntoView({ block: "nearest" }));
  }

  const extensions = tool.inputs.map((e) => `.${e}`).join(", ");

  const batch = lastBatch.length > 0 ? summarize(lastBatch[0].batch, lastBatch) : null;
  const phase = startPhase(files.length, starting, batch);
  const canStart = files.length > 0 && output.ready && !starting;
  const savedPath = firstOutput(lastBatch);
  const savedDir = savedPath === null ? null : parentDir(savedPath);

  // Drop zone: dragging wins over the "added" feedback, which wins over the resting look.
  const dropMode = hovering ? "active" : added ? "added" : files.length === 0 ? "empty" : "compact";
  // The size follows the list only: dragging over an empty list keeps the large zone, so
  // nothing jumps under the pointer.
  const dropSize = files.length === 0 ? "conv-drop-large" : "conv-drop-small";
  let dropHint: string;
  let dropSub: string | null = null;
  if (dropMode === "active") {
    dropHint = t("convert.dropRelease");
    dropSub = t("convert.dropAccepts", { extensions });
  } else if (dropMode === "added" && added) {
    dropHint = tn("convert.added", added.count);
    dropSub = added.ignored > 0 ? tn("convert.addedIgnored", added.ignored) : null;
  } else if (dropMode === "empty") {
    dropHint = t("convert.dropHint", { extensions });
  } else {
    dropHint = t("convert.dropMore", { extensions });
    dropSub = t("convert.dropMoreHint");
  }

  return (
    <div ref={root} className={showOptions ? "conv" : "conv conv-single"}>
      <div className="conv-main">
        <div className="conv-scroll">
          <ScreenTitle title={t(tool.name)} subtitle={t(tool.description)}>
            {hasOptions && (
              <div className="conv-title-extra">
                <OptionsSummary specs={tool.options} values={values} />
                <button
                  type="button"
                  className="btn conv-advanced"
                  aria-expanded={advancedOpen}
                  aria-controls="conv-options"
                  onClick={toggleAdvanced}
                >
                  <SlidersIcon size={14} />
                  {changes > 0 ? tn("convert.advanced.changed", changes) : t("convert.advanced")}
                </button>
              </div>
            )}
          </ScreenTitle>
          <LastBatch jobs={lastBatch} onOpenJobs={onOpenJobs} />

          <div className="conv-body">
            <div className={`conv-drop ${dropSize} conv-drop-${dropMode}`}>
              <SheetIcon className="conv-drop-icon" />
              {/* while the "added" text shows, the status region below says it: no duplicate */}
              <div className="conv-drop-text" aria-hidden={dropMode === "added" ? true : undefined}>
                <p className="conv-drop-hint">{dropHint}</p>
                {dropSub && <p className="conv-drop-sub">{dropSub}</p>}
              </div>
              {dropMode === "empty" && <span className="conv-drop-or muted">{t("convert.or")}</span>}
              <button
                type="button"
                ref={browseButton}
                className="btn conv-browse"
                onClick={browse}
                disabled={browsing}
              >
                {t("convert.browse")}
              </button>
            </div>

            <div className="conv-list-head">
              <h2 className="conv-list-title">
                {t("convert.files")} <span className="count">{files.length}</span>
              </h2>
              {files.length > 0 && (
                <button type="button" className="btn-quiet" onClick={removeAll}>
                  <XIcon size={14} />
                  {t("convert.removeAll")}
                </button>
              )}
            </div>

            {files.length === 0 ? (
              <p className="muted conv-empty">{t("convert.noFiles")}</p>
            ) : (
              <table className="conv-table" ref={table}>
                <colgroup>
                  <col />
                  {showPages && <col className="conv-col-num" />}
                  <col className="conv-col-num" />
                  <col className="conv-col-remove" />
                </colgroup>
                <thead>
                  <tr>
                    <th scope="col">{t("convert.name")}</th>
                    {showPages && (
                      <th scope="col" className="conv-num">
                        {t("convert.pages")}
                      </th>
                    )}
                    <th scope="col" className="conv-num">
                      {t("convert.size")}
                    </th>
                    <th scope="col">
                      <span className="sr-only">{t("convert.remove")}</span>
                    </th>
                  </tr>
                </thead>
                <tbody>
                  {files.map((path, index) => {
                    const loaded = infos.has(path);
                    const info = infos.get(path);
                    const { stem, ext } = splitName(baseName(path));
                    return (
                      <tr key={path} className={fresh.has(path) ? "conv-row-new" : undefined}>
                        <td>
                          <span className="conv-name" title={path}>
                            <DocIcon size={18} className="conv-file-icon" />
                            <span className="conv-name-stem">{stem}</span>
                            {ext && <span className="conv-name-ext mono">{ext}</span>}
                          </span>
                          {besideOriginal.has(path) && (
                            <span className="conv-beside">
                              {t("convert.besideOriginal")}
                              {" · "}
                              <button
                                type="button"
                                className="conv-beside-undo"
                                aria-label={t("convert.saveInFolderFile", { name: baseName(path) })}
                                onClick={(event) => {
                                  // the link goes away: the focus stays in its row
                                  event.currentTarget.closest("tr")?.querySelector<HTMLButtonElement>("button.conv-remove")?.focus();
                                  onDraft((current) => saveInFolder(current, path));
                                }}
                              >
                                {t("convert.saveInFolder")}
                              </button>
                            </span>
                          )}
                        </td>
                        {showPages && (
                          <td className="conv-num mono">
                            {extensionOf(path) === "pdf" ? (
                              <InfoCell
                                info={info}
                                loaded={loaded}
                                read={(i) => (i.pages === null ? null : String(i.pages))}
                              />
                            ) : (
                              <span className="muted" aria-hidden="true">
                                —
                              </span>
                            )}
                          </td>
                        )}
                        <td className="conv-num mono">
                          <InfoCell
                            info={info}
                            loaded={loaded}
                            read={(i) => (i.size === null ? null : formatSize(i.size, currentLanguage()))}
                          />
                        </td>
                        <td className="conv-cell-remove">
                          <button
                            type="button"
                            className="conv-remove"
                            aria-label={t("convert.removeFile", { name: baseName(path) })}
                            onClick={(event) => removeOne(path, index, event)}
                          >
                            <XIcon size={14} />
                          </button>
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            )}

            <div role="status">
              {added && (
                <p className="sr-only">
                  {[tn("convert.added", added.count), added.ignored > 0 ? tn("convert.addedIgnored", added.ignored) : ""]
                    .filter(Boolean)
                    .join(". ")}
                </p>
              )}
              {rejected && (
                <p className="conv-notice">
                  {t("convert.rejected", {
                    extensions: rejected.extensions.map((e) => `.${e}`).join(", "),
                    names: rejected.names.join(", "),
                  })}
                </p>
              )}
            </div>
            <div role="alert">
              {failure && <p className="conv-notice conv-notice-error">{failureText(failure)}</p>}
            </div>
          </div>
        </div>

        <div className="conv-bar">
          <div className="conv-bar-output" role="group" aria-labelledby="conv-save-in">
            <span id="conv-save-in" className="conv-bar-label">
              {t("output.saveIn")}
            </span>
            <OutputFolderField folder={output} />
          </div>
          <div className="conv-bar-action">
            {phase === "done" && batch && (
              <div className="conv-status" ref={statusBlock}>
                {savedDir && (
                  <span className="conv-status-text muted">
                    <span className="conv-status-label">{t("convert.savedInLabel")}</span>
                    <span className="conv-status-path mono" title={savedDir}>
                      {savedDir}
                    </span>
                  </span>
                )}
                {savedPath !== null && (
                  <button type="button" className="btn-quiet" onClick={reveal}>
                    {t("convert.reveal")}
                  </button>
                )}
                {batch.withWarnings > 0 && (
                  <>
                    <span className="conv-status-text muted">· {tn("batch.withWarnings", batch.withWarnings)}</span>
                    <button type="button" className="btn-quiet" onClick={onOpenJobs}>
                      {t("convert.seeJobs")}
                    </button>
                  </>
                )}
              </div>
            )}
            {phase === "error" && batch && (
              <div className="conv-status conv-status-error" ref={statusBlock}>
                <span className="conv-status-text">
                  {batch.failed === 1
                    ? (() => {
                        const failed = firstFailed(lastBatch);
                        return failed
                          ? `${baseName(failed.input)}: ${errorMessage(failed.error)}`
                          : tn("convert.notConverted", 1);
                      })()
                    : tn("convert.notConverted", batch.failed)}
                </span>
                <button type="button" className="btn-quiet" onClick={retry} disabled={retrying}>
                  {retrying ? <span className="spinner" aria-hidden="true" /> : <RetryIcon size={14} />}
                  {retrying ? t("convert.retrying") : t("convert.retry")}
                </button>
                <button type="button" className="btn-quiet" onClick={onOpenJobs}>
                  {t("convert.seeJobs")}
                </button>
              </div>
            )}
            <button
              type="button"
              className={`btn btn-primary conv-start conv-start-${phase}`}
              disabled={!(phase === "ready" || phase === "idle") || !canStart}
              aria-busy={phase === "starting" || phase === "processing" ? true : undefined}
              onClick={convert}
            >
              {phase === "starting" && (
                <>
                  <span className="spinner" aria-hidden="true" />
                  {t("convert.starting")}
                </>
              )}
              {phase === "processing" && batch && (
                <>
                  <span className="spinner" aria-hidden="true" />
                  {t("batch.converting", { done: batch.terminated, total: batch.total })}…
                  <span className="conv-start-bar" aria-hidden="true">
                    <span style={{ width: `${Math.round(batch.progress * 100)}%` }} />
                  </span>
                </>
              )}
              {phase === "done" && batch && (
                <>
                  <CheckIcon size={16} />
                  {tn("convert.done", batch.succeeded + batch.withWarnings)}
                </>
              )}
              {phase === "error" && batch && (
                <>
                  <ErrorIcon size={16} />
                  {tn("batch.failed", batch.failed)}
                </>
              )}
              {(phase === "ready" || phase === "idle") &&
                (files.length === 0 ? t("convert.start") : tn("convert.start", files.length))}
            </button>
          </div>
        </div>
      </div>

      <OptionsForm
        specs={tool.options}
        values={values}
        onChange={(key, value) => onDraft((current) => setValue(current, key, value))}
        hidden={!advancedOpen}
        canSave={!sameSaved(tool.options, values, saved)}
        // also when only what is saved differs from the usual values
        canReset={changes > 0 || !sameSaved(tool.options, saved, defaultValues(tool.options))}
        saveResult={saveResult?.values === values ? (saveResult.ok ? "saved" : "failed") : null}
        onSave={saveDefault}
        onReset={resetUsual}
      />
    </div>
  );
}
