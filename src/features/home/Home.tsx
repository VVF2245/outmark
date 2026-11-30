import type { ComponentType } from "react";
import { t } from "../../shared/i18n";
import type { ToolDescriptor } from "../../shared/ipc";
import { groupByCategory } from "../../shared/tools";
import { ChevronRightIcon, FileIcon, FileLinesIcon } from "../../shared/ui/icons";
import { ScreenTitle } from "../../shared/ui/ScreenTitle";
import "./home.css";

interface Props {
  tools: ToolDescriptor[];
  onOpenTool: (id: string) => void;
}

// Icon by output extension; any other output gets the default, so a new tool needs no UI change.
const ICON_BY_OUTPUT: Record<string, ComponentType<{ size?: number }>> = {
  md: FileLinesIcon,
  markdown: FileLinesIcon,
};

function toolIcon(tool: ToolDescriptor) {
  return ICON_BY_OUTPUT[tool.outputs[0] ?? ""] ?? FileIcon;
}

/** ".md .markdown → .pdf" */
function formatsLabel(tool: ToolDescriptor): string {
  const list = (extensions: string[]) => extensions.map((ext) => `.${ext}`).join(" ");
  return `${list(tool.inputs)} → ${list(tool.outputs)}`;
}

/** Home screen: one band per category and one full-width row per tool. */
export function Home({ tools, onOpenTool }: Props) {
  return (
    <div className="home">
      <ScreenTitle title={t("home.title")} subtitle={t("home.subtitle")} />
      {groupByCategory(tools).map((group) => (
        <section key={group.category} className="home-group" aria-labelledby={`cat-${group.category}`}>
          <h2 id={`cat-${group.category}`} className="home-band">
            {t(`category.${group.category}`)}
          </h2>
          <ul className="tool-rows">
            {group.tools.map((tool) => {
              const Icon = toolIcon(tool);
              return (
                <li key={tool.id}>
                  <button type="button" className="tool-row" onClick={() => onOpenTool(tool.id)}>
                    <span className="tool-icon">
                      <Icon size={18} />
                    </span>
                    <span className="tool-text">
                      <span className="tool-name">{t(tool.name)}</span>
                      <span className="tool-desc">{t(tool.description)}</span>
                    </span>
                    <span className="tool-formats">{formatsLabel(tool)}</span>
                    <ChevronRightIcon className="tool-chevron" />
                  </button>
                </li>
              );
            })}
          </ul>
        </section>
      ))}
    </div>
  );
}
