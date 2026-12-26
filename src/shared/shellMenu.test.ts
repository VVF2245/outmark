// Run with `npm test`.
import assert from "node:assert/strict";
import { test } from "node:test";
import { en } from "./i18n/en.ts";
import { es } from "./i18n/es.ts";
import { shellMenuLabels, shouldAsk, shouldRestore } from "./shellMenu.ts";

const spanish = (key: string) => es[key];
const english = (key: string) => en[key];

test("labels in Spanish for every tool", () => {
  assert.deepEqual(shellMenuLabels(["md_to_pdf", "pdf_to_md", "pdf_to_docx"], spanish), {
    open: "Abrir en OutMark",
    convert: {
      pdf_to_md: "Convertir a Markdown",
      pdf_to_docx: "Convertir a Word",
      md_to_pdf: "Convertir a PDF",
    },
  });
});

test("labels in English for every tool", () => {
  assert.deepEqual(shellMenuLabels(["md_to_pdf", "pdf_to_md", "pdf_to_docx"], english), {
    open: "Open in OutMark",
    convert: {
      pdf_to_md: "Convert to Markdown",
      pdf_to_docx: "Convert to Word",
      md_to_pdf: "Convert to PDF",
    },
  });
});

test("only the tools in the list get a Convert text", () => {
  assert.deepEqual(shellMenuLabels(["md_to_pdf", "other"], english).convert, {
    md_to_pdf: "Convert to PDF",
  });
  assert.deepEqual(shellMenuLabels([], english).convert, {});
});

const status = (over: Partial<Parameters<typeof shouldRestore>[0]>) => ({
  available: true,
  installed: false,
  asked: true,
  restore: false,
  ...over,
});

test("a menu taken away by the uninstaller is put back, only where it is missing", () => {
  assert.equal(shouldRestore(status({ restore: true })), true);
  assert.equal(shouldRestore(status({ restore: true, installed: true })), false);
  assert.equal(shouldRestore(status({ restore: true, available: false })), false);
  assert.equal(shouldRestore(status({})), false);
});

test("the first-launch question waits while the menu is to be put back", () => {
  assert.equal(shouldAsk(status({ asked: false })), true);
  assert.equal(shouldAsk(status({ asked: false, restore: true })), false);
  assert.equal(shouldAsk(status({ asked: false, installed: true })), false);
  assert.equal(shouldAsk(status({})), false);
});
