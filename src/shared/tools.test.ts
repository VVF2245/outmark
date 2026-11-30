// Run with `npm test`.
import assert from "node:assert/strict";
import { test } from "node:test";
import type { ToolDescriptor } from "./ipc/bindings/ToolDescriptor.ts";
import { groupByCategory } from "./tools.ts";

function tool(id: string, category: ToolDescriptor["category"] = "convert"): ToolDescriptor {
  return { id, name: `tool.${id}.name`, description: `tool.${id}.description`, category, inputs: [], outputs: [], options: [] };
}

test("no tools gives no groups", () => {
  assert.deepEqual(groupByCategory([]), []);
});

test("one group per category keeps the registry order", () => {
  const groups = groupByCategory([tool("a"), tool("b"), tool("c")]);
  assert.equal(groups.length, 1);
  assert.equal(groups[0].category, "convert");
  assert.deepEqual(groups[0].tools.map((t) => t.id), ["a", "b", "c"]);
});

test("groups follow the first appearance of each category", () => {
  // Only one category exists today; cast to exercise ordering with a future one.
  const other = "other" as ToolDescriptor["category"];
  const groups = groupByCategory([tool("a", other), tool("b"), tool("c", other)]);
  assert.deepEqual(groups.map((g) => g.category), [other, "convert"]);
  assert.deepEqual(groups[0].tools.map((t) => t.id), ["a", "c"]);
  assert.ok(groups.every((g) => g.tools.length > 0));
});
