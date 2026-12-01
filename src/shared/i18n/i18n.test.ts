// Run with `npm test`.
import assert from "node:assert/strict";
import { test } from "node:test";
import { en } from "./en.ts";
import { es } from "./es.ts";
import { currentLanguage, setLanguage, t, tn } from "./index.ts";

function placeholders(text: string): string[] {
  return [...text.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort();
}

test("es and en have exactly the same keys", () => {
  assert.deepEqual(Object.keys(en).sort(), Object.keys(es).sort());
});

test("es and en use the same placeholders in every key", () => {
  for (const key of Object.keys(es)) {
    assert.deepEqual(placeholders(en[key]), placeholders(es[key]), key);
  }
});

test("no value is empty", () => {
  for (const [name, dictionary] of [["es", es], ["en", en]] as const) {
    for (const [key, value] of Object.entries(dictionary)) {
      assert.ok(value.trim().length > 0, `${name}: ${key}`);
    }
  }
});

test("every .one has its .other and the other way round, with the same placeholders", () => {
  for (const [name, dictionary] of [["es", es], ["en", en]] as const) {
    for (const key of Object.keys(dictionary)) {
      const pair = key.endsWith(".one") ? key.slice(0, -4) + ".other" : key.endsWith(".other") ? key.slice(0, -6) + ".one" : null;
      if (pair === null) continue;
      assert.ok(pair in dictionary, `${name}: ${key} has no ${pair}`);
      assert.deepEqual(placeholders(dictionary[pair]), placeholders(dictionary[key]), `${name}: ${key}`);
    }
  }
});

test("language names are the same in both dictionaries", () => {
  assert.equal(es["language.name.es"], "Español");
  assert.equal(en["language.name.es"], "Español");
  assert.equal(es["language.name.en"], "English");
  assert.equal(en["language.name.en"], "English");
});

test("the removed combined help keys are gone", () => {
  for (const key of ["option.mode.help", "option.images.help"]) {
    assert.ok(!(key in es) && !(key in en), key);
  }
});

test("t replaces placeholders, keeps unknown ones and returns unknown keys", () => {
  setLanguage("es");
  try {
    assert.equal(t("nav.active", { n: 3 }), "3 en cola o en marcha");
    assert.equal(t("batch.converting", { done: 1 }), "Convirtiendo 1 de {total}");
    assert.equal(t("no.such.key"), "no.such.key");
  } finally {
    setLanguage("es");
  }
});

test("setLanguage switches the dictionary and currentLanguage reports it", () => {
  const before = currentLanguage();
  try {
    setLanguage("en");
    assert.equal(currentLanguage(), "en");
    assert.equal(t("nav.home"), "Home");
    setLanguage("es");
    assert.equal(currentLanguage(), "es");
    assert.equal(t("nav.home"), "Inicio");
  } finally {
    setLanguage(before);
  }
});

test("tn uses .one for exactly 1 and .other otherwise, and passes n", () => {
  const before = currentLanguage();
  try {
    setLanguage("en");
    assert.equal(tn("batch.files", 1), "1 file");
    assert.equal(tn("batch.files", 0), "0 files");
    assert.equal(tn("batch.files", 2), "2 files");
    setLanguage("es");
    assert.equal(tn("convert.start", 1), "Convertir 1 fichero");
    assert.equal(tn("convert.start", 5), "Convertir 5 ficheros");
    assert.equal(tn("batch.cancelled", 1), "1 cancelado");
    assert.equal(tn("batch.cancelled", 3), "3 cancelados");
    assert.equal(tn("no.such.key", 2), "no.such.key.other");
  } finally {
    setLanguage(before);
  }
});
