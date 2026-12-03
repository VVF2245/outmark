// Run with `npm test`.
import assert from "node:assert/strict";
import { test } from "node:test";
import type { LaunchAction } from "./ipc/index.ts";
import { addIncoming, planLaunch, takeIncoming } from "./launch.ts";

const tools = new Set(["pdf_to_md", "md_to_pdf"]);
const open = (toolId: string, ...files: string[]): LaunchAction => ({ kind: "open", toolId, files });
const jobs: LaunchAction = { kind: "jobs", batches: ["b1"] };

test("no actions: nothing to hand over and no screen", () => {
  assert.deepEqual(planLaunch([], tools), { files: {}, screen: null });
});

test("open goes to the tool and hands it its files", () => {
  const plan = planLaunch([open("pdf_to_md", "C:\\Docs\\a.pdf")], tools);
  assert.deepEqual(plan.files, { pdf_to_md: ["C:\\Docs\\a.pdf"] });
  assert.deepEqual(plan.screen, { name: "tool", id: "pdf_to_md" });
});

test("jobs goes to the Jobs screen", () => {
  assert.deepEqual(planLaunch([jobs], tools), { files: {}, screen: { name: "jobs" } });
});

test("several actions: every file reaches its tool and the last action decides the screen", () => {
  const plan = planLaunch(
    [open("pdf_to_md", "C:\\Docs\\a.pdf"), open("md_to_pdf", "C:\\Docs\\b.md"), open("pdf_to_md", "C:\\Docs\\c.pdf"), jobs],
    tools,
  );
  assert.deepEqual(plan.files, {
    pdf_to_md: ["C:\\Docs\\a.pdf", "C:\\Docs\\c.pdf"],
    md_to_pdf: ["C:\\Docs\\b.md"],
  });
  assert.deepEqual(plan.screen, { name: "jobs" });
  assert.deepEqual(planLaunch([jobs, open("md_to_pdf", "C:\\Docs\\b.md")], tools).screen, { name: "tool", id: "md_to_pdf" });
});

test("an unknown tool is ignored and does not decide the screen", () => {
  const plan = planLaunch([jobs, open("nope", "C:\\Docs\\a.xyz")], tools);
  assert.deepEqual(plan.files, {});
  assert.deepEqual(plan.screen, { name: "jobs" });
});

test("files that arrive before the first ones were taken are added to them", () => {
  const first = addIncoming({}, { pdf_to_md: ["C:\\Docs\\a.pdf"] }, 1);
  const second = addIncoming(first, { pdf_to_md: ["C:\\Docs\\b.pdf"], md_to_pdf: ["C:\\Docs\\c.md"] }, 2);
  assert.deepEqual(second.pdf_to_md, { id: 2, paths: ["C:\\Docs\\a.pdf", "C:\\Docs\\b.pdf"] });
  assert.deepEqual(second.md_to_pdf, { id: 2, paths: ["C:\\Docs\\c.md"] });
  assert.deepEqual(first.pdf_to_md, { id: 1, paths: ["C:\\Docs\\a.pdf"] }, "the old state is not changed");
});

test("taking a delivery forgets it, but not a newer one", () => {
  const state = addIncoming({}, { pdf_to_md: ["C:\\Docs\\a.pdf"] }, 1);
  assert.deepEqual(takeIncoming(state, "pdf_to_md", 1), {});
  assert.equal(takeIncoming(state, "pdf_to_md", 0), state);
  assert.equal(takeIncoming(state, "md_to_pdf", 1), state);
});
