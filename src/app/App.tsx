import { useCallback, useEffect, useState } from "react";
import { ToolScreen } from "../features/convert/ToolScreen";
import { Home } from "../features/home/Home";
import { JobList } from "../features/jobs/JobList";
import { useJobs } from "../features/jobs/useJobs";
import { useOutputFolder } from "../features/output/useOutputFolder";
import { newDraft, type Draft } from "../shared/drafts";
import { errorMessage } from "../shared/errors";
import { t } from "../shared/i18n";
import { listTools, toConversionError, type Job, type ToolDescriptor } from "../shared/ipc";
import { back, canGoBack, current, initialHistory, open, type Screen } from "../shared/navigation";
import { ScreenTitle } from "../shared/ui/ScreenTitle";
import { AppFooter } from "./AppFooter";
import { AppHeader } from "./AppHeader";
import "./fonts.css";
import "./app.css";

export default function App() {
  const [tools, setTools] = useState<ToolDescriptor[]>([]);
  const [history, setHistory] = useState(initialHistory);
  const [loadError, setLoadError] = useState<string | null>(null);
  // Jobs live here so their updates arrive whichever screen is open.
  const { jobs, upsert, replaceAll } = useJobs();
  const output = useOutputFolder();
  // One draft and one last batch per tool, so leaving a screen loses nothing.
  const [drafts, setDrafts] = useState<Record<string, Draft>>({});
  const [batches, setBatches] = useState<Record<string, Job[]>>({});

  useEffect(() => {
    listTools()
      .then(setTools)
      .catch((reason) => setLoadError(errorMessage(toConversionError(reason))));
  }, []);

  const navigate = useCallback((screen: Screen) => setHistory((h) => open(h, screen)), []);
  const goBack = useCallback(() => setHistory((h) => back(h)), []);

  const screen = current(history);
  const tool = screen.name === "tool" ? tools.find((candidate) => candidate.id === screen.id) : undefined;
  const activeJobs = jobs.filter(
    (job) => job.status.state === "queued" || job.status.state === "running",
  ).length;

  return (
    <div className="app-shell">
      <AppHeader
        screen={screen}
        title={tool ? t(tool.name) : ""}
        canGoBack={canGoBack(history)}
        activeJobs={activeJobs}
        alerts={[]}
        onBack={goBack}
        onNavigate={navigate}
      />
      <main className="app-main">
        {loadError && <p className="notice screen-body">{loadError}</p>}
        {screen.name === "home" && (
          <Home tools={tools} onOpenTool={(id) => navigate({ name: "tool", id })} />
        )}
        {tool && (
          <ToolScreen
            key={tool.id}
            tool={tool}
            draft={drafts[tool.id] ?? newDraft(tool)}
            onDraft={(update) =>
              setDrafts((all) => ({ ...all, [tool.id]: update(all[tool.id] ?? newDraft(tool)) }))
            }
            output={output}
            lastBatch={batches[tool.id] ?? []}
            onStarted={(created) => {
              created.forEach(upsert);
              setBatches((all) => ({ ...all, [tool.id]: created }));
            }}
            onOpenJobs={() => navigate({ name: "jobs" })}
          />
        )}
        {screen.name === "jobs" && (
          <>
            <ScreenTitle title={t("jobs.title")} subtitle={t("jobs.subtitle")} />
            <div className="screen-body">
              <JobList jobs={jobs} onReplace={replaceAll} />
            </div>
          </>
        )}
        {screen.name === "settings" && (
          <ScreenTitle title={t("settings.title")} subtitle={t("settings.subtitle")} />
        )}
      </main>
      <AppFooter version={null} />
    </div>
  );
}
