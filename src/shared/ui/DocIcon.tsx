interface Props {
  size?: number;
  className?: string;
}

/**
 * A sheet with the folded orange corner of the app icon: the document mark of OutMark.
 * Used for files and tools. The fold is the identity orange; the sheet follows the theme.
 * Decorative.
 */
export function DocIcon({ size = 18, className }: Props) {
  return (
    <svg
      className={className}
      width={size}
      height={Math.round((size * 34) / 28)}
      viewBox="0 0 28 34"
      aria-hidden="true"
      focusable="false"
    >
      <path
        d="M2 1.5h16l8 8v23H2z"
        fill="var(--bg)"
        stroke="var(--control-border)"
        strokeWidth="1.4"
        strokeLinejoin="round"
      />
      <path d="M18 1.5v8h8z" fill="var(--brand)" stroke="var(--brand)" strokeWidth="1.4" strokeLinejoin="round" />
    </svg>
  );
}
