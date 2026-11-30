/** Screens of the app. A tool screen carries the id of its tool descriptor. */
export type Screen =
  | { name: "home" }
  | { name: "tool"; id: string }
  | { name: "jobs" }
  | { name: "settings" };

/** Stack of visited screens; the last one is the current screen. Never empty. */
export type History = readonly Screen[];

/** Most screens kept in the history; the oldest ones are dropped first. */
export const MAX_HISTORY = 20;

export const initialHistory: History = [{ name: "home" }];

export function sameScreen(a: Screen, b: Screen): boolean {
  if (a.name === "tool" && b.name === "tool") return a.id === b.id;
  return a.name === b.name;
}

export function current(history: History): Screen {
  return history[history.length - 1] ?? { name: "home" };
}

/** Opens a screen. The current screen changes nothing; home clears the history. */
export function open(history: History, screen: Screen): History {
  if (screen.name === "home") return initialHistory;
  if (sameScreen(current(history), screen)) return history;
  return [...history, screen].slice(-MAX_HISTORY);
}

/** Goes to the previous screen. Does nothing at the start. */
export function back(history: History): History {
  return history.length > 1 ? history.slice(0, -1) : history;
}

export function canGoBack(history: History): boolean {
  return history.length > 1;
}
