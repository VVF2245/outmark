// What the user has prepared in a tool screen and has not converted yet. App keeps one per
// tool, so leaving the screen and coming back loses nothing. Pure functions, covered by
// drafts.test.ts.
import type { OptionValue } from "./ipc/bindings/OptionValue";
import type { ToolDescriptor } from "./ipc/bindings/ToolDescriptor";
import { mergeFiles } from "./files.ts";
import { defaultValues, type OptionValues } from "./options.ts";

export interface Draft {
  files: string[];
  values: OptionValues;
}

/** An empty draft. `values` are the options it starts with, such as the ones the user saved;
 * without them, the tool's usual values. */
export function newDraft(
  tool: Pick<ToolDescriptor, "options">,
  values: OptionValues = defaultValues(tool.options),
): Draft {
  return { files: [], values };
}

/** Adds files that are not in the draft yet (see `mergeFiles`). */
export function addFiles(draft: Draft, paths: string[]): Draft {
  const files = mergeFiles(draft.files, paths);
  return files.length === draft.files.length ? draft : { ...draft, files };
}

/** Removes exactly these paths; files added since stay. */
export function removeFiles(draft: Draft, paths: string[]): Draft {
  if (paths.length === 0) return draft;
  const gone = new Set(paths);
  const files = draft.files.filter((path) => !gone.has(path));
  return files.length === draft.files.length ? draft : { ...draft, files };
}

export function setValue(draft: Draft, key: string, value: OptionValue): Draft {
  return draft.values[key] === value ? draft : { ...draft, values: { ...draft.values, [key]: value } };
}
