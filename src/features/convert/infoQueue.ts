// Reads the size and page count of the listed files without flooding the engine: each file is
// asked once, with a few calls in flight at a time. Pure logic (no React, no IPC), covered by
// infoQueue.test.ts.
import type { FileInfo } from "../../shared/ipc/bindings/FileInfo";

export interface InfoQueueOptions {
  load: (path: string) => Promise<FileInfo>;
  /** Called with the file's info, or `null` when it could not be read (rejected promise). */
  onResult: (path: string, info: FileInfo | null) => void;
  /** Calls in flight at the same time. */
  concurrency: number;
}

export interface InfoQueue {
  /**
   * Makes the queue follow `paths`: new ones are queued (once), the ones that are gone are
   * forgotten, so adding a removed file again reads it again.
   */
  sync: (paths: readonly string[]) => void;
  /** Stops for good: nothing more is started and late answers are dropped. */
  dispose: () => void;
}

export function createInfoQueue(options: InfoQueueOptions): InfoQueue {
  // one ticket per request: an answer counts only while its ticket is still the current one
  const known = new Map<string, object>();
  const waiting: { path: string; ticket: object }[] = [];
  let running = 0;
  let disposed = false;

  function pump() {
    while (!disposed && running < options.concurrency && waiting.length > 0) {
      const { path, ticket } = waiting.shift()!;
      if (known.get(path) !== ticket) continue; // removed while it waited
      running += 1;
      let request: Promise<FileInfo>;
      try {
        request = options.load(path);
      } catch (reason) {
        request = Promise.reject(reason);
      }
      request.then(
        (info) => finish(path, ticket, info),
        () => finish(path, ticket, null),
      );
    }
  }

  function finish(path: string, ticket: object, info: FileInfo | null) {
    running -= 1;
    if (!disposed && known.get(path) === ticket) options.onResult(path, info);
    pump();
  }

  return {
    sync(paths) {
      if (disposed) return;
      const wanted = new Set(paths);
      for (const path of [...known.keys()]) if (!wanted.has(path)) known.delete(path);
      for (const path of wanted) {
        if (known.has(path)) continue;
        const ticket = {};
        known.set(path, ticket);
        waiting.push({ path, ticket });
      }
      pump();
    },
    dispose() {
      disposed = true;
      known.clear();
      waiting.length = 0;
    },
  };
}
