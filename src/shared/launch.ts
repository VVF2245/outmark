// What the window does with the actions the command line left for it. Pure (no React, no Tauri)
// so `npm test` covers it.
import type { LaunchAction } from "./ipc/index.ts";
import type { Screen } from "./navigation.ts";

/** Files waiting for a tool screen; `id` tells a new delivery from one already taken. */
export interface Incoming {
  id: number;
  paths: string[];
}

/** Incoming files by tool id. */
export type IncomingByTool = Readonly<Record<string, Incoming>>;

/** What to do with a list of actions: files to hand to tools and the screen to end up on. */
export interface LaunchPlan {
  /** Files per tool, in the order they arrived. */
  files: Record<string, string[]>;
  /** The screen the last known action asks for, or null when there is nothing to show. */
  screen: Screen | null;
}

/**
 * Plans a list of actions. Every `open` hands its files to its tool and the last action decides
 * the screen. Actions for a tool that is not in `toolIds` are ignored: the list comes from
 * outside the window (another process wrote it).
 */
export function planLaunch(actions: readonly LaunchAction[], toolIds: ReadonlySet<string>): LaunchPlan {
  const plan: LaunchPlan = { files: {}, screen: null };
  for (const action of actions) {
    if (action.kind === "jobs") {
      plan.screen = { name: "jobs" };
    } else if (toolIds.has(action.toolId)) {
      plan.files[action.toolId] = [...(plan.files[action.toolId] ?? []), ...action.files];
      plan.screen = { name: "tool", id: action.toolId };
    }
  }
  return plan;
}

/**
 * Adds files to what a tool already has waiting, under a new id. Files that arrive before
 * the tool screen has taken the earlier ones are not lost.
 */
export function addIncoming(
  incoming: IncomingByTool,
  files: Readonly<Record<string, string[]>>,
  id: number,
): IncomingByTool {
  const next: Record<string, Incoming> = { ...incoming };
  for (const [toolId, paths] of Object.entries(files)) {
    next[toolId] = { id, paths: [...(incoming[toolId]?.paths ?? []), ...paths] };
  }
  return next;
}

/** Forgets a delivery once the tool screen has taken it; a newer one (other id) stays. */
export function takeIncoming(incoming: IncomingByTool, toolId: string, id: number): IncomingByTool {
  if (incoming[toolId]?.id !== id) return incoming;
  const { [toolId]: _taken, ...rest } = incoming;
  return rest;
}
