import { useEffect, useRef, type ReactNode } from "react";

interface Props {
  title: string;
  subtitle?: string;
  /** Optional picture before the title. */
  icon?: ReactNode;
  /** Optional content aligned to the right of the title. */
  children?: ReactNode;
}

// The first screen is the app start: its title must not take the focus. StrictMode runs
// effects twice on mount, so the flag is cleared in a timer that outlives that replay.
let appStarting = true;

/** Arrows of tool names ("PDF → Markdown") are drawn in the identity orange as a graphic; screen readers get a hidden copy. */
function withArrows(title: string): ReactNode {
  const parts = title.split(/([→↔])/);
  if (parts.length === 1) return title;
  return parts.map((part, index) =>
    part === "→" || part === "↔" ? (
      <span key={index}>
        <span className="screen-title-arrow" aria-hidden="true">
          {part}
        </span>
        <span className="sr-only">{part}</span>
      </span>
    ) : (
      part
    ),
  );
}

/**
 * Title of a screen. The `h1` takes the focus when a screen opens after the first one, so
 * keyboard and screen reader users land on it. Screens are mounted fresh on navigation.
 */
export function ScreenTitle({ title, subtitle, icon, children }: Props) {
  const heading = useRef<HTMLHeadingElement>(null);

  useEffect(() => {
    if (appStarting) {
      setTimeout(() => {
        appStarting = false;
      }, 0);
      return;
    }
    heading.current?.focus();
  }, []);

  return (
    <div className="screen-title">
      {icon}
      <div className="screen-title-text">
        <h1 ref={heading} tabIndex={-1}>
          {withArrows(title)}
        </h1>
        {subtitle && <p className="screen-subtitle">{subtitle}</p>}
      </div>
      {children && <div className="screen-title-extra">{children}</div>}
    </div>
  );
}
