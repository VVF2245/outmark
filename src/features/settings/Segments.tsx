import { useId } from "react";

export interface SegmentOption<T extends string> {
  value: T;
  label: string;
  /** Language of the label when it differs from the page's, so screen readers say it right. */
  lang?: string;
}

interface Props<T extends string> {
  options: readonly SegmentOption<T>[];
  value: T;
  onChange: (value: T) => void;
  /** Id of the element that names the group. */
  labelledBy: string;
  /** Id of the element that describes the group. */
  describedBy?: string;
}

/**
 * A segmented control: a native radio group, so the arrow keys, Tab and screen readers work
 * without extra code. The inputs are visually hidden but stay focusable.
 */
export function Segments<T extends string>({ options, value, onChange, labelledBy, describedBy }: Props<T>) {
  const name = useId();
  return (
    <div className="seg" role="radiogroup" aria-labelledby={labelledBy} aria-describedby={describedBy}>
      {options.map((option) => (
        <label key={option.value} className="seg-option">
          <input
            type="radio"
            className="seg-input"
            name={name}
            value={option.value}
            checked={option.value === value}
            onChange={() => onChange(option.value)}
          />
          {/* data-label reserves the bold width (see settings.css); the copy is hidden from readers */}
          <span className="seg-text" data-label={option.label} lang={option.lang}>
            {option.label}
          </span>
        </label>
      ))}
    </div>
  );
}
