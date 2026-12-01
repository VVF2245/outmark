import type { KeyValueStore } from "./output.ts";

/** The browser storage, or `undefined` when it is not available. */
export function browserStore(): KeyValueStore | undefined {
  try {
    return window.localStorage;
  } catch {
    return undefined;
  }
}
