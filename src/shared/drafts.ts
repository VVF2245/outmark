// What the user has prepared in a tool screen and has not converted yet. App keeps one per
// tool, so leaving the screen and coming back loses nothing. Pure functions, covered by
// drafts.test.ts.
import type { OptionValue } from "./ipc/bindings/OptionValue";
import type { ToolDescriptor } from "./ipc/bindings/ToolDescriptor";
import { mergeFiles, pathKey } from "./files.ts";
import { defaultValues, type OptionValues } from "./options.ts";

export interface Draft {
  files: string[];
  values: OptionValues;
  /** The files that came from the right-click menu ("Open in OutMark"): their results go next
   * to the original, like the menu's own conversions. The others go to the chosen folder. */
  beside: string[];
}

/** An empty draft. `values` are the options it starts with, such as the ones the user saved;
 * without them, the tool's usual values. */
export function newDraft(
  tool: Pick<ToolDescriptor, "options">,
  values: OptionValues = defaultValues(tool.options),
): Draft {
  return { files: [], values, beside: [] };
}

/** Adds files that are not in the draft yet (see `mergeFiles`). With `beside`, they are also
 * marked to be saved next to the original, even a file that was already in the list: a file
 * that came both ways counts as one from the menu. */
export function addFiles(draft: Draft, paths: string[], beside = false): Draft {
  const files = mergeFiles(draft.files, paths);
  let marked = draft.beside;
  if (beside) {
    const wanted = new Set(paths.map(pathKey));
    const already = new Set(draft.beside.map(pathKey));
    const added = files.filter((path) => wanted.has(pathKey(path)) && !already.has(pathKey(path)));
    if (added.length > 0) marked = [...draft.beside, ...added];
  }
  if (files.length === draft.files.length && marked === draft.beside) return draft;
  return { ...draft, files, beside: marked };
}

/** Removes exactly these paths; files added since stay. */
export function removeFiles(draft: Draft, paths: string[]): Draft {
  if (paths.length === 0) return draft;
  const gone = new Set(paths);
  const files = draft.files.filter((path) => !gone.has(path));
  if (files.length === draft.files.length) return draft;
  return { ...draft, files, beside: draft.beside.filter((path) => !gone.has(path)) };
}

/** Sends this file to the chosen folder after all, like one added from the window. */
export function saveInFolder(draft: Draft, path: string): Draft {
  const beside = draft.beside.filter((marked) => marked !== path);
  return beside.length === draft.beside.length ? draft : { ...draft, beside };
}

/** The files of `paths` to save next to the original, and the ones for the chosen folder, each
 * in the order of `paths`. */
export function splitByDestination(draft: Draft, paths: string[]): { beside: string[]; chosen: string[] } {
  const marked = new Set(draft.beside);
  return {
    beside: paths.filter((path) => marked.has(path)),
    chosen: paths.filter((path) => !marked.has(path)),
  };
}

export function setValue(draft: Draft, key: string, value: OptionValue): Draft {
  return draft.values[key] === value ? draft : { ...draft, values: { ...draft.values, [key]: value } };
}

/** One request to start: these files, saved in this folder (`null`: next to the original). */
export interface Group {
  inputs: string[];
  outputDir: string | null;
}

/** What `startGroups` managed to start; `error` is why it stopped, if it did. */
export interface Started<J> {
  jobs: J[];
  sent: string[];
  error: unknown;
}

/**
 * The groups of `splitByDestination` as the requests to start, in this order: the files from
 * the menu first, so in the Jobs screen they may come before files listed above them.
 */
export function destinationGroups(draft: Draft, paths: string[], folder: string | null): Group[] {
  const { beside, chosen } = splitByDestination(draft, paths);
  return [
    { inputs: beside, outputDir: null },
    { inputs: chosen, outputDir: folder },
  ].filter((group) => group.inputs.length > 0);
}

/** Starts each group in turn and stops at the first one that fails: the ones before it are
 * already running, so they are returned with the error. */
export async function startGroups<J>(
  groups: Group[],
  start: (group: Group) => Promise<J[]>,
): Promise<Started<J>> {
  const started: Started<J> = { jobs: [], sent: [], error: undefined };
  for (const group of groups) {
    try {
      started.jobs.push(...(await start(group)));
    } catch (reason) {
      started.error = reason ?? new Error("start failed");
      break;
    }
    started.sent.push(...group.inputs);
  }
  return started;
}
