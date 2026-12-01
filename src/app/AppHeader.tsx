import type { Screen } from "../shared/navigation";
import { t } from "../shared/i18n";
import { ChevronLeftIcon, GearIcon, HomeIcon, ListIcon } from "../shared/ui/icons";

export interface HeaderAlert {
  kind: "error" | "warning";
  /** Already translated, with its count ("1 error"). */
  text: string;
}

interface Props {
  screen: Screen;
  /** Tool that back opens, with its name already translated, or null to leave the button out. */
  backTo: { id: string; name: string } | null;
  activeJobs: number;
  alerts: HeaderAlert[];
  onNavigate: (screen: Screen) => void;
}

/**
 * Top bar, only for moving around: home, back to the tool, jobs and settings. The window
 * shows the app name and each screen shows its own title, so the bar repeats neither.
 */
export function AppHeader({ screen, backTo, activeJobs, alerts, onNavigate }: Props) {
  const page = (active: boolean) => (active ? ("page" as const) : undefined);

  return (
    <header className="app-header">
      <div className="header-left">
        <button
          type="button"
          className="header-btn"
          onClick={() => onNavigate({ name: "home" })}
          aria-current={page(screen.name === "home")}
        >
          <HomeIcon />
          <span>{t("nav.home")}</span>
        </button>
        {backTo !== null && (
          <button
            type="button"
            className="header-btn header-back"
            onClick={() => onNavigate({ name: "tool", id: backTo.id })}
            aria-label={t("nav.back", { tool: backTo.name })}
          >
            <ChevronLeftIcon />
            <span className="header-back-name">{backTo.name}</span>
          </button>
        )}
      </div>
      <div className="header-right">
        <button
          type="button"
          className="header-btn"
          onClick={() => onNavigate({ name: "jobs" })}
          aria-current={page(screen.name === "jobs")}
        >
          <ListIcon />
          <span>{t("nav.jobs")}</span>
          {activeJobs > 0 && (
            <>
              <span className="count" aria-hidden="true">
                {activeJobs}
              </span>
              <span className="sr-only">{t("nav.active", { n: activeJobs })}</span>
            </>
          )}
        </button>
        <div className="alerts" role="status">
          {alerts.map((alert) => (
            <span key={alert.kind} className={`alert alert-${alert.kind}`}>
              <span className="dot" aria-hidden="true" /> {alert.text}
            </span>
          ))}
        </div>
        <button
          type="button"
          className="header-btn icon-only"
          onClick={() => onNavigate({ name: "settings" })}
          aria-current={page(screen.name === "settings")}
          aria-label={t("nav.settings")}
        >
          <GearIcon />
        </button>
      </div>
    </header>
  );
}
