// Helpers around the options a user saved as default for each tool. The saved values live in
// `options.json`, owned by Rust, which validates them against the tool's descriptor (so the
// windowless mode follows the same rule). What is left here is pure and tested by `npm test`:
// counting the changes, comparing what would be saved, and moving the values that older versions
// kept in the browser storage. Options marked `perFile` belong to one file and are never saved.
import type { OptionSpec } from "./ipc/bindings/OptionSpec";
import type { OptionValue } from "./ipc/bindings/OptionValue";
import type { OptionValues } from "./options.ts";
import type { KeyValueStore } from "./output.ts";

/** The value of an option; one that is not in `values` has its usual value. */
const valueOf = (spec: OptionSpec, values: OptionValues): OptionValue =>
  values[spec.key] ?? spec.kind.default;

/** Key under which older versions kept the saved options of a tool in the browser storage. */
const legacyKey = (toolId: string) => `outmark.options.${toolId}`;

/** The values of a stored text that can be sent to Rust; null when it is not a JSON object. */
function legacyValues(text: string | null): OptionValues | null {
  if (text === null) return null;
  try {
    const parsed: unknown = JSON.parse(text);
    if (typeof parsed !== "object" || parsed === null || Array.isArray(parsed)) return null;
    // only plain values: Rust checks that they still fit the tool, but cannot read anything else
    const values: OptionValues = {};
    for (const [key, value] of Object.entries(parsed)) {
      const plain =
        typeof value === "string" ||
        typeof value === "boolean" ||
        (typeof value === "number" && Number.isFinite(value));
      if (plain) values[key] = value;
    }
    return values;
  } catch {
    return null;
  }
}

/**
 * Moves the options that older versions saved in the browser storage into the settings file, then
 * forgets them there. A value that is not a JSON object is only removed. A key is removed after
 * its save succeeded, so a failure keeps it for the next launch. Never throws.
 */
export async function migrateLegacySaved(
  store: KeyValueStore | undefined,
  toolIds: string[],
  save: (toolId: string, values: OptionValues) => Promise<void>,
): Promise<void> {
  if (store === undefined) return;
  for (const toolId of toolIds) {
    try {
      const key = legacyKey(toolId);
      const text = store.getItem(key);
      if (text === null) continue;
      const values = legacyValues(text);
      // nothing usable (or nothing at all) is not worth saving: it would only forget the saved entry
      if (values !== null && Object.keys(values).length > 0) await save(toolId, values);
      store.removeItem(key);
    } catch {
      // kept for the next launch
    }
  }
}

/** How many options differ from their usual value; a page range counts too. */
export function changedCount(specs: OptionSpec[], values: OptionValues): number {
  return specs.filter((spec) => valueOf(spec, values) !== spec.kind.default).length;
}

/** Whether saving `a` or `b` would remember the same: `perFile` options are not compared. */
export function sameSaved(specs: OptionSpec[], a: OptionValues, b: OptionValues): boolean {
  return specs.every((spec) => spec.perFile || valueOf(spec, a) === valueOf(spec, b));
}
