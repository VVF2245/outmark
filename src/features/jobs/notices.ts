import { errorMessage } from "../../shared/errors";
import { t } from "../../shared/i18n";
import type { ConversionError } from "../../shared/ipc";

/**
 * A message about something the user did. It is stored as data and translated while
 * rendering, so it follows the language.
 */
export type Notice =
  | { kind: "actionFailed"; error: ConversionError }
  | { kind: "revealFailed" }
  | { kind: "copied" }
  | { kind: "copyFailed" };

export function noticeText(notice: Notice): string {
  switch (notice.kind) {
    case "actionFailed":
      return `${t("jobs.actionFailed")}: ${errorMessage(notice.error)}`;
    case "revealFailed":
      return t("output.revealFailed");
    case "copied":
      return t("batch.copied");
    case "copyFailed":
      return t("batch.copyFailed");
  }
}

export function isFailure(notice: Notice): boolean {
  return notice.kind !== "copied";
}
