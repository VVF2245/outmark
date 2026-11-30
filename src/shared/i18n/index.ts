import { en } from "./en.ts";
import { es } from "./es.ts";

/** The languages with a dictionary. */
export type Language = "es" | "en";

const dictionaries: Record<Language, Record<string, string>> = { es, en };

// Module state: App re-renders everything after `setLanguage`, so no React context is needed.
let language: Language = "es";

/** Switches the dictionary used by `t` and `tn`. */
export function setLanguage(lang: Language): void {
  language = lang;
}

/** The language `t` and `tn` use now. */
export function currentLanguage(): Language {
  return language;
}

/** Translates `key`, replacing `{name}` placeholders. Unknown keys are returned as they are. */
export function t(key: string, params: Record<string, string | number> = {}): string {
  const template = dictionaries[language][key] ?? key;
  return template.replace(/\{(\w+)\}/g, (match, name: string) =>
    name in params ? String(params[name]) : match,
  );
}

/** Plural form: `key.one` when `count` is exactly 1, `key.other` otherwise. `{n}` is the count. */
export function tn(key: string, count: number, params: Record<string, string | number> = {}): string {
  return t(`${key}${count === 1 ? ".one" : ".other"}`, { ...params, n: count });
}
