import { t } from "../shared/i18n";
import { LockIcon } from "../shared/ui/icons";

interface Props {
  /** App version such as "v0.1.0"; hidden when null. */
  version: string | null;
}

export function AppFooter({ version }: Props) {
  return (
    <footer className="app-footer">
      <span className="footer-local">
        <LockIcon size={13} />
        <span>{t("app.local")}</span>
      </span>
      {version !== null && <span className="footer-version">{version}</span>}
    </footer>
  );
}
