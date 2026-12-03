// Run with `npm test`.
import assert from "node:assert/strict";
import { test } from "node:test";
import type { OptionKind } from "./ipc/bindings/OptionKind.ts";
import type { OptionSpec } from "./ipc/bindings/OptionSpec.ts";
import type { KeyValueStore } from "./output.ts";
import type { OptionValues } from "./options.ts";
import { changedCount, migrateLegacySaved, sameSaved } from "./savedOptions.ts";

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

const usual = { mode: "auto", size: 12, limit: 0, images: true, firstPage: 0 };

const KEY = (id: string) => `outmark.options.${id}`;

/** A `save` that records what it receives; `failing` ids reject. */
function recorder(failing: string[] = []) {
  const calls: [string, OptionValues][] = [];
  const save = async (id: string, values: OptionValues) => {
    if (failing.includes(id)) throw new Error("disk full");
    calls.push([id, values]);
  };
  return { calls, save };
}

test("migrateLegacySaved sends the saved object and removes the key afterwards", async () => {
  const store = memoryStore();
  store.map.set(KEY("a"), '{"mode":"manual","size":15}');
  const { calls, save } = recorder();
  await migrateLegacySaved(store, ["a"], save);
  assert.deepEqual(calls, [["a", { mode: "manual", size: 15 }]]);
  assert.equal(store.map.has(KEY("a")), false);
});

test("migrateLegacySaved leaves tools without a saved value alone", async () => {
  const store = memoryStore();
  store.map.set("outmark.other", "keep");
  const { calls, save } = recorder();
  await migrateLegacySaved(store, ["a", "b"], save);
  assert.deepEqual(calls, []);
  assert.deepEqual([...store.map.keys()], ["outmark.other"]);
});

test("migrateLegacySaved only removes a value that is not an object", async () => {
  for (const text of ["", "{", "not json", "[]", '["manual"]', "null", "7", '"manual"', "true"]) {
    const store = memoryStore();
    store.map.set(KEY("a"), text);
    const { calls, save } = recorder();
    await migrateLegacySaved(store, ["a"], save);
    assert.deepEqual(calls, [], text);
    assert.equal(store.map.has(KEY("a")), false, text);
  }
});

test("migrateLegacySaved sends only plain values", async () => {
  const store = memoryStore();
  store.map.set(KEY("a"), '{"mode":null,"size":1e999,"nested":{"a":1},"list":[1],"images":false,"limit":5}');
  const { calls, save } = recorder();
  await migrateLegacySaved(store, ["a"], save);
  assert.deepEqual(calls, [["a", { images: false, limit: 5 }]]);
});

test("migrateLegacySaved removes an object with nothing to send without saving", async () => {
  const store = memoryStore();
  store.map.set(KEY("a"), '{"mode":null}');
  store.map.set(KEY("b"), "{}");
  const { calls, save } = recorder();
  await migrateLegacySaved(store, ["a", "b"], save);
  assert.deepEqual(calls, []);
  assert.equal(store.map.size, 0);
});

test("migrateLegacySaved keeps the key when the save fails and goes on with the others", async () => {
  const store = memoryStore();
  store.map.set(KEY("a"), '{"size":15}');
  store.map.set(KEY("b"), '{"size":16}');
  const { calls, save } = recorder(["a"]);
  await migrateLegacySaved(store, ["a", "b"], save);
  assert.deepEqual(calls, [["b", { size: 16 }]]);
  assert.equal(store.map.has(KEY("a")), true);
  assert.equal(store.map.has(KEY("b")), false);
});

test("migrateLegacySaved never throws: failing or missing storage", async () => {
  const { calls, save } = recorder();
  await migrateLegacySaved(throwingStore, ["a"], save);
  await migrateLegacySaved(undefined, ["a"], save);
  const removalFails = memoryStore();
  removalFails.map.set(KEY("a"), '{"size":15}');
  await migrateLegacySaved({ ...removalFails, removeItem: throwingStore.removeItem }, ["a"], save);
  assert.equal(calls.length, 1);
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
