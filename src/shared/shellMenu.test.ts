// Run with `npm test`.
import assert from "node:assert/strict";
import { test } from "node:test";
import { en } from "./i18n/en.ts";
import { es } from "./i18n/es.ts";
import { shellMenuLabels } from "./shellMenu.ts";

const spanish = (key: string) => es[key];
const english = (key: string) => en[key];

test("labels in Spanish for both tools", () => {
  assert.deepEqual(shellMenuLabels(["pdf_to_md", "md_to_pdf"], spanish), {
    open: "Abrir en OutMark",
    convert: {
      pdf_to_md: "Convertir a Markdown con OutMark",
      md_to_pdf: "Convertir a PDF con OutMark",
    },
  });
});

test("labels in English for both tools", () => {
  assert.deepEqual(shellMenuLabels(["pdf_to_md", "md_to_pdf"], english), {
    open: "Open in OutMark",
    convert: {
      pdf_to_md: "Convert to Markdown with OutMark",
      md_to_pdf: "Convert to PDF with OutMark",
    },
  });
});

test("only the tools in the list get a Convert text", () => {
  assert.deepEqual(shellMenuLabels(["md_to_pdf", "other"], english).convert, {
    md_to_pdf: "Convert to PDF with OutMark",
  });
  assert.deepEqual(shellMenuLabels([], english).convert, {});
});
