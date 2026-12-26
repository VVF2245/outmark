import { useCallback, useEffect, useRef, useState } from "react";
import { errorMessage } from "../../shared/errors";
import { t, type Language } from "../../shared/i18n";
import {
  shellMenuAdd,
  shellMenuRelabel,
  shellMenuRemove,
  shellMenuSetAsked,
  shellMenuStatus,
  toConversionError,
  type ShellMenuStatus,
  type ToolDescriptor,
} from "../../shared/ipc";
import { shellMenuLabels, shouldAsk, shouldRestore } from "../../shared/shellMenu";

export interface ShellMenu {
  /** Null until known, and outside the desktop app (the calls fail). */
  status: ShellMenuStatus | null;
  /** True while an add or a remove runs. */
  busy: boolean;
  /** The first-launch question is on screen. */
  asking: boolean;
  /** Translated message of the last failed change; empty when there is none. Call while rendering. */
  error: () => string | null;
  add: () => Promise<void>;
  remove: () => Promise<void>;
  /** "Not now": remembers the answer and closes the question. */
  dismiss: () => void;
}

/**
 * The right-click menu on Windows: its status, the first-launch question and keeping the
 * entry texts in the language of the window. Call it once in App; the dialog and the settings
 * share what it returns. Pass the language the window shows now.
 */
export function useShellMenu(tools: ToolDescriptor[], language: Language): ShellMenu {
  const [status, setStatus] = useState<ShellMenuStatus | null>(null);
  const [busy, setBusy] = useState(false);
  const [asking, setAsking] = useState(false);
  const [failure, setFailure] = useState<ReturnType<typeof toConversionError> | null>(null);
  // Language the entries were last written in, so a change is written once.
  const written = useRef<Language | null>(null);

  const toolIds = tools.map((tool) => tool.id).join(",");

  useEffect(() => {
    if (toolIds === "") return;
    let cancelled = false;
    shellMenuStatus()
      .then((now) => {
        if (cancelled) return;
        setStatus(now);
        if (shouldAsk(now)) setAsking(true);
      })
      .catch(() => {
        // not Windows or not the desktop app: no menu to offer
      });
    return () => {
      cancelled = true;
    };
  }, [toolIds]);

  // A new version installed over the old one: its uninstaller took the menu away, so it is
  // added again with the texts of the window. Once: a failure leaves "Add" in the settings.
  const restored = useRef(false);
  useEffect(() => {
    if (status === null || !shouldRestore(status) || toolIds === "" || restored.current) return;
    restored.current = true;
    written.current = language;
    shellMenuAdd(shellMenuLabels(toolIds.split(","), t))
      .then(setStatus)
      .catch(() => {
        written.current = null;
      });
  }, [status, toolIds, language]);

  // The entries follow the language of the window. It runs once at every start too, which adds
  // the entries of new tools. It never adds a menu that is not there.
  const installed = status?.installed === true;
  useEffect(() => {
    if (!installed || toolIds === "" || written.current === language) return;
    written.current = language;
    shellMenuRelabel(shellMenuLabels(toolIds.split(","), t))
      .then(setStatus)
      .catch(() => {
        // the old texts stay; the next language change tries again
        written.current = null;
      });
  }, [installed, toolIds, language]);

  const change = useCallback(
    async (run: () => Promise<ShellMenuStatus>, onDone?: () => void) => {
      setBusy(true);
      setFailure(null);
      try {
        setStatus(await run());
        onDone?.();
      } catch (reason) {
        setFailure(toConversionError(reason));
      } finally {
        setBusy(false);
      }
    },
    [],
  );

  const add = useCallback(
    () =>
      change(
        () => {
          written.current = language;
          return shellMenuAdd(shellMenuLabels(toolIds.split(","), t));
        },
        () => setAsking(false),
      ),
    [change, language, toolIds],
  );

  const remove = useCallback(() => change(shellMenuRemove), [change]);

  const dismiss = useCallback(() => {
    setAsking(false);
    setFailure(null);
    shellMenuSetAsked()
      .then(() => setStatus((now) => (now ? { ...now, asked: true } : now)))
      .catch(() => {
        // it may be asked again next time: nothing worth showing
      });
  }, []);

  const error = () => (failure ? errorMessage(failure) : null);

  return { status, busy, asking, error, add, remove, dismiss };
}
