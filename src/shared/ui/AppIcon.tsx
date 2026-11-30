interface Props {
  size?: number;
  className?: string;
}

/** The app icon, with the shapes of src-tauri/icons/app-icon.svg. Decorative. */
export function AppIcon({ size = 20, className }: Props) {
  return (
    <svg
      className={className}
      width={size}
      height={size}
      viewBox="0 0 64 64"
      aria-hidden="true"
      focusable="false"
    >
      <rect x="3" y="3" width="58" height="58" rx="14" fill="#EA6A12" />
      <g transform="translate(1.5 2.5)" fill="#A84A0A" stroke="#A84A0A" strokeWidth={5} strokeLinecap="round">
        <path d="M17 11H37L47 21V32H17Z" stroke="none" />
        <path d="M17 40H47M17 47H41M17 54H33" fill="none" />
      </g>
      <path d="M17 11H37L47 21V32H17Z" fill="#FFFFFF" />
      <path d="M37 11V21H47Z" fill="#1E293B" stroke="#1E293B" strokeLinejoin="round" />
      <path d="M17 40H47M17 47H41M17 54H33" fill="none" stroke="#FFFFFF" strokeWidth={5} strokeLinecap="round" />
    </svg>
  );
}
