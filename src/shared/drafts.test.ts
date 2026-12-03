import assert from "node:assert/strict";
import { test } from "node:test";
import { addFiles, newDraft, removeFiles, setValue, type Draft } from "./drafts.ts";

const tool = {
  options: [
    {
      key: "images",
      label: "x",
      help: null,
      group: null,
      kind: { type: "bool" as const, default: true },
      perFile: false,
    },
  ],
};

test("newDraft starts empty with the default values", () => {
  assert.deepEqual(newDraft(tool), { files: [], values: { images: true } });
});

test("newDraft starts with the given values", () => {
  assert.deepEqual(newDraft(tool, { images: false }), { files: [], values: { images: false } });
});

test("addFiles skips files already in the draft", () => {
  const draft: Draft = { files: ["a.pdf"], values: {} };
  assert.deepEqual(addFiles(draft, ["A.pdf", "b.pdf"]).files, ["a.pdf", "b.pdf"]);
  assert.equal(addFiles(draft, ["a.pdf"]), draft);
});

test("removeFiles removes only the sent files and keeps the ones added meanwhile", () => {
  const sent = ["a.pdf", "b.pdf"];
  let draft: Draft = { files: sent, values: {} };
  draft = addFiles(draft, ["c.pdf"]); // added while the batch was starting
  assert.deepEqual(removeFiles(draft, sent).files, ["c.pdf"]);
});

test("removeFiles with nothing to remove returns the same draft", () => {
  const draft: Draft = { files: ["a.pdf"], values: {} };
  assert.equal(removeFiles(draft, []), draft);
  assert.equal(removeFiles(draft, ["z.pdf"]), draft);
});

test("setValue replaces one value and keeps the rest", () => {
  const draft: Draft = { files: ["a.pdf"], values: { a: 1, b: 2 } };
  const next = setValue(draft, "a", 5);
  assert.deepEqual(next, { files: ["a.pdf"], values: { a: 5, b: 2 } });
  assert.deepEqual(draft.values, { a: 1, b: 2 });
  assert.equal(setValue(draft, "a", 1), draft);
});
