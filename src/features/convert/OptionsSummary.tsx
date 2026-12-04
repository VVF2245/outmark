import { Fragment } from "react";
import type { OptionSpec, OptionValue } from "../../shared/ipc";
import { t } from "../../shared/i18n";
import { summarizeOptions } from "../../shared/optionsSummary";
import "./options.css";

interface Props {
  specs: OptionSpec[];
  values: Record<string, OptionValue>;
}

/** Compact line with the options in use ("A4 · Margen 2,2 cm · 11 pt"), next to the title. */
export function OptionsSummary({ specs, values }: Props) {
  const parts = summarizeOptions(specs, values);
  if (parts.length === 0) return null;
  return (
    <span className="conv-summary mono" title={parts.join(" · ")}>
      <span className="sr-only">{t("summary.prefix")} </span>
      {parts.map((part, i) => (
        <Fragment key={i}>
          {i > 0 && (
            <>
              <span className="sr-only">, </span>
              <span className="conv-summary-sep" aria-hidden="true" />
            </>
          )}
          <span className="conv-summary-part">{part}</span>
        </Fragment>
      ))}
    </span>
  );
}
