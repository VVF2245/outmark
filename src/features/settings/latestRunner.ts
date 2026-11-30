// Runs an asynchronous action one at a time, always ending with the last value asked for.
// Pure (no React, no Tauri) so `npm test` covers it.

/**
 * Returns a function that calls `run(value)`. While a call is still pending, newer values
 * replace each other, and only the newest one runs next. Errors (also synchronous ones)
 * are ignored: the caller has already applied the value some other way.
 */
export function createLatestRunner<T>(run: (value: T) => Promise<void> | void): (value: T) => void {
  let pending: { value: T } | null = null;
  let running = false;

  async function drain(): Promise<void> {
    running = true;
    try {
      while (pending) {
        const { value } = pending;
        pending = null;
        try {
          await run(value);
        } catch {
          // ignored on purpose
        }
      }
    } finally {
      running = false;
    }
  }

  return (value) => {
    pending = { value };
    if (!running) void drain();
  };
}
