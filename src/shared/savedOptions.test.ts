// Run with `npm test`.
import assert from "node:assert/strict";
import { test } from "node:test";
import type { OptionKind } from "./ipc/bindings/OptionKind.ts";
import type { OptionSpec } from "./ipc/bindings/OptionSpec.ts";
import type { KeyValueStore } from "./output.ts";
import { changedCount, loadSaved, sameSaved, saveOptions } from "./savedOptions.ts";

function memoryStore(): KeyValueStore & { map: Map<string, string> } {
  const map = new Map<string, string>();
  return {
    map,
    getItem: (k) => map.get(k) ?? null,
    setItem: (k, v) => void map.set(k, v),
    removeItem: (k) => void map.delete(k),
  };
}

const throwingStore: KeyValueStore = {
  getItem: () => {
    throw new Error("blocked");
  },
  setItem: () => {
    throw new Error("blocked");
  },
  removeItem: () => {
    throw new Error("blocked");
  },
};

function spec(key: string, kind: OptionKind, perFile = false): OptionSpec {
  return { key, label: `option.${key}`, help: null, group: null, kind, perFile };
}

const choice = (value: string) => ({ value, label: `choice.${value}`, help: null });

const tool = {
  id: "sampleTool",
  options: [
    spec("mode", { type: "choice", choices: [choice("auto"), choice("manual")], default: "auto" }),
    spec("size", { type: "number", min: 10, max: 20, default: 12, step: 1, zeroLabel: null }),
    spec("limit", { type: "number", min: 5, max: 50, default: 0, step: 1, zeroLabel: "option.none" }),
    spec("images", { type: "bool", default: true }),
    spec("firstPage", { type: "number", min: 1, max: 999, default: 0, step: 1, zeroLabel: "option.first" }, true),
  ],
};

const KEY = "outmark.options.sampleTool";
const usual = { mode: "auto", size: 12, limit: 0, images: true, firstPage: 0 };

function storeWith(text: string) {
  const store = memoryStore();
  store.map.set(KEY, text);
  return store;
}

const load = (saved: unknown) => loadSaved(storeWith(JSON.stringify(saved)), tool);

test("loadSaved gives the usual values when nothing is saved", () => {
  assert.deepEqual(loadSaved(memoryStore(), tool), usual);
});

test("loadSaved applies the valid saved values", () => {
  const saved = { mode: "manual", size: 20, limit: 5, images: false };
  assert.deepEqual(load(saved), { ...usual, ...saved });
  assert.deepEqual(load({ size: 10 }), { ...usual, size: 10 });
});

test("loadSaved accepts 0 only for a number with a zero label", () => {
  assert.equal(load({ limit: 0 }).limit, 0);
  assert.equal(load({ size: 0 }).size, 12);
});

test("loadSaved ignores values of the wrong type", () => {
  assert.deepEqual(load({ mode: 1, size: "15", limit: true, images: "false" }), usual);
  assert.deepEqual(load({ mode: null, size: null, limit: [7], images: 0 }), usual);
});

test("loadSaved ignores unknown options and unknown choices", () => {
  assert.deepEqual(load({ gone: 3, mode: "removed" }), usual);
});

test("loadSaved ignores numbers out of range or not finite", () => {
  assert.deepEqual(load({ size: 9, limit: 51 }), usual);
  assert.deepEqual(load({ size: 21, limit: 4 }), usual);
  assert.deepEqual(loadSaved(storeWith('{"size":1e999}'), tool), usual);
  // between two steps
  assert.deepEqual(load({ size: 14.5 }), usual);
});

test("loadSaved keeps the valid values next to the invalid ones", () => {
  assert.deepEqual(load({ mode: "removed", size: 15 }), { ...usual, size: 15 });
});

test("loadSaved ignores a saved perFile option", () => {
  assert.deepEqual(load({ firstPage: 3 }), usual);
});

test("loadSaved ignores broken JSON and JSON that is not an object", () => {
  for (const text of ["", "{", "not json", "[]", '["manual"]', "null", "7", '"manual"', "true"]) {
    assert.deepEqual(loadSaved(storeWith(text), tool), usual, text);
  }
});

test("loadSaved never throws: failing or missing storage means usual values", () => {
  assert.deepEqual(loadSaved(throwingStore, tool), usual);
  assert.deepEqual(loadSaved(undefined, tool), usual);
});

test("saveOptions writes every option except the perFile ones under the tool's key", () => {
  const store = memoryStore();
  assert.equal(saveOptions(store, tool, { ...usual, size: 15, firstPage: 4, gone: 1 }), true);
  assert.deepEqual([...store.map.keys()], [KEY]);
  assert.deepEqual(JSON.parse(store.map.get(KEY)!), { mode: "auto", size: 15, limit: 0, images: true });
});

test("saveOptions removes the key when the values are the usual ones", () => {
  const store = storeWith('{"size":15}');
  assert.equal(saveOptions(store, tool, { ...usual, firstPage: 4 }), true);
  assert.equal(store.map.has(KEY), false);
});

test("saveOptions returns false when the storage fails or is missing", () => {
  const full: KeyValueStore = { ...memoryStore(), setItem: throwingStore.setItem };
  assert.equal(saveOptions(full, tool, { ...usual, size: 15 }), false);
  assert.equal(saveOptions(throwingStore, tool, usual), false);
  assert.equal(saveOptions(undefined, tool, { ...usual, size: 15 }), false);
  assert.equal(saveOptions(undefined, tool, usual), false);
});

test("saved options come back on load, without the perFile ones", () => {
  const store = memoryStore();
  const values = { mode: "manual", size: 18, limit: 30, images: false, firstPage: 7 };
  saveOptions(store, tool, values);
  assert.deepEqual(loadSaved(store, tool), { ...values, firstPage: 0 });
  assert.deepEqual(loadSaved(store, { ...tool, id: "otherTool" }), usual);
});

test("changedCount counts the options that differ, perFile included", () => {
  assert.equal(changedCount(tool.options, usual), 0);
  assert.equal(changedCount(tool.options, {}), 0);
  assert.equal(changedCount(tool.options, { ...usual, size: 15, images: false }), 2);
  assert.equal(changedCount(tool.options, { ...usual, firstPage: 2 }), 1);
});

test("sameSaved compares everything but the perFile options", () => {
  assert.equal(sameSaved(tool.options, usual, { ...usual }), true);
  assert.equal(sameSaved(tool.options, usual, { ...usual, firstPage: 9 }), true);
  assert.equal(sameSaved(tool.options, usual, { ...usual, mode: "manual" }), false);
  assert.equal(sameSaved(tool.options, usual, { ...usual, images: false }), false);
});
