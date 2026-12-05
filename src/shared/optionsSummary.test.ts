import assert from "node:assert/strict";
import { afterEach, test } from "node:test";
import { setLanguage } from "./i18n/index.ts";
import type { OptionSpec } from "./ipc/bindings/OptionSpec.ts";
import { defaultValues } from "./options.ts";
import { summarizeOptions } from "./optionsSummary.ts";

afterEach(() => setLanguage("es"));

function choice(key: string, values: string[], def: string): OptionSpec {
  return {
    key,
    label: `option.${key}`,
    help: null,
    group: null,
    kind: { type: "choice", choices: values.map((v) => ({ value: v, label: `${key}.${v}`, help: null })), default: def },
    perFile: false,
  };
}

function number(key: string, def: number, extra: Partial<OptionSpec> = {}): OptionSpec {
  return {
    key,
    label: `option.${key}`,
    help: null,
    group: null,
    kind: { type: "number", min: 0, max: 100000, default: def, step: 0.1, zeroLabel: null },
    perFile: false,
    ...extra,
  };
}

const page = (key: string): OptionSpec =>
  number(key, 0, { group: "option.pages", perFile: true, kind: { type: "number", min: 0, max: 100000, default: 0, step: 1, zeroLabel: "pages.first" } });

const mdToPdf: OptionSpec[] = [
  choice("paper", ["a4", "letter"], "a4"),
  number("marginCm", 2.2),
  number("fontSizePt", 11),
];

const pdfToMd: OptionSpec[] = [
  choice("mode", ["auto", "notes", "slides"], "auto"),
  choice("images", ["auto", "embedded", "all", "none"], "auto"),
  page("firstPage"),
  page("lastPage"),
  choice("repeatedText", ["margins", "page", "none"], "page"),
];

test("md to pdf defaults give paper, margin and font size", () => {
  assert.deepEqual(summarizeOptions(mdToPdf, defaultValues(mdToPdf)), ["A4", "Margen 2,2 cm", "11 pt"]);
});

test("numbers use the decimal separator of the language", () => {
  setLanguage("en");
  assert.deepEqual(summarizeOptions(mdToPdf, defaultValues(mdToPdf)), ["A4", "Margin 2.2 cm", "11 pt"]);
  setLanguage("es");
  const values = { ...defaultValues(mdToPdf), paper: "letter", fontSizePt: 10.5 };
  assert.deepEqual(summarizeOptions(mdToPdf, values), ["Carta", "Margen 2,2 cm", "10,5 pt"]);
});

test("pdf to md at its defaults shows the type and what is done with repeated text", () => {
  assert.deepEqual(summarizeOptions(pdfToMd, defaultValues(pdfToMd)), ["Tipo auto", "Repetido 1 vez"]);
});

test("options marked 'only when changed' appear when they differ", () => {
  const values = { ...defaultValues(pdfToMd), mode: "slides", images: "none", repeatedText: "page" };
  assert.deepEqual(summarizeOptions(pdfToMd, values), ["Diapositivas", "Sin imágenes", "Repetido 1 vez"]);
});

test("a choice value without a short text falls back to the label of the choice", () => {
  const spec = choice("custom", ["x", "y"], "x");
  assert.deepEqual(summarizeOptions([spec], { custom: "y" }), ["custom.y"]);
});

test("per-file page range: both, one, or none", () => {
  const base = defaultValues(pdfToMd);
  const line = (range: Record<string, number>) => summarizeOptions(pdfToMd, { ...base, ...range });
  assert.deepEqual(line({ firstPage: 3, lastPage: 10 }), ["Tipo auto", "Págs. 3–10", "Repetido 1 vez"]);
  assert.deepEqual(line({ firstPage: 3 }), ["Tipo auto", "Desde la pág. 3", "Repetido 1 vez"]);
  assert.deepEqual(line({ lastPage: 10 }), ["Tipo auto", "Hasta la pág. 10", "Repetido 1 vez"]);
});

test("a number without a template shows the label, the value and the unit when there is one", () => {
  assert.deepEqual(summarizeOptions([number("gap", 1)], { gap: 1.5 }), ["option.gap 1,5"]);
  assert.deepEqual(summarizeOptions([number("margin", 2)], { margin: 2 }), ["Margen 2 cm"]);
});

test("a per-file number without a template is hidden at its default", () => {
  const spec = number("gap", 0, { perFile: true });
  assert.deepEqual(summarizeOptions([spec], { gap: 0 }), []);
  assert.deepEqual(summarizeOptions([spec], { gap: 2 }), ["option.gap 2"]);
});

test("a bool shows its label when on, and nothing when off", () => {
  const spec: OptionSpec = { key: "flag", label: "option.flag", help: null, group: null, kind: { type: "bool", default: false }, perFile: false };
  assert.deepEqual(summarizeOptions([spec], { flag: true }), ["option.flag"]);
  assert.deepEqual(summarizeOptions([spec], { flag: false }), []);
});

test("no options, no parts", () => {
  assert.deepEqual(summarizeOptions([], {}), []);
});
