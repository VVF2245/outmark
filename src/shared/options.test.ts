import assert from "node:assert/strict";
import { test } from "node:test";
import { setLanguage } from "./i18n/index.ts";
import type { OptionSpec } from "./ipc/bindings/OptionSpec.ts";
import {
  defaultValues,
  groupOptions,
  normalizeNumber,
  numberText,
  parseNumber,
  resolveNumber,
  type NumberKind,
} from "./options.ts";

function number(key: string, group: string | null, kind: Partial<NumberKind> = {}): OptionSpec {
  return {
    key,
    label: `option.${key}`,
    help: null,
    group,
    kind: { type: "number", min: 0, max: 100, default: 0, step: 1, zeroLabel: null, ...kind },
    perFile: false,
  };
}

const bool: OptionSpec = {
  key: "flag",
  label: "option.flag",
  help: null,
  group: null,
  kind: { type: "bool", default: true },
  perFile: false,
};

test("defaultValues takes every default", () => {
  const choice: OptionSpec = {
    key: "mode",
    label: "x",
    help: null,
    group: null,
    kind: { type: "choice", choices: [], default: "auto" },
    perFile: false,
  };
  assert.deepEqual(defaultValues([choice, number("n", null, { default: 5 }), bool]), {
    mode: "auto",
    n: 5,
    flag: true,
  });
});

test("groupOptions joins consecutive options of the same group only", () => {
  const specs = [
    number("a", null),
    number("b", "g1"),
    number("c", "g1"),
    bool,
    number("d", "g1"),
    number("e", "g2"),
  ];
  const groups = groupOptions(specs);
  assert.deepEqual(
    groups.map((g) => [g.group, g.specs.map((s) => s.key)]),
    [
      [null, ["a"]],
      ["g1", ["b", "c"]],
      [null, ["flag"]],
      ["g1", ["d"]],
      ["g2", ["e"]],
    ],
  );
});

test("groupOptions never merges options without a group", () => {
  assert.equal(groupOptions([number("a", null), number("b", null)]).length, 2);
  assert.deepEqual(groupOptions([]), []);
});

test("parseNumber accepts plain numbers and a decimal comma", () => {
  assert.equal(parseNumber("12"), 12);
  assert.equal(parseNumber(" 1,5 "), 1.5);
  assert.equal(parseNumber("0.25"), 0.25);
  assert.equal(parseNumber(".5"), 0.5);
  assert.equal(parseNumber("-3"), -3);
  assert.equal(parseNumber("2."), 2);
});

test("parseNumber rejects what is not a number", () => {
  for (const text of ["", " ", "abc", "1e3", "NaN", "Infinity", "--1", "1,2,3", "1 2", "-"]) {
    assert.equal(parseNumber(text), null, text);
  }
});

test("normalizeNumber clamps to min and max", () => {
  const kind = number("n", null, { min: 1, max: 10 }).kind as NumberKind;
  assert.equal(normalizeNumber(0, kind), 1);
  assert.equal(normalizeNumber(500, kind), 10);
  assert.equal(normalizeNumber(7, kind), 7);
});

test("normalizeNumber rounds to the step without floating point noise", () => {
  const kind = number("m", null, { min: 0.5, max: 5, step: 0.1 }).kind as NumberKind;
  assert.equal(normalizeNumber(0.3, kind), 0.5);
  assert.equal(normalizeNumber(1.26, kind), 1.3);
  assert.equal(normalizeNumber(0.1 + 0.2 + 0.5, kind), 0.8);
  assert.equal(normalizeNumber(4.96, kind), 5);
  const whole = number("w", null, { min: 1, max: 100, step: 1 }).kind as NumberKind;
  assert.equal(normalizeNumber(2.6, whole), 3);
});

test("normalizeNumber keeps the result inside the range when max is off the grid", () => {
  const kind = number("n", null, { min: 0, max: 10, step: 4 }).kind as NumberKind;
  assert.equal(normalizeNumber(10, kind), 8);
  assert.equal(normalizeNumber(9, kind), 8);
});

test("normalizeNumber leaves 0 alone when there is a zero label", () => {
  const kind = number("p", null, { min: 1, max: 999, zeroLabel: "last" }).kind as NumberKind;
  assert.equal(normalizeNumber(0, kind), 0);
  assert.equal(normalizeNumber(-4, kind), 1);
});

test("resolveNumber: an empty field is 0 with a zero label, the last value otherwise", () => {
  const withZero = number("p", null, { min: 1, zeroLabel: "last" }).kind as NumberKind;
  assert.equal(resolveNumber("", withZero, 7), 0);
  assert.equal(resolveNumber("  ", withZero, 7), 0);
  assert.equal(resolveNumber("0", withZero, 7), 0);
  const plain = number("n", null, { min: 1, max: 20 }).kind as NumberKind;
  assert.equal(resolveNumber("", plain, 7), 7);
  assert.equal(resolveNumber("abc", plain, 7), 7);
  assert.equal(resolveNumber("999", plain, 7), 20);
  assert.equal(resolveNumber("12", plain, 7), 12);
  assert.equal(resolveNumber("0", plain, 7), 1);
});

test("resolveNumber never returns NaN or a value outside the limits", () => {
  const kind = number("n", null, { min: 2, max: 9, step: 0.5 }).kind as NumberKind;
  for (const text of ["", "x", "1e9", "-5", "99", "3,3", "NaN"]) {
    const value = resolveNumber(text, kind, 4);
    assert.ok(value >= 2 && value <= 9, text);
  }
});

test("numberText uses the decimal separator of the language and parseNumber reads it back", () => {
  const kind = number("n", null, { step: 0.1, max: 10 }).kind as NumberKind;
  try {
    setLanguage("es");
    assert.equal(numberText(2.2, kind), "2,2");
    assert.equal(parseNumber(numberText(2.2, kind)), 2.2);
    setLanguage("en");
    assert.equal(numberText(2.2, kind), "2.2");
    assert.equal(parseNumber("2,2"), 2.2);
    assert.equal(parseNumber("2.2"), 2.2);
  } finally {
    setLanguage("es");
  }
});

test("numberText is empty for the zero value of an option with a zero label", () => {
  const withZero = number("p", null, { zeroLabel: "last" }).kind as NumberKind;
  assert.equal(numberText(0, withZero), "");
  assert.equal(numberText(3, withZero), "3");
  const plain = number("n", null, { step: 0.1 }).kind as NumberKind;
  assert.equal(numberText(0, plain), "0");
  assert.equal(numberText(0.1 + 0.2, plain), "0,3"); // Spanish is the default language
});
