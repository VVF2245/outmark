// Text for times and sizes in the chosen language. Pure functions, covered by format.test.ts.
import { currentLanguage, type Language } from "./i18n/index.ts";

/** Local time of day, such as "23:14" (24 hours in both languages). */
export function formatTime(millis: number, language: Language): string {
  return new Intl.DateTimeFormat(language, {
    hour: "2-digit",
    minute: "2-digit",
    hourCycle: "h23",
  }).format(millis);
}

/** File size such as "480 KB" or "2,1 MB" (1 KB = 1024 bytes, as the Windows explorer does). */
export function formatSize(bytes: number, language: Language): string {
  const number = (value: number, digits: number) =>
    new Intl.NumberFormat(language, { maximumFractionDigits: digits }).format(value);
  if (bytes < 1024) return `${number(bytes, 0)} B`;
  const kb = bytes / 1024;
  // 1023.6 KB would be rounded to "1024 KB": it is shown as 1 MB
  if (Math.round(kb) < 1024) return `${number(kb, 0)} KB`;
  return `${number(kb / 1024, 1)} MB`;
}

/** A number in the language of the interface: 2.2 is "2,2" in Spanish. */
export function formatOptionNumber(value: number): string {
  return new Intl.NumberFormat(currentLanguage(), { maximumFractionDigits: 10, useGrouping: false }).format(value);
}
