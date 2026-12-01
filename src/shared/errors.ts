import type { ConversionError } from "./ipc/bindings/ConversionError.ts";
import { t } from "./i18n/index.ts";

/** Translates an engine error. Call it while rendering, so it follows the language. */
export function errorMessage(error: ConversionError): string {
  const { code, ...params } = error;
  return t(`error.${code}`, params as Record<string, string>);
}
