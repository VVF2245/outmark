import { useEffect, useRef, useState } from "react";
import { fileInfo, type FileInfo } from "../../shared/ipc";
import { createInfoQueue, type InfoQueue } from "./infoQueue";

/** At most this many `fileInfo` calls at the same time: adding 200 files must not flood the engine. */
const CONCURRENCY = 2;

/**
 * Size and pages of the listed files, by path. A path that is missing is still loading; `null`
 * means the file could not be read. The queue is created while mounted and dropped on unmount,
 * so no answer is applied after that, nor for a file that has been removed.
 */
export function useFileInfo(files: string[]): ReadonlyMap<string, FileInfo | null> {
  const [results, setResults] = useState<ReadonlyMap<string, FileInfo | null>>(new Map());
  const queue = useRef<InfoQueue | null>(null);

  // Declared first so it runs before the effect below (also when StrictMode replays them).
  useEffect(() => {
    const created = createInfoQueue({
      concurrency: CONCURRENCY,
      load: fileInfo,
      onResult: (path, info) => setResults((previous) => new Map(previous).set(path, info)),
    });
    queue.current = created;
    return () => {
      created.dispose();
      queue.current = null;
    };
  }, []);

  useEffect(() => {
    queue.current?.sync(files);
    // forget the answers of removed files, so adding one again shows "…" until it is read again
    const wanted = new Set(files);
    setResults((previous) => {
      const kept = [...previous].filter(([path]) => wanted.has(path));
      return kept.length === previous.size ? previous : new Map(kept);
    });
  }, [files]);

  return results;
}
