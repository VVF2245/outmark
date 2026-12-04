/** Drawing of a sheet with a folded orange corner, for the drop zone. Decorative. */
export function SheetIcon({ className }: { className?: string }) {
  return (
    <svg
      className={className}
      width="40"
      height="48"
      viewBox="0 0 40 48"
      fill="none"
      aria-hidden="true"
      focusable="false"
    >
      <path
        d="M4 3h22l10 10v32H4z"
        fill="var(--bg)"
        stroke="var(--control-border)"
        strokeWidth="1.5"
        strokeLinejoin="round"
      />
      <path d="M26 3v10h10z" fill="var(--brand)" stroke="var(--brand)" strokeWidth="1.5" strokeLinejoin="round" />
      <path d="M10 24h20M10 31h20M10 38h13" stroke="var(--line-strong)" strokeWidth="2" strokeLinecap="round" />
    </svg>
  );
}
