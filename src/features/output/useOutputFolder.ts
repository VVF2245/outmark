import { useCallback, useEffect, useState } from "react";
import {
  defaultOutputDir,
  folderExists,
  pickFolder,
  toConversionError,
  type ConversionError,
} from "../../shared/ipc";
import { t } from "../../shared/i18n";
import { effectiveOutputDir, loadChosenDir, saveChosenDir } from "../../shared/output";
import { browserStore } from "../../shared/store";

/** The system should answer at once; if not, the window goes on as if it did not know. */
const ASK_TIMEOUT_MS = 3000;

function withTimeout<T>(promise: Promise<T>, fallback: T): Promise<T> {
  return new Promise((resolve) => {
    const timer = setTimeout(() => resolve(fallback), ASK_TIMEOUT_MS);
    promise.then(resolve, () => resolve(fallback)).finally(() => clearTimeout(timer));
  });
}

/** Kept as data and translated while rendering, so it follows the language. */
export type OutputNotice =
  | { kind: "gone"; path: string }
  | { kind: "pickFailed"; error: ConversionError };

export interface OutputFolder {
  /** Folder to send with a conversion; `null` means next to each original. */
  dir: string | null;
  /** False until the system has answered: the folder is not known yet. */
  ready: boolean;
  /** The user picked a folder, so going back to Downloads makes sense. */
  custom: boolean;
  /** The folder dialog is open. */
  picking: boolean;
  notice: OutputNotice | null;
  change: () => Promise<void>;
  useDownloads: () => void;
}

/**
 * The folder results are written to. Downloads unless the user picked another one, which is
 * remembered. Call it once, in App: the tools and the settings share it.
 */
export function useOutputFolder(): OutputFolder {
  const [chosen, setChosen] = useState<string | null>(() => loadChosenDir(browserStore()));
  // `undefined` while asking the system; `null` when it does not know the folder
  const [downloads, setDownloads] = useState<string | null | undefined>(undefined);
  const [notice, setNotice] = useState<OutputNotice | null>(null);
  const [picking, setPicking] = useState(false);

  useEffect(() => {
    let cancelled = false;
    (async () => {
      const found = await withTimeout(defaultOutputDir(), null);
      // a remembered folder may be gone (an unplugged drive): say so and go back to Downloads
      const remembered = loadChosenDir(browserStore());
      const gone = remembered !== null && !(await withTimeout(folderExists(remembered), true));
      if (cancelled) return;
      // unless the user has picked another folder in the meantime
      if (gone && loadChosenDir(browserStore()) === remembered) {
        setChosen(null);
        saveChosenDir(browserStore(), null);
        setNotice({ kind: "gone", path: remembered });
      }
      setDownloads(found);
    })();
    return () => {
      cancelled = true;
    };
  }, []);

  const change = useCallback(async () => {
    setPicking(true);
    try {
      const dir = await pickFolder(t("output.pickTitle"));
      if (dir !== null) {
        setChosen(dir);
        saveChosenDir(browserStore(), dir);
      }
      setNotice(null);
    } catch (reason) {
      setNotice({ kind: "pickFailed", error: toConversionError(reason) });
    } finally {
      setPicking(false);
    }
  }, []);

  const useDownloads = useCallback(() => {
    setChosen(null);
    saveChosenDir(browserStore(), null);
    setNotice(null);
  }, []);

  return {
    dir: effectiveOutputDir(chosen, downloads ?? null),
    ready: downloads !== undefined,
    custom: chosen !== null,
    picking,
    notice,
    change,
    useDownloads,
  };
}
