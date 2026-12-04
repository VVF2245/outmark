import type { ReactNode } from "react";

interface IconProps {
  size?: number;
  className?: string;
}

/** Decorative 24x24 stroke icon. Accessible names belong on the control that holds it. */
function icon(paths: ReactNode) {
  return function Icon({ size = 16, className }: IconProps) {
    return (
      <svg
        className={className}
        width={size}
        height={size}
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        strokeWidth={1.8}
        strokeLinecap="round"
        strokeLinejoin="round"
        aria-hidden="true"
        focusable="false"
      >
        {paths}
      </svg>
    );
  };
}

export const ChevronLeftIcon = icon(<path d="M15 5l-7 7 7 7" />);
export const ChevronRightIcon = icon(<path d="M9 5l7 7-7 7" />);
export const ChevronDownIcon = icon(<path d="M5 9l7 7 7-7" />);
export const HomeIcon = icon(<path d="M4 11l8-7 8 7M6 9.5V20h4.5v-5.5h3V20H18V9.5" />);
export const ListIcon = icon(<path d="M9 6h11M9 12h11M9 18h11M4 6h.01M4 12h.01M4 18h.01" />);
export const GearIcon = icon(
  <>
    <circle cx="12" cy="12" r="3" />
    <path d="M10.3 5.0L10.5 2.4L13.5 2.4L13.7 5.0L15.7 5.8L17.7 4.2L19.8 6.3L18.2 8.3L19.0 10.3L21.6 10.5L21.6 13.5L19.0 13.7L18.2 15.7L19.8 17.7L17.7 19.8L15.7 18.2L13.7 19.0L13.5 21.6L10.5 21.6L10.3 19.0L8.3 18.2L6.3 19.8L4.2 17.7L5.8 15.7L5.0 13.7L2.4 13.5L2.4 10.5L5.0 10.3L5.8 8.3L4.2 6.3L6.3 4.2L8.3 5.8Z" />
  </>,
);
export const LockIcon = icon(
  <>
    <rect x="5" y="11" width="14" height="9" rx="2" />
    <path d="M8 11V8a4 4 0 018 0v3" />
  </>,
);
export const FolderIcon = icon(<path d="M3 7a2 2 0 012-2h4l2 2h8a2 2 0 012 2v8a2 2 0 01-2 2H5a2 2 0 01-2-2z" />);
export const FileIcon = icon(
  <>
    <path d="M6 3h8l5 5v13H6z" />
    <path d="M14 3v5h5" />
  </>,
);
export const FileLinesIcon = icon(
  <>
    <path d="M6 3h8l5 5v13H6z" />
    <path d="M14 3v5h5M9 13h7M9 17h5" />
  </>,
);
/** Text that can be edited: lines and an arrow. */
export const TextIcon = icon(<path d="M4 6h16M4 12h10M4 18h8M17 14l3 3-3 3" />);
export const XIcon = icon(<path d="M6 6l12 12M18 6L6 18" />);
export const WarningIcon = icon(
  <>
    <path d="M12 3.5l9.5 16.5h-19z" />
    <path d="M12 10v4.5M12 17.5h.01" />
  </>,
);
export const ErrorIcon = icon(
  <>
    <circle cx="12" cy="12" r="9" />
    <path d="M12 7.5v5.5M12 16.5h.01" />
  </>,
);
export const CheckIcon = icon(<path d="M5 12.5l4.5 4.5L19 7.5" />);
export const PlusIcon = icon(<path d="M12 5v14M5 12h14" />);
export const MinusIcon = icon(<path d="M5 12h14" />);
/** Two sliders: the advanced settings. */
export const SlidersIcon = icon(
  <>
    <path d="M4 7h9M17 7h3M4 17h3M11 17h9" />
    <circle cx="15" cy="7" r="2" />
    <circle cx="9" cy="17" r="2" />
  </>,
);
/** Circular arrow: try again. */
export const RetryIcon = icon(<path d="M20 11a8 8 0 10-2.3 5.7M20 4v7h-7" />);
