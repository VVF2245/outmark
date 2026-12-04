import { currentLanguage, t, tn } from "../../shared/i18n";
import { formatTime } from "../../shared/format";
import type { Job, ToolDescriptor } from "../../shared/ipc";
import { summarize } from "../../shared/batch";
import { recentBatches } from "../../shared/recent";
import { groupByCategory } from "../../shared/tools";
import { AppIcon } from "../../shared/ui/AppIcon";
import { BatchCounts } from "../../shared/ui/BatchCounts";
import { ChevronRightIcon } from "../../shared/ui/icons";
import { DocIcon } from "../../shared/ui/DocIcon";
import { ScreenTitle } from "../../shared/ui/ScreenTitle";
import "./home.css";

interface Props {
  tools: ToolDescriptor[];
  /** Every job of this session (they are not kept after closing the app). */
  jobs: Job[];
  onOpenTool: (id: string) => void;
  onOpenJobs: () => void;
}

/** Input sheet behind, output sheet offset down and right: generic for any tool. */
function ToolIcon() {
  return (
    <span className="tool-icon" aria-hidden="true">
      <DocIcon size={18} className="tool-icon-in" />
      <DocIcon size={18} className="tool-icon-out" />
    </span>
  );
}

/** ".md" ".markdown" → ".pdf", each extension in its own tag. The arrow is decoration; the
 * word "to" is for screen readers. */
function Formats({ tool }: { tool: ToolDescriptor }) {
  const tags = (extensions: string[]) =>
    extensions.map((ext) => (
      <span key={ext} className="ext">
        .{ext}
      </span>
    ));
  return (
    <span className="tool-formats">
      {tags(tool.inputs)}
      <span className="tool-arrow" aria-hidden="true">
        →
      </span>
      <span className="sr-only">{t("home.to")}</span>
      {tags(tool.outputs)}
    </span>
  );
}

/** Home screen: the logo, one band per category and one full-width row per tool, then the
 * latest batches of this session when there are any. */
export function Home({ tools, jobs, onOpenTool, onOpenJobs }: Props) {
  const recent = recentBatches(jobs);

  return (
    <div className="home">
      <ScreenTitle
        title={t("app.title")}
        subtitle={t("home.subtitle")}
        icon={<AppIcon size={56} className="home-logo" />}
      />
      {groupByCategory(tools).map((group) => (
        <section key={group.category} className="home-group" aria-labelledby={`cat-${group.category}`}>
          <h2 id={`cat-${group.category}`} className="home-band">
            {t(`category.${group.category}`)}
          </h2>
          <ul className="tool-rows">
            {group.tools.map((tool) => (
              <li key={tool.id}>
                <button type="button" className="tool-row" onClick={() => onOpenTool(tool.id)}>
                  <ToolIcon />
                  <span className="tool-text">
                    <span className="tool-name">{t(tool.name)}</span>
                    <span className="tool-desc">{t(tool.description)}</span>
                  </span>
                  <Formats tool={tool} />
                  <ChevronRightIcon className="tool-chevron" />
                </button>
              </li>
            ))}
          </ul>
        </section>
      ))}
      {recent.length > 0 && (
        <section className="home-group" aria-labelledby="home-recent">
          <div className="home-band home-band-split">
            <h2 id="home-recent" className="home-band-title">
              {t("home.recent")}
            </h2>
            <button type="button" className="btn-quiet home-all" onClick={onOpenJobs}>
              {t("home.viewAll")}
              <ChevronRightIcon size={14} />
            </button>
          </div>
          <ul className="tool-rows">
            {recent.map(({ batch, toolId, jobs: group }) => {
              const tool = tools.find((candidate) => candidate.id === toolId);
              const summary = summarize(batch, group);
              return (
                <li key={batch}>
                  <button type="button" className="tool-row recent-row" onClick={onOpenJobs}>
                    <span className="recent-name">{tool ? t(tool.name) : toolId}</span>
                    <span className="recent-meta">
                      <span>{tn("batch.files", summary.total)}</span>
                      <span className="recent-time">{formatTime(group[0].createdAt, currentLanguage())}</span>
                    </span>
                    <span className="recent-state">
                      {summary.finished ? (
                        <BatchCounts summary={summary} />
                      ) : (
                        t("batch.converting", { done: summary.terminated, total: summary.total })
                      )}
                    </span>
                    <ChevronRightIcon className="tool-chevron" />
                  </button>
                </li>
              );
            })}
          </ul>
        </section>
      )}
    </div>
  );
}
