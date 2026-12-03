import { useId, type ReactNode } from "react";
import { t } from "../../shared/i18n";
import type { LanguagePref, ThemePref } from "../../shared/preferences";
import { AppIcon } from "../../shared/ui/AppIcon";
import { ScreenTitle } from "../../shared/ui/ScreenTitle";
import { OutputFolderField } from "../output/OutputFolderField";
import type { OutputFolder } from "../output/useOutputFolder";
import { Segments, type SegmentOption } from "./Segments";
import type { ShellMenu } from "../shellmenu/useShellMenu";
import type { Preferences } from "./usePreferences";
import "./settings.css";

interface Props {
  preferences: Preferences;
  output: OutputFolder;
  shellMenu: ShellMenu;
  /** App version without the "v", such as "0.1.0"; null while unknown. */
  version: string | null;
}

// Fixed facts about the app: not translated.
const LICENSE = "AGPL-3.0";
const COPYRIGHT = "© 2026 Luis Hernández Cuadrado";
const REPOSITORY = "https://github.com/VVF2245/outmark";

interface RowProps {
  label: string;
  help: string;
  children: (ids: { labelId: string; helpId: string }) => ReactNode;
}

/** Label and help on the left, the control on the right. */
function Row({ label, help, children }: RowProps) {
  const id = useId();
  const labelId = `${id}-label`;
  const helpId = `${id}-help`;
  return (
    <div className="set-row">
      <div className="set-info">
        <p className="set-label" id={labelId}>
          {label}
        </p>
        <p className="set-help" id={helpId}>
          {help}
        </p>
      </div>
      <div className="set-control">{children({ labelId, helpId })}</div>
    </div>
  );
}

function Section({ title, children }: { title: string; children: ReactNode }) {
  const id = useId();
  return (
    <section className="set-section" aria-labelledby={id}>
      <h2 className="set-heading" id={id}>
        {title}
      </h2>
      {children}
    </section>
  );
}

export function SettingsScreen({ preferences, output, shellMenu, version }: Props) {
  const { language, theme, activeLanguage, systemLanguageSupported } = preferences;
  const repositoryId = useId();
  const repositoryHelpId = `${repositoryId}-help`;

  const languageOptions: SegmentOption<LanguagePref>[] = [
    { value: "system", label: t("settings.system") },
    { value: "es", label: t("language.name.es"), lang: "es" },
    { value: "en", label: t("language.name.en"), lang: "en" },
  ];
  const themeOptions: SegmentOption<ThemePref>[] = [
    { value: "system", label: t("settings.system") },
    { value: "light", label: t("settings.theme.light") },
    { value: "dark", label: t("settings.theme.dark") },
  ];

  const menuStatus = shellMenu.status;
  const menuError = shellMenu.error();

  const languageName = t(`language.${activeLanguage}`);
  const languageHelp =
    language !== "system"
      ? t("settings.language.chosen")
      : systemLanguageSupported
        ? t("settings.language.system", { language: languageName })
        : t("settings.language.fallback", { language: languageName });

  return (
    <>
      <ScreenTitle title={t("settings.title")} subtitle={t("settings.subtitle")} />
      <div className="set-page">
        <Section title={t("settings.general")}>
          <Row label={t("settings.language")} help={languageHelp}>
            {({ labelId, helpId }) => (
              <Segments
                options={languageOptions}
                value={language}
                onChange={preferences.setLanguage}
                labelledBy={labelId}
                describedBy={helpId}
              />
            )}
          </Row>
        </Section>

        <Section title={t("settings.appearance")}>
          <Row label={t("settings.theme")} help={t("settings.theme.help")}>
            {({ labelId, helpId }) => (
              <Segments
                options={themeOptions}
                value={theme}
                onChange={preferences.setTheme}
                labelledBy={labelId}
                describedBy={helpId}
              />
            )}
          </Row>
        </Section>

        <Section title={t("settings.files")}>
          <Row label={t("settings.output")} help={t("settings.output.help")}>
            {({ labelId, helpId }) => (
              <div role="group" aria-labelledby={labelId} aria-describedby={helpId}>
                <OutputFolderField folder={output} />
              </div>
            )}
          </Row>
        </Section>

        {menuStatus?.available && (
          <Section title={t("settings.menu")}>
            <Row label={t("settings.menu.label")} help={t("settings.menu.help")}>
              {({ labelId, helpId }) => (
                <div role="group" aria-labelledby={labelId} aria-describedby={helpId}>
                  <div className="set-menu">
                    <span className="set-menu-state" role="status">
                      {menuStatus.installed ? t("settings.menu.on") : t("settings.menu.off")}
                    </span>
                    <button
                      type="button"
                      className="btn btn-small"
                      onClick={menuStatus.installed ? shellMenu.remove : shellMenu.add}
                      disabled={shellMenu.busy}
                    >
                      {menuStatus.installed ? t("settings.menu.remove") : t("settings.menu.add")}
                    </button>
                  </div>
                  <div role="alert">
                    {menuError !== null && (
                      <p className="set-menu-error">{`${t("settings.menu.failed")}: ${menuError}`}</p>
                    )}
                  </div>
                </div>
              )}
            </Row>
          </Section>
        )}

        <Section title={t("settings.about")}>
          <div className="set-row">
            <div className="set-app">
              <AppIcon size={40} className="set-app-icon" />
              <div>
                <p className="set-app-name">{t("app.title")}</p>
                <p className="set-help">{t("about.summary")}</p>
              </div>
            </div>
            <dl className="set-facts">
              <dt>{t("about.version")}</dt>
              <dd className="mono">{version ?? "…"}</dd>
              <dt>{t("about.license")}</dt>
              <dd className="mono">{LICENSE}</dd>
              <dt>{t("about.copyright")}</dt>
              <dd>{COPYRIGHT}</dd>
              <dt>
                <label htmlFor={repositoryId}>{t("about.repository")}</label>
              </dt>
              <dd>
                <input
                  id={repositoryId}
                  className="set-repo mono"
                  type="text"
                  readOnly
                  value={REPOSITORY}
                  aria-describedby={repositoryHelpId}
                  onFocus={(event) => event.currentTarget.select()}
                />
                <p className="set-help" id={repositoryHelpId}>
                  {t("about.repository.help")}
                </p>
              </dd>
            </dl>
          </div>
        </Section>
      </div>
    </>
  );
}
