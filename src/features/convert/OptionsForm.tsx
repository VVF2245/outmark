import { useLayoutEffect, useRef, useState, type MouseEvent, type ReactNode } from "react";
import type { OptionSpec, OptionValue } from "../../shared/ipc";
import { t } from "../../shared/i18n";
import {
  groupOptions,
  numberText,
  resolveNumber,
  type NumberKind,
  type OptionValues,
} from "../../shared/options";
import { ChevronDownIcon } from "../../shared/ui/icons";

interface Props {
  specs: OptionSpec[];
  values: OptionValues;
  onChange: (key: string, value: OptionValue) => void;
  /** Folded away. The panel stays in the page, so the button that controls it can point at it. */
  hidden: boolean;
  /** Whether the values differ from the saved default. */
  canSave: boolean;
  /** Whether the values differ from the usual ones. */
  canReset: boolean;
  /** Result of saving the values shown now; null when they have not been saved since a change. */
  saveResult: "saved" | "failed" | null;
  onSave: () => void;
  onReset: () => void;
}

const fieldId = (spec: OptionSpec) => `opt-${spec.key}`;
const helpId = (spec: OptionSpec) => `opt-${spec.key}-help`;

/** Help for one option: the one of the selected choice when it has its own, else the option's. */
function helpKey(spec: OptionSpec, values: OptionValues): string | null {
  if (spec.kind.type === "choice") {
    const selected = spec.kind.choices.find((c) => c.value === String(values[spec.key]));
    return selected?.help ?? spec.help;
  }
  return spec.help;
}

/** Number input that keeps what the user types until it loses focus. */
function NumberInput({
  spec,
  kind,
  value,
  describedBy,
  onChange,
}: {
  spec: OptionSpec;
  kind: NumberKind;
  value: number;
  describedBy?: string;
  onChange: (value: number) => void;
}) {
  // null while the field is not being edited: it shows the value
  const [text, setText] = useState<string | null>(null);
  return (
    <input
      id={fieldId(spec)}
      className="conv-input mono"
      type="text"
      inputMode={kind.step % 1 === 0 ? "numeric" : "decimal"}
      autoComplete="off"
      spellCheck={false}
      aria-describedby={describedBy}
      placeholder={kind.zeroLabel !== null ? t(kind.zeroLabel) : undefined}
      value={text ?? numberText(value, kind)}
      // The value is valid at every keystroke, so what is converted never leaves min..max even
      // if the field keeps focus; the typed text itself is only replaced on blur.
      onChange={(e) => {
        setText(e.target.value);
        // an empty field keeps the last value, unless 0 means "not set"
        if (e.target.value.trim() === "" && kind.zeroLabel === null) return;
        onChange(resolveNumber(e.target.value, kind, value));
      }}
      onBlur={() => setText(null)}
    />
  );
}

/** Renders the options of a tool in a side panel; knows nothing about any specific tool. */
export function OptionsForm({
  specs,
  values,
  onChange,
  hidden,
  canSave,
  canReset,
  saveResult,
  onSave,
  onReset,
}: Props) {
  // A button that disables itself would drop the keyboard focus to the page: keep it here.
  const actions = useRef<HTMLDivElement>(null);
  const pressed = useRef<HTMLButtonElement | null>(null);
  useLayoutEffect(() => {
    if (pressed.current?.disabled) actions.current?.focus();
    pressed.current = null;
  });

  function press(event: MouseEvent<HTMLButtonElement>, action: () => void) {
    if (document.activeElement === event.currentTarget) pressed.current = event.currentTarget;
    action();
  }

  if (specs.length === 0) return null;

  /** One control; `boxed` is the compact form inside a group row (label inside the box). */
  function field(spec: OptionSpec, boxed: boolean, describedBy: string | undefined): ReactNode {
    const { kind } = spec;
    const id = fieldId(spec);
    if (kind.type === "choice") {
      return (
        <div className="conv-field" key={spec.key}>
          <label htmlFor={id} className="conv-label">
            {t(spec.label)}
          </label>
          <div className="conv-select">
            <select
              id={id}
              aria-describedby={describedBy}
              value={String(values[spec.key])}
              onChange={(e) => onChange(spec.key, e.target.value)}
            >
              {kind.choices.map((choice) => (
                <option key={choice.value} value={choice.value}>
                  {t(choice.label)}
                </option>
              ))}
            </select>
            <ChevronDownIcon className="conv-chevron" />
          </div>
        </div>
      );
    }
    if (kind.type === "number") {
      const input = (
        <NumberInput
          spec={spec}
          kind={kind}
          value={Number(values[spec.key])}
          describedBy={describedBy}
          onChange={(value) => onChange(spec.key, value)}
        />
      );
      return boxed ? (
        <label className="conv-box" htmlFor={id} key={spec.key}>
          <span className="conv-box-label">{t(spec.label)}</span>
          {input}
        </label>
      ) : (
        <div className="conv-field" key={spec.key}>
          <label htmlFor={id} className="conv-label">
            {t(spec.label)}
          </label>
          <div className="conv-box">{input}</div>
        </div>
      );
    }
    return (
      <div className="conv-bool" key={spec.key}>
        <input
          id={id}
          type="checkbox"
          aria-describedby={describedBy}
          checked={Boolean(values[spec.key])}
          onChange={(e) => onChange(spec.key, e.target.checked)}
        />
        <label htmlFor={id} className="conv-label">
          {t(spec.label)}
        </label>
      </div>
    );
  }

  return (
    <aside id="conv-options" className="conv-options" aria-labelledby="conv-options-title" hidden={hidden}>
      <h2 id="conv-options-title" className="conv-options-title">
        {t("convert.options")}
      </h2>
      <div className="conv-options-body">
        {groupOptions(specs).map((entry) => {
          if (entry.group === null) {
            const spec = entry.specs[0];
            const key = helpKey(spec, values);
            return (
              <div className="conv-option" key={spec.key}>
                {field(spec, false, key ? helpId(spec) : undefined)}
                {key && (
                  <p id={helpId(spec)} className={spec.kind.type === "bool" ? "conv-help conv-help-bool" : "conv-help"}>
                    {t(key)}
                  </p>
                )}
              </div>
            );
          }
          // One row for the group; each help once, however many options share its text.
          const helps: { id: string; text: string }[] = [];
          const describedBy = new Map<string, string>();
          for (const spec of entry.specs) {
            const key = helpKey(spec, values);
            if (!key) continue;
            const text = t(key);
            const known = helps.find((h) => h.text === text);
            if (known) describedBy.set(spec.key, known.id);
            else {
              helps.push({ id: helpId(spec), text });
              describedBy.set(spec.key, helpId(spec));
            }
          }
          return (
            <fieldset className="conv-option conv-group" key={entry.specs[0].key}>
              <legend className="conv-label">{t(entry.group)}</legend>
              <div className="conv-group-row">
                {entry.specs.map((spec) => field(spec, true, describedBy.get(spec.key)))}
              </div>
              {helps.map((help) => (
                <p key={help.id} id={help.id} className="conv-help">
                  {help.text}
                </p>
              ))}
            </fieldset>
          );
        })}
      </div>
      <div className="conv-options-actions" ref={actions} tabIndex={-1}>
        <button
          type="button"
          className="btn"
          disabled={!canSave}
          onClick={(event) => press(event, onSave)}
        >
          {t(saveResult === "saved" ? "convert.savedDefault" : "convert.saveDefault")}
        </button>
        <button
          type="button"
          className="btn-quiet"
          disabled={!canReset}
          onClick={(event) => press(event, onReset)}
        >
          {t("convert.resetUsual")}
        </button>
        {/* Both regions are always there, so what appears in them is announced. */}
        <span className="sr-only" role="status">
          {saveResult === "saved" && t("convert.savedDefault")}
        </span>
        <div className="conv-save-error" role="alert">
          {saveResult === "failed" && t("convert.saveFailed")}
        </div>
      </div>
    </aside>
  );
}
