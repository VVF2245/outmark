import type { Screen } from "../shared/navigation";
import { t } from "../shared/i18n";
import { AppIcon } from "../shared/ui/AppIcon";
import { ChevronLeftIcon, GearIcon, ListIcon } from "../shared/ui/icons";

export interface HeaderAlert {
  kind: "error" | "warning";
  /** Already translated, with its count ("1 error"). */
  text: string;
}

interface Props {
  screen: Screen;
  /** Translated name of the tool, shown after the app name on a tool screen. */
  title: string;
  canGoBack: boolean;
  activeJobs: number;
  alerts: HeaderAlert[];
  onBack: () => void;
  onNavigate: (screen: Screen) => void;
}

function screenName(screen: Screen, title: string): string | null {
  switch (screen.name) {
    case "home":
      return null;
    case "tool":
      return title;
    case "jobs":
      return t("nav.jobs");
    case "settings":
      return t("nav.settings");
  }
}

/** Top bar: back, app name (goes home), current screen, and the jobs and settings buttons. */
export function AppHeader({ screen, title, canGoBack, activeJobs, alerts, onBack, onNavigate }: Props) {
  const name = screenName(screen, title);
  const page = (active: boolean) => (active ? ("page" as const) : undefined);

  return (
    <header className="app-header">
      <div className="header-left">
        <button type="button" className="header-btn icon-only" onClick={onBack} disabled={!canGoBack} aria-label={t("nav.back")}>
          <ChevronLeftIcon />
        </button>
        <button
          type="button"
          className="header-btn brand"
          onClick={() => onNavigate({ name: "home" })}
          aria-current={page(screen.name === "home")}
          title={t("nav.home")}
        >
          <AppIcon size={20} />
          <span className="brand-name">{t("app.title")}</span>
        </button>
        {name !== null && (
          <span className="crumb">
            <span aria-hidden="true">/</span> <span className="crumb-name">{name}</span>
          </span>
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
