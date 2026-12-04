// Language and theme preferences. Pure functions (the storage is passed in) so `npm test` covers them.
import type { KeyValueStore } from "./output.ts";
import type { Language } from "./i18n/index.ts";

const LANGUAGE_KEY = "outmark.language";
const THEME_KEY = "outmark.theme";

export type LanguagePref = "system" | "es" | "en";
export type ThemePref = "system" | "light" | "dark";

function load<T extends string>(store: KeyValueStore | undefined, key: string, allowed: readonly T[]): T | "system" {
  try {
    const value = store?.getItem(key);
    return allowed.find((option) => option === value) ?? "system";
  } catch {
    return "system";
  }
}

function save(store: KeyValueStore | undefined, key: string, pref: string): void {
  try {
    if (pref === "system") store?.removeItem(key);
    else store?.setItem(key, pref);
  } catch {
    // not remembered: the window still works
  }
}

/** The remembered language choice; "system" when none, unknown, or the storage fails. */
export function loadLanguagePref(store: KeyValueStore | undefined): LanguagePref {
  return load<"es" | "en">(store, LANGUAGE_KEY, ["es", "en"]);
}

/** Remembers `pref`; "system" forgets the choice. Never throws. */
export function saveLanguagePref(store: KeyValueStore | undefined, pref: LanguagePref): void {
  save(store, LANGUAGE_KEY, pref);
}

const THEMES: readonly ThemePref[] = ["system", "light", "dark"];

/**
 * The remembered theme choice. The app starts light (decided by the user, 2026-12-04), so
 * "light" is the answer when nothing valid is stored or the storage fails; following the
 * system is a choice that is stored like the others. public/theme.js applies the same rule
 * before the first paint.
 */
export function loadThemePref(store: KeyValueStore | undefined): ThemePref {
  try {
    const value = store?.getItem(THEME_KEY);
    return THEMES.find((option) => option === value) ?? "light";
  } catch {
    return "light";
  }
}

/** Remembers `pref`, "system" included (forgetting it would mean light). Never throws. */
export function saveThemePref(store: KeyValueStore | undefined, pref: ThemePref): void {
  try {
    store?.setItem(THEME_KEY, pref);
  } catch {
    // not remembered: the window still works
  }
}

/** "es" for `es`, `es-ES`, `es_MX`... (any case); null for any other tag. */
function tagLanguage(tag: string | undefined): "es" | "en" | null {
  const primary = (tag ?? "").trim().toLowerCase().split(/[-_]/)[0];
  return primary === "es" || primary === "en" ? primary : null;
}

/** The language to show: a chosen one wins; otherwise the first system language decides
 * (Spanish for `es`, `es-*`; English for anything else or an empty list). */
export function resolveLanguage(pref: LanguagePref, systemLanguages: readonly string[]): Language {
  if (pref !== "system") return pref;
  return tagLanguage(systemLanguages[0]) === "es" ? "es" : "en";
}

/** True when the first system language is Spanish or English (so "system" is not a fallback). */
export function isSystemLanguageSupported(systemLanguages: readonly string[]): boolean {
  return tagLanguage(systemLanguages[0]) !== null;
}
