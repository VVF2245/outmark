import { useEffect, useLayoutEffect, useRef, useState, type MouseEvent } from "react";
import {
  onFileDrop,
  pickFiles,
  startJobs,
  toConversionError,
  type ConversionError,
  type FileInfo,
  type Job,
  type ToolDescriptor,
} from "../../shared/ipc";
import { addFiles, removeFiles, setValue, type Draft } from "../../shared/drafts";
import { errorMessage } from "../../shared/errors";
import { baseName, extensionOf, splitAccepted } from "../../shared/files";
import { formatSize } from "../../shared/format";
import { currentLanguage, t, tn } from "../../shared/i18n";
import { defaultValues, type OptionValues } from "../../shared/options";
import { changedCount, sameSaved } from "../../shared/savedOptions";
import type { Incoming } from "../../shared/launch";
import { FileIcon, XIcon } from "../../shared/ui/icons";
import { ScreenTitle } from "../../shared/ui/ScreenTitle";
import { OutputFolderField } from "../output/OutputFolderField";
import type { OutputFolder } from "../output/useOutputFolder";
import { LastBatch } from "./LastBatch";
import { OptionsForm } from "./OptionsForm";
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
  /** Files that came from outside (the command line), waiting to be added like a drop. */
  incoming?: Incoming;
  onIncomingTaken: (id: number) => void;
}

/** Kept as data and translated while rendering, so it follows the language. */
type Failure =
  | { kind: "browseFailed"; error: ConversionError }
  | { kind: "startFailed"; error: ConversionError };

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
  incoming,
  onIncomingTaken,
}: Props) {
  const [hovering, setHovering] = useState(false);
  const [rejected, setRejected] = useState<Rejected | null>(null);
  const [failure, setFailure] = useState<Failure | null>(null);
  const [browsing, setBrowsing] = useState(false);
  const [starting, setStarting] = useState(false);

  const { files, values } = draft;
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
    };
  }, []);

  const browseButton = useRef<HTMLButtonElement>(null);
  const table = useRef<HTMLTableElement>(null);
  // index of the row to give the focus to once a removal has been rendered
  const focusAfterRemoval = useRef<number | "browse" | null>(null);

  /** Adds files from a drop or from the file dialog: same filter, same list, same notice. */
  function addPaths(paths: string[]) {
    const accepted = latest.current.tool.inputs;
    const { ok, rejected: refused } = splitAccepted(paths, accepted);
    latest.current.onDraft((current) => addFiles(current, ok));
    setRejected(refused.length > 0 ? { extensions: accepted, names: refused.map(baseName) } : null);
  }
  const addPathsRef = useRef(addPaths);
  addPathsRef.current = addPaths;
  useIncomingFiles(incoming, onIncomingTaken, addPaths);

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
    const sent = now.files;
    let jobs: Job[] | null = null;
    try {
      jobs = await startJobs({
        toolId: current.id,
        inputs: sent,
        outputDir: folder.dir,
        options: now.values,
      });
    } catch (reason) {
      if (mounted.current) setFailure({ kind: "startFailed", error: toConversionError(reason) });
    } finally {
      startingRef.current = false;
      if (mounted.current) setStarting(false);
    }
    if (jobs === null) return; // the files stay in the list
    latest.current.onStarted(jobs);
    // only the files that were sent: others may have been added while it was starting
    latest.current.onDraft((d) => removeFiles(d, sent));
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

  return (
    <div className={showOptions ? "conv" : "conv conv-single"}>
      <div className="conv-main">
        <div className="conv-scroll">
          <ScreenTitle title={t(tool.name)} subtitle={t(tool.description)}>
            {hasOptions && (
              <button
                type="button"
                className="btn conv-advanced"
                aria-expanded={advancedOpen}
                aria-controls="conv-options"
                onClick={toggleAdvanced}
              >
                {changes > 0
                  ? tn("convert.advanced.changed", changes)
                  : t("convert.advanced")}
              </button>
            )}
          </ScreenTitle>
          <LastBatch jobs={lastBatch} onOpenJobs={onOpenJobs} />

          <div className="conv-body">
            <div className={hovering ? "conv-drop conv-drop-active" : "conv-drop"}>
              <SheetIcon />
              <p className="conv-drop-hint">
                {hovering ? t("convert.dropActive") : t("convert.dropHint", { extensions })}
              </p>
              <p className="conv-drop-or">
                <span className="muted">{t("convert.or")}</span>{" "}
                <button
                  type="button"
                  ref={browseButton}
                  className="btn btn-small"
                  onClick={browse}
                  disabled={browsing}
                >
                  {t("convert.browse")}
                </button>
              </p>
            </div>

            <div className="conv-list-head">
              <h2 className="conv-list-title">
                {t("convert.files")} <span className="count">{files.length}</span>
              </h2>
              {files.length > 0 && (
                <button type="button" className="btn-quiet" onClick={removeAll}>
                  <XIcon size={12} />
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
                    return (
                      <tr key={path}>
                        <td>
                          <span className="conv-name">
                            <FileIcon className="conv-file-icon" />
                            <span className="conv-name-text" title={path}>
                              {baseName(path)}
                            </span>
                          </span>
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
              {failure && (
                <p className="conv-notice conv-notice-error">
                  {`${t(failure.kind === "browseFailed" ? "convert.browseFailed" : "convert.startFailed")}: ${errorMessage(failure.error)}`}
                </p>
              )}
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
          <button
            type="button"
            className="btn btn-primary conv-start"
            disabled={files.length === 0 || !output.ready || starting}
            onClick={convert}
          >
            {files.length === 0 ? t("convert.start") : tn("convert.start", files.length)}
          </button>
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
