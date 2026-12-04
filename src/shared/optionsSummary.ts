// The short line that tells which options a conversion will use ("A4 · Margen 2,2 cm · 11 pt").
// Driven by the descriptors and the dictionary, so it knows nothing about any tool. Pure, covered
// by optionsSummary.test.ts.
import { formatOptionNumber } from "./format.ts";
import { t } from "./i18n/index.ts";
import type { OptionSpec } from "./ipc/bindings/OptionSpec";
import type { OptionValue } from "./ipc/bindings/OptionValue";
import { groupOptions, type OptionValues } from "./options.ts";

/** The translation of `key`, or null when the dictionary has none (`t` returns the key itself). */
export function translateIfKnown(key: string, params: Record<string, string | number> = {}): string | null {
  const text = t(key, params);
  return text === key ? null : text;
}

function sameValue(spec: OptionSpec, values: OptionValues): boolean {
  const value: OptionValue | undefined = values[spec.key];
  return value === undefined || value === spec.kind.default;
}

/**
 * The text of one option, or null when it adds nothing to the line.
 *
 * A number uses `summary.<key>` with `{value}`; without it, the label and the value. A choice uses
 * `summary.<key>.<value>`; without it, the label of the choice, but only when it differs from the
 * default (so a choice is always shown at its default only if the dictionary has a short text for
 * that value). An option that belongs to one file
 * (`perFile`) is shown only when it differs from the default too. A bool shows its label when on.
 */
function describe(spec: OptionSpec, values: OptionValues): string | null {
  const changed = !sameValue(spec, values);
  if (spec.perFile && !changed) return null;
  const { kind } = spec;
  const value = values[spec.key] ?? kind.default;
  if (kind.type === "number") {
    const shown = formatOptionNumber(Number(value));
    if (translateIfKnown(`summary.${spec.key}`) !== null) return t(`summary.${spec.key}`, { value: shown });
    const unit = translateIfKnown(`${spec.label}.unit`);
    return `${t(spec.label)} ${shown}${unit ? ` ${unit}` : ""}`;
  }
  if (kind.type === "choice") {
    const short = translateIfKnown(`summary.${spec.key}.${String(value)}`);
    if (short !== null) return short;
    if (!changed) return null; // the usual value is not worth a place in the line
    const choice = kind.choices.find((c) => c.value === String(value));
    return choice ? t(choice.label) : null;
  }
  return value === true ? t(spec.label) : null;
}

/**
 * The pieces of the line, in the order of the descriptors. The options of a group that are all
 * shown are joined by the template `summary.<group>` with `{first}` and `{second}` when the
 * dictionary has it (the page range); otherwise each one is shown on its own.
 */
export function summarizeOptions(specs: OptionSpec[], values: OptionValues): string[] {
  const parts: string[] = [];
  for (const entry of groupOptions(specs)) {
    if (entry.group !== null && entry.specs.length === 2) {
      const [a, b] = entry.specs.map((spec) => describe(spec, values));
      const template = a !== null && b !== null ? translateIfKnown(`summary.${entry.group}`) : null;
      if (template !== null) {
        const [first, second] = entry.specs.map((spec) =>
          formatOptionNumber(Number(values[spec.key] ?? spec.kind.default)),
        );
        parts.push(t(`summary.${entry.group}`, { first, second }));
        continue;
      }
    }
    for (const spec of entry.specs) {
      const part = describe(spec, values);
      if (part) parts.push(part);
    }
  }
  return parts;
}
