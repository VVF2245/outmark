// Option values of a tool: defaults, grouping and number editing. Pure functions, so `npm test`
// covers them. Types come from the generated bindings: importing the IPC module would load Tauri.
import { formatOptionNumber } from "./format.ts";
import type { OptionKind } from "./ipc/bindings/OptionKind";
import type { OptionSpec } from "./ipc/bindings/OptionSpec";
import type { OptionValue } from "./ipc/bindings/OptionValue";

export type OptionValues = Record<string, OptionValue>;

/** The number variant of an option kind. */
export type NumberKind = Extract<OptionKind, { type: "number" }>;

/** Initial values taken from the descriptor's defaults. */
export function defaultValues(specs: OptionSpec[]): OptionValues {
  const values: OptionValues = {};
  for (const spec of specs) values[spec.key] = spec.kind.default;
  return values;
}

/** Consecutive options that are drawn together. `group` is null for an option on its own. */
export interface OptionGroup {
  group: string | null;
  specs: OptionSpec[];
}

/**
 * Joins consecutive options with the same non-null `group` into one entry. An option without
 * group is an entry of its own. The order is kept.
 */
export function groupOptions(specs: OptionSpec[]): OptionGroup[] {
  const groups: OptionGroup[] = [];
  for (const spec of specs) {
    const last = groups[groups.length - 1];
    if (spec.group !== null && last !== undefined && last.group === spec.group) {
      last.specs.push(spec);
    } else {
      groups.push({ group: spec.group, specs: [spec] });
    }
  }
  return groups;
}

/**
 * Reads what the user typed. Accepts a comma as decimal separator. Returns `null` for an empty
 * or invalid text (including "NaN", exponents and "Infinity").
 */
export function parseNumber(text: string): number | null {
  const trimmed = text.trim();
  if (!/^[+-]?(\d+([.,]\d*)?|[.,]\d+)$/.test(trimmed)) return null;
  const value = Number(trimmed.replace(",", "."));
  return Number.isFinite(value) ? value : null;
}

/** Decimal places of a number as written, such as 1 for 0.1. */
function decimalsOf(value: number): number {
  const [mantissa, exponent = "0"] = String(value).toLowerCase().split("e");
  const fraction = mantissa.split(".")[1]?.length ?? 0;
  return Math.max(0, fraction - Number(exponent));
}

/**
 * Puts `value` inside min..max and on the grid of `step` that starts at min. Works with steps
 * such as 0.1 without floating point noise (0.30000000000000004). The value 0 is left alone when
 * the option has a `zeroLabel`: it is the "not set" value, whatever min says.
 */
export function normalizeNumber(value: number, kind: NumberKind): number {
  if (kind.zeroLabel !== null && value === 0) return 0;
  const { min, max, step } = kind;
  let result = Math.min(Math.max(value, min), max);
  if (step > 0) {
    const decimals = Math.max(decimalsOf(step), decimalsOf(min));
    const places = (n: number) => Number(n.toFixed(decimals));
    result = places(min + Math.round((result - min) / step) * step);
    // rounding up may leave the range when max is not on the grid
    while (result > max) result = places(result - step);
    while (result < min) result = places(result + step);
  }
  return result;
}

/**
 * The value an edited text stands for. An empty text is 0 for an option with `zeroLabel`;
 * otherwise, and for an invalid text, `current` stays. The result is always inside the limits.
 */
export function resolveNumber(text: string, kind: NumberKind, current: number): number {
  if (text.trim() === "") return kind.zeroLabel !== null ? 0 : normalizeNumber(current, kind);
  const parsed = parseNumber(text);
  return parsed === null ? normalizeNumber(current, kind) : normalizeNumber(parsed, kind);
}

/** The text a number field shows when it is not being edited: empty for the zero value. Uses the decimal separator of the interface language. */
export function numberText(value: number, kind: NumberKind): string {
  if (kind.zeroLabel !== null && value === 0) return "";
  // same separator as the summary line; `parseNumber` accepts it back
  return formatOptionNumber(Number(value.toFixed(10)));
}
