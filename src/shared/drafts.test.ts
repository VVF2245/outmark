import assert from "node:assert/strict";
import { test } from "node:test";
import {
  addFiles,
  destinationGroups,
  newDraft,
  removeFiles,
  saveInFolder,
  setValue,
  splitByDestination,
  startGroups,
  type Draft,
  type Group,
} from "./drafts.ts";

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
  assert.deepEqual(newDraft(tool), { files: [], values: { images: true }, beside: [] });
});

test("newDraft starts with the given values", () => {
  assert.deepEqual(newDraft(tool, { images: false }), { files: [], values: { images: false }, beside: [] });
});

test("addFiles skips files already in the draft", () => {
  const draft: Draft = { files: ["a.pdf"], values: {}, beside: [] };
  assert.deepEqual(addFiles(draft, ["A.pdf", "b.pdf"]).files, ["a.pdf", "b.pdf"]);
  assert.equal(addFiles(draft, ["a.pdf"]), draft);
});

test("removeFiles removes only the sent files and keeps the ones added meanwhile", () => {
  const sent = ["a.pdf", "b.pdf"];
  let draft: Draft = { files: sent, values: {}, beside: [] };
  draft = addFiles(draft, ["c.pdf"]); // added while the batch was starting
  assert.deepEqual(removeFiles(draft, sent).files, ["c.pdf"]);
});

test("removeFiles with nothing to remove returns the same draft", () => {
  const draft: Draft = { files: ["a.pdf"], values: {}, beside: [] };
  assert.equal(removeFiles(draft, []), draft);
  assert.equal(removeFiles(draft, ["z.pdf"]), draft);
});

test("setValue replaces one value and keeps the rest", () => {
  const draft: Draft = { files: ["a.pdf"], values: { a: 1, b: 2 }, beside: [] };
  const next = setValue(draft, "a", 5);
  assert.deepEqual(next, { files: ["a.pdf"], values: { a: 5, b: 2 }, beside: [] });
  assert.deepEqual(draft.values, { a: 1, b: 2 });
  assert.equal(setValue(draft, "a", 1), draft);
});

test("files from the right-click menu are marked to be saved next to the original", () => {
  const empty: Draft = { files: ["a.pdf"], values: {}, beside: [] };
  const draft = addFiles(empty, ["b.pdf", "c.pdf"], true);
  assert.deepEqual(draft.files, ["a.pdf", "b.pdf", "c.pdf"]);
  assert.deepEqual(draft.beside, ["b.pdf", "c.pdf"]);
  // files added from the window are not marked
  assert.deepEqual(addFiles(draft, ["d.pdf"]).beside, ["b.pdf", "c.pdf"]);
});

test("a file that comes both ways counts as one from the menu, under the path in the list", () => {
  const draft: Draft = { files: ["C:\\docs\\a.pdf"], values: {}, beside: [] };
  const next = addFiles(draft, ["c:\\DOCS\\A.pdf"], true);
  assert.deepEqual(next.files, ["C:\\docs\\a.pdf"]);
  assert.deepEqual(next.beside, ["C:\\docs\\a.pdf"]);
  // marked once
  assert.equal(addFiles(next, ["C:\\docs\\a.pdf"], true), next);
});

test("removing a file forgets its mark", () => {
  const draft: Draft = { files: ["a.pdf", "b.pdf"], values: {}, beside: ["a.pdf"] };
  assert.deepEqual(removeFiles(draft, ["a.pdf"]), { files: ["b.pdf"], values: {}, beside: [] });
});

test("splitByDestination keeps the order of the sent files", () => {
  const draft: Draft = { files: ["a.pdf", "b.pdf", "c.pdf"], values: {}, beside: ["c.pdf", "a.pdf"] };
  assert.deepEqual(splitByDestination(draft, ["a.pdf", "b.pdf", "c.pdf"]), {
    beside: ["a.pdf", "c.pdf"],
    chosen: ["b.pdf"],
  });
  assert.deepEqual(splitByDestination(draft, ["b.pdf"]), { beside: [], chosen: ["b.pdf"] });
});

test("saveInFolder sends a file from the menu to the chosen folder and keeps it in the list", () => {
  const draft: Draft = { files: ["a.pdf", "b.pdf"], values: {}, beside: ["a.pdf", "b.pdf"] };
  const next = saveInFolder(draft, "a.pdf");
  assert.deepEqual(next, { files: ["a.pdf", "b.pdf"], values: {}, beside: ["b.pdf"] });
  assert.deepEqual(splitByDestination(next, next.files), { beside: ["b.pdf"], chosen: ["a.pdf"] });
  assert.equal(saveInFolder(next, "a.pdf"), next);
});

test("destinationGroups sends the files from the menu with no folder and leaves out an empty group", () => {
  const draft: Draft = { files: ["a.pdf", "b.pdf"], values: {}, beside: ["b.pdf"] };
  assert.deepEqual(destinationGroups(draft, draft.files, "D:\\out"), [
    { inputs: ["b.pdf"], outputDir: null },
    { inputs: ["a.pdf"], outputDir: "D:\\out" },
  ]);
  assert.deepEqual(destinationGroups({ ...draft, beside: [] }, draft.files, "D:\\out"), [
    { inputs: ["a.pdf", "b.pdf"], outputDir: "D:\\out" },
  ]);
});

const groups: Group[] = [
  { inputs: ["b.pdf"], outputDir: null },
  { inputs: ["a.pdf", "c.pdf"], outputDir: "D:\\out" },
];

test("startGroups starts every group in order", async () => {
  const calls: Group[] = [];
  const started = await startGroups(groups, async (group) => {
    calls.push(group);
    return group.inputs.map((input) => `job ${input}`);
  });
  assert.deepEqual(calls, groups);
  assert.deepEqual(started, { jobs: ["job b.pdf", "job a.pdf", "job c.pdf"], sent: ["b.pdf", "a.pdf", "c.pdf"], error: undefined });
});

test("startGroups keeps what started before a group fails, and stops there", async () => {
  const started = await startGroups(groups, async (group) => {
    if (group.outputDir !== null) throw new Error("disk full");
    return ["job b.pdf"];
  });
  assert.deepEqual(started.jobs, ["job b.pdf"]);
  assert.deepEqual(started.sent, ["b.pdf"]);
  assert.equal((started.error as Error).message, "disk full");
});

test("startGroups sends nothing when the first group fails", async () => {
  let calls = 0;
  const started = await startGroups(groups, async () => {
    calls += 1;
    throw new Error("no");
  });
  assert.equal(calls, 1);
  assert.deepEqual(started.sent, []);
  assert.ok(started.error instanceof Error);
});
