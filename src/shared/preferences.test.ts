// Run with `npm test`.
import assert from "node:assert/strict";
import { test } from "node:test";
import type { KeyValueStore } from "./output.ts";
import {
  isSystemLanguageSupported,
  loadLanguagePref,
  loadThemePref,
  resolveLanguage,
  saveLanguagePref,
  saveThemePref,
} from "./preferences.ts";

function memoryStore(): KeyValueStore & { map: Map<string, string> } {
  const map = new Map<string, string>();
  return {
    map,
    getItem: (k) => map.get(k) ?? null,
    setItem: (k, v) => void map.set(k, v),
    removeItem: (k) => void map.delete(k),
  };
}

const throwingStore: KeyValueStore = {
  getItem: () => {
    throw new Error("blocked");
  },
  setItem: () => {
    throw new Error("blocked");
  },
  removeItem: () => {
    throw new Error("blocked");
  },
};

test("language preference defaults to system", () => {
  assert.equal(loadLanguagePref(memoryStore()), "system");
  assert.equal(loadLanguagePref(undefined), "system");
});

test("language preference round-trips under outmark.language", () => {
  const store = memoryStore();
  saveLanguagePref(store, "en");
  assert.equal(store.map.get("outmark.language"), "en");
  assert.equal(loadLanguagePref(store), "en");
  saveLanguagePref(store, "es");
  assert.equal(loadLanguagePref(store), "es");
});

test("saving system removes the language key", () => {
  const store = memoryStore();
  saveLanguagePref(store, "es");
  saveLanguagePref(store, "system");
  assert.equal(store.map.has("outmark.language"), false);
  assert.equal(loadLanguagePref(store), "system");
});

test("an unknown stored language means system", () => {
  const store = memoryStore();
  store.map.set("outmark.language", "fr");
  assert.equal(loadLanguagePref(store), "system");
  store.map.set("outmark.language", "system");
  assert.equal(loadLanguagePref(store), "system");
});

test("theme preference defaults to light and round-trips under outmark.theme", () => {
  const store = memoryStore();
  assert.equal(loadThemePref(store), "light");
  assert.equal(loadThemePref(undefined), "light");
  saveThemePref(store, "dark");
  assert.equal(store.map.get("outmark.theme"), "dark");
  assert.equal(loadThemePref(store), "dark");
  saveThemePref(store, "light");
  assert.equal(loadThemePref(store), "light");
  saveThemePref(store, "system");
  assert.equal(store.map.get("outmark.theme"), "system");
  assert.equal(loadThemePref(store), "system");
});

test("an unknown stored theme means light", () => {
  const store = memoryStore();
  store.map.set("outmark.theme", "purple");
  assert.equal(loadThemePref(store), "light");
});

test("a missing or throwing store never throws", () => {
  assert.equal(loadLanguagePref(throwingStore), "system");
  assert.equal(loadThemePref(throwingStore), "light");
  assert.doesNotThrow(() => saveLanguagePref(throwingStore, "en"));
  assert.doesNotThrow(() => saveLanguagePref(throwingStore, "system"));
  assert.doesNotThrow(() => saveThemePref(throwingStore, "dark"));
  assert.doesNotThrow(() => saveThemePref(throwingStore, "system"));
  assert.doesNotThrow(() => saveLanguagePref(undefined, "en"));
  assert.doesNotThrow(() => saveThemePref(undefined, "dark"));
});

test("a chosen language wins over the system", () => {
  assert.equal(resolveLanguage("en", ["es-ES"]), "en");
  assert.equal(resolveLanguage("es", ["en-US"]), "es");
  assert.equal(resolveLanguage("es", []), "es");
});

test("system language: only the first one decides", () => {
  assert.equal(resolveLanguage("system", ["es"]), "es");
  assert.equal(resolveLanguage("system", ["es-ES", "en-US"]), "es");
  assert.equal(resolveLanguage("system", ["ES_mx"]), "es");
  assert.equal(resolveLanguage("system", ["en-US", "es-ES"]), "en");
  assert.equal(resolveLanguage("system", ["fr-FR", "es-ES"]), "en");
  assert.equal(resolveLanguage("system", ["est"]), "en");
  assert.equal(resolveLanguage("system", []), "en");
});

test("isSystemLanguageSupported looks at the first language", () => {
  assert.equal(isSystemLanguageSupported(["es-ES"]), true);
  assert.equal(isSystemLanguageSupported(["EN_us"]), true);
  assert.equal(isSystemLanguageSupported(["en", "fr"]), true);
  assert.equal(isSystemLanguageSupported(["fr-FR", "es"]), false);
  assert.equal(isSystemLanguageSupported(["est"]), false);
  assert.equal(isSystemLanguageSupported([]), false);
});
