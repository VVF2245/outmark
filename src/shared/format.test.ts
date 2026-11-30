// Run with `npm test`.
import assert from "node:assert/strict";
import { test } from "node:test";
import { formatSize, formatTime } from "./format.ts";

test("sizes use the unit that fits and the decimal mark of the language", () => {
  assert.equal(formatSize(0, "es"), "0 B");
  assert.equal(formatSize(1023, "es"), "1023 B".replace("1023", new Intl.NumberFormat("es").format(1023)));
  assert.equal(formatSize(480 * 1024, "es"), "480 KB");
  assert.equal(formatSize(2.1 * 1024 * 1024, "es"), "2,1 MB");
  assert.equal(formatSize(2.1 * 1024 * 1024, "en"), "2.1 MB");
  assert.equal(formatSize(1024 * 1024 - 1, "en"), "1 MB");
});

test("times use 24 hours in both languages", () => {
  const evening = new Date(2026, 10, 30, 23, 5).getTime();
  const midnight = new Date(2026, 10, 30, 0, 7).getTime();
  for (const language of ["es", "en"] as const) {
    assert.equal(formatTime(evening, language), "23:05");
    assert.equal(formatTime(midnight, language), "00:07");
  }
});
