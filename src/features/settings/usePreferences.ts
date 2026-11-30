import { useCallback, useEffect, useLayoutEffect, useState } from "react";
import { setLanguage as setI18nLanguage, type Language } from "../../shared/i18n";
import { setWindowTheme } from "../../shared/ipc";
import {
  isSystemLanguageSupported,
  loadLanguagePref,
  loadThemePref,
  resolveLanguage,
  saveLanguagePref,
  saveThemePref,
  type LanguagePref,
  type ThemePref,
} from "../../shared/preferences";
import { browserStore } from "../../shared/store";
import { createLatestRunner } from "./latestRunner";

export interface Preferences {
  /** The choice, "system" included. */
  language: LanguagePref;
  theme: ThemePref;
  /** The language in use now. */
  activeLanguage: Language;
  /** False when the system's language has no dictionary and English is used instead. */
  systemLanguageSupported: boolean;
  setLanguage: (pref: LanguagePref) => void;
  setTheme: (pref: ThemePref) => void;
}

function systemLanguages(): readonly string[] {
  const list = navigator.languages;
  return list && list.length > 0 ? list : [navigator.language];
}

/**
 * Sets or removes `data-theme`. "system" removes it, so the media query in app.css decides
 * and keeps following the system live. The system theme is never cached here.
 */
function applyPageTheme(theme: ThemePref): void {
  if (theme === "system") delete document.documentElement.dataset.theme;
  else document.documentElement.dataset.theme = theme;
}

// Applied when this module loads, which is before React renders anything: the first paint
// already has the remembered theme. A layout effect alone runs after the first render but
// still before paint; doing it here as well costs nothing and is the earliest point reachable
// from inside src/features/settings (an inline script in index.html would be earlier still).
if (typeof document !== "undefined") applyPageTheme(loadThemePref(browserStore()));

// The native title bar follows the choice. Calls are asynchronous and may fail (no Tauri,
// a rejected promise, or a synchronous throw), so they go through a runner that never
// overlaps them, ends with the last choice, and ignores errors: the page theme is applied anyway.
const syncWindowTheme = createLatestRunner<ThemePref>((theme) =>
  setWindowTheme(theme === "system" ? null : theme),
);

/**
 * Language and theme preferences. Call it once, first thing in App.
 *
 * Windows note: `setTheme("dark" | "light")` can also change what the webview answers to
 * `prefers-color-scheme`, and `setTheme(null)` gives it back to the system. For "system"
 * this hook both removes `data-theme` and passes `null` to the window, and the media query is
 * live, so the result is right whatever the order they finish in: with `null` the webview
 * reports the real system theme, and the CSS reads it when it is needed. For "light" and
 * "dark" the attribute wins over the media query in every case.
 */
export function usePreferences(): Preferences {
  const [language, setLanguageState] = useState<LanguagePref>(() => loadLanguagePref(browserStore()));
  const [theme, setThemeState] = useState<ThemePref>(() => loadThemePref(browserStore()));
  const [system, setSystem] = useState<readonly string[]>(systemLanguages);

  const activeLanguage = resolveLanguage(language, system);

  // Done while rendering on purpose: `t()` reads a module variable, and every `t()` call made
  // by App and its children in this same render must already see the right language, the very
  // first render included. An effect would run after them, with one frame (or a whole first
  // render) in the old language. Calling it again with the same value changes nothing, so it
  // is safe in StrictMode and when a render is repeated or discarded. The children are not
  // memoised (nothing uses React.memo), so each one re-renders with App and re-reads `t()`;
  // a component that skipped re-rendering would keep the old text.
  setI18nLanguage(activeLanguage);

  useLayoutEffect(() => {
    document.documentElement.lang = activeLanguage;
  }, [activeLanguage]);

  useLayoutEffect(() => {
    applyPageTheme(theme);
    syncWindowTheme(theme);
  }, [theme]);

  // The system language may change while the app is open; it only matters for "system".
  useEffect(() => {
    const onChange = () => setSystem(systemLanguages());
    window.addEventListener("languagechange", onChange);
    return () => window.removeEventListener("languagechange", onChange);
  }, []);

  const setLanguage = useCallback((pref: LanguagePref) => {
    saveLanguagePref(browserStore(), pref);
    setLanguageState(pref);
  }, []);

  const setTheme = useCallback((pref: ThemePref) => {
    saveThemePref(browserStore(), pref);
    setThemeState(pref);
  }, []);

  return {
    language,
    theme,
    activeLanguage,
    systemLanguageSupported: isSystemLanguageSupported(system),
    setLanguage,
    setTheme,
  };
}
