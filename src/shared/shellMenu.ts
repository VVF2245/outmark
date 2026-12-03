// Texts of the right-click menu entries. Pure (the translator is passed in) so `npm test`
// covers it.
import type { ShellMenuLabels } from "./ipc/index.ts";

/** Tools that have a "Convert…" entry; each one has the key `menu.convert.<id>`. */
const CONVERT_TOOLS = ["pdf_to_md", "md_to_pdf"] as const;

/**
 * The menu texts for the tools in `toolIds`, translated with `translate`. A tool that is not in
 * the list gets no "Convert…" text, so Rust writes no entry for it.
 */
export function shellMenuLabels(
  toolIds: readonly string[],
  translate: (key: string) => string,
): ShellMenuLabels {
  const convert: Record<string, string> = {};
  for (const id of CONVERT_TOOLS) {
    if (toolIds.includes(id)) convert[id] = translate(`menu.convert.${id}`);
  }
  return { open: translate("menu.open"), convert };
}
