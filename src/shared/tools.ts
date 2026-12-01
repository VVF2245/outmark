import type { ToolCategory } from "./ipc/bindings/ToolCategory.ts";
import type { ToolDescriptor } from "./ipc/bindings/ToolDescriptor.ts";

export interface ToolGroup {
  category: ToolCategory;
  tools: ToolDescriptor[];
}

/** Groups tools by category: groups in order of first appearance, tools in registry order. */
export function groupByCategory(tools: readonly ToolDescriptor[]): ToolGroup[] {
  const groups: ToolGroup[] = [];
  for (const tool of tools) {
    const group = groups.find((candidate) => candidate.category === tool.category);
    if (group) group.tools.push(tool);
    else groups.push({ category: tool.category, tools: [tool] });
  }
  return groups;
}
