// The options a user saved as default for each tool. Pure functions (the storage is passed in) so
// `npm test` covers them. A saved value is used only while it still fits the tool's descriptor,
// which can change between versions. Options marked `perFile` belong to one file and are never
// saved.
import type { OptionKind } from "./ipc/bindings/OptionKind";
import type { OptionSpec } from "./ipc/bindings/OptionSpec";
import type { OptionValue } from "./ipc/bindings/OptionValue";
import type { ToolDescriptor } from "./ipc/bindings/ToolDescriptor";
import { defaultValues, normalizeNumber, type OptionValues } from "./options.ts";
import type { KeyValueStore } from "./output.ts";

type Tool = Pick<ToolDescriptor, "id" | "options">;

const keyOf = (tool: Tool) => `outmark.options.${tool.id}`;

/** Whether `value`, read from the storage, is one the option can take. */
function fits(kind: OptionKind, value: unknown): value is OptionValue {
  switch (kind.type) {
    case "choice":
      return kind.choices.some((choice) => choice.value === value);
    case "number":
      if (typeof value !== "number" || !Number.isFinite(value)) return false;
      // inside min..max and on the step grid, or the "not set" zero
      return normalizeNumber(value, kind) === value;
    case "bool":
      return typeof value === "boolean";
  }
}

/** The value of an option; one that is not in `values` has its usual value. */
const valueOf = (spec: OptionSpec, values: OptionValues): OptionValue =>
  values[spec.key] ?? spec.kind.default;

/** The saved JSON object; empty when there is none, it cannot be read, or it is not an object. */
function readSaved(store: KeyValueStore | undefined, tool: Tool): Record<string, unknown> {
  try {
    const parsed: unknown = JSON.parse(store?.getItem(keyOf(tool)) ?? "{}");
    if (typeof parsed !== "object" || parsed === null || Array.isArray(parsed)) return {};
    return parsed as Record<string, unknown>;
  } catch {
    return {};
  }
}

/** The usual values of the tool, with the valid saved ones on top. Never throws. */
export function loadSaved(store: KeyValueStore | undefined, tool: Tool): OptionValues {
  const values = defaultValues(tool.options);
  const saved = readSaved(store, tool);
  for (const spec of tool.options) {
    const value = saved[spec.key];
    if (!spec.perFile && fits(spec.kind, value)) values[spec.key] = value;
  }
  return values;
}

/**
 * Remembers `values` as the tool's default, or forgets what was saved when they are the usual
 * ones, so that a later change of a usual value reaches the user. Returns false when the storage
 * cannot do it. Never throws.
 */
export function saveOptions(store: KeyValueStore | undefined, tool: Tool, values: OptionValues): boolean {
  if (store === undefined) return false;
  const specs = tool.options.filter((spec) => !spec.perFile);
  try {
    if (changedCount(specs, values) === 0) {
      store.removeItem(keyOf(tool));
    } else {
      const saved = Object.fromEntries(specs.map((spec) => [spec.key, valueOf(spec, values)]));
      store.setItem(keyOf(tool), JSON.stringify(saved));
    }
    return true;
  } catch {
    return false;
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
