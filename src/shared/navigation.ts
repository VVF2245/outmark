/** Screens of the app. A tool screen carries the id of its tool descriptor. */
export type Screen = { name: "home" } | ToolRef | { name: "jobs" } | { name: "settings" };

export interface ToolRef {
  name: "tool";
  id: string;
}

/** Where the user is, and the tool to go back to from the Jobs and Settings screens. */
export interface Navigation {
  readonly screen: Screen;
  readonly lastTool: ToolRef | null;
}

export const initialNavigation: Navigation = { screen: { name: "home" }, lastTool: null };

/** Opens a screen. Home forgets the last tool; Jobs and Settings keep it. */
export function open(navigation: Navigation, screen: Screen): Navigation {
  switch (screen.name) {
    case "home":
      return initialNavigation;
    case "tool":
      return { screen, lastTool: screen };
    case "jobs":
    case "settings":
      return { screen, lastTool: navigation.lastTool };
  }
}

/**
 * Screen that the back button opens, or null to leave the button out. It is only ever a
 * tool: home, jobs and settings have their own buttons in the header.
 */
export function backTarget({ screen, lastTool }: Navigation): ToolRef | null {
  return screen.name === "jobs" || screen.name === "settings" ? lastTool : null;
}
