import { useCallback, useEffect, useRef, useState } from "react";
import { ToolScreen } from "../features/convert/ToolScreen";
import { Home } from "../features/home/Home";
import { JobsScreen } from "../features/jobs/JobsScreen";
import { useJobs } from "../features/jobs/useJobs";
import { useOutputFolder } from "../features/output/useOutputFolder";
import { ShellMenuDialog } from "../features/shellmenu/ShellMenuDialog";
import { useShellMenu } from "../features/shellmenu/useShellMenu";
import { SettingsScreen } from "../features/settings/SettingsScreen";
import { usePreferences } from "../features/settings/usePreferences";
import { activeCounts, markSeen, unseenAlerts } from "../shared/alerts";
import { newDraft, type Draft } from "../shared/drafts";
import { errorMessage } from "../shared/errors";
import { t, tn } from "../shared/i18n";
import {
  appVersion,
  listJobs,
  listTools,
  loadSavedOptions,
  saveSavedOptions,
  onLaunchActions,
  retryJob,
  takeLaunchActions,
  toConversionError,
  type ConversionError,
  type ToolDescriptor,
} from "../shared/ipc";
import { addIncoming, planLaunch, takeIncoming, type IncomingByTool } from "../shared/launch";
import { backTarget, initialNavigation, open, type Screen } from "../shared/navigation";
import { defaultValues, type OptionValues } from "../shared/options";
import { migrateLegacySaved } from "../shared/savedOptions";
import { browserStore } from "../shared/store";
import { AppFooter } from "./AppFooter";
import { AppHeader, type HeaderAlert } from "./AppHeader";
import "./fonts.css";
import "./app.css";

const NOTHING_SEEN: ReadonlySet<string> = new Set();

/** Tool shown by a screen, if it is a tool screen and the tool is in the list. */
function findTool(screen: Screen | null, tools: ToolDescriptor[]): ToolDescriptor | undefined {
  return screen?.name === "tool" ? tools.find((tool) => tool.id === screen.id) : undefined;
}

export default function App() {
  // First of all: it sets the language that every `t()` of this render uses.
  const preferences = usePreferences();
  const [tools, setTools] = useState<ToolDescriptor[]>([]);
  // Right-click menu: shared by the first-launch question and the settings.
  const shellMenu = useShellMenu(tools, preferences.activeLanguage);
  const [navigation, setNavigation] = useState(initialNavigation);
  // kept as data and translated while rendering, so it follows the language
  const [loadError, setLoadError] = useState<ConversionError | null>(null);
  const [version, setVersion] = useState<string | null>(null);
  // Jobs and the output folder live here: every screen shares them, and the job updates
  // arrive whichever screen is open.
  const { jobs, upsert, replaceAll } = useJobs();
  const output = useOutputFolder();
  // One draft per tool, so leaving a screen loses nothing.
  const [drafts, setDrafts] = useState<Record<string, Draft>>({});
  // Whether the advanced settings are unfolded: one choice for all tools, closed on every launch.
  const [advancedOpen, setAdvancedOpen] = useState(false);
  // The default options each tool has saved; null until they are loaded.
  const [saved, setSaved] = useState<Record<string, OptionValues> | null>(null);
  // Only the ids of the batches each tool started last (one per click on Convert, or two when
  // files from the right-click menu go next to their originals): their jobs are read from
  // `jobs`, which is up to date.
  const [lastBatches, setLastBatches] = useState<Record<string, string[]>>({});
  // Ids of the finished jobs the user has had on the Jobs screen.
  const [seen, setSeen] = useState(NOTHING_SEEN);

  useEffect(() => {
    listTools()
      .then(async (list) => {
        setTools(list);
        // values that older versions kept in the browser storage move to the settings file
        await migrateLegacySaved(browserStore(), list.map((tool) => tool.id), saveSavedOptions);
        const entries = await Promise.all(
          list.map(
            async (tool) =>
              // the usual values when the saved ones cannot be read: the tool still works
              [tool.id, await loadSavedOptions(tool.id).catch(() => defaultValues(tool.options))] as const,
          ),
        );
        setSaved(Object.fromEntries(entries));
      })
      .catch((reason) => setLoadError(toConversionError(reason)));
    appVersion()
      .then(setVersion)
      .catch(() => {
        // only shown as information: the app works without it
      });
  }, []);

  /** Saves `values` as the tool's default and reads back what was kept; false when it failed. */
  const saveDefault = useCallback(async (toolId: string, values: OptionValues) => {
    try {
      await saveSavedOptions(toolId, values);
      const now = await loadSavedOptions(toolId);
      setSaved((all) => ({ ...all, [toolId]: now }));
      return true;
    } catch {
      return false;
    }
  }, []);

  const navigate = useCallback((screen: Screen) => setNavigation((now) => open(now, screen)), []);

  /** Queues a new copy of each job (the failed ones); throws the first error if the engine refuses. */
  const retry = useCallback(
    async (ids: string[]) => {
      let firstFailure: unknown;
      let failed = false;
      for (const id of ids) {
        try {
          await retryJob(id);
        } catch (reason) {
          if (!failed) {
            failed = true;
            firstFailure = reason;
          }
        }
      }
      // some retries may have worked even if one failed: always show the real state
      try {
        replaceAll(await listJobs());
      } catch {
        // the job events will bring the list up to date
      }
      if (failed) throw firstFailure;
    },
    [replaceAll],
  );

  // Files the command line left for each tool, until its screen takes them (its draft may not
  // exist yet when they arrive).
  const [incoming, setIncoming] = useState<IncomingByTool>({});
  const deliveries = useRef(0);
  useEffect(() => {
    if (tools.length === 0) return;
    const toolIds = new Set(tools.map((candidate) => candidate.id));
    const apply = () =>
      takeLaunchActions()
        .then((actions) => {
          const plan = planLaunch(actions, toolIds);
          if (Object.keys(plan.files).length > 0) {
            deliveries.current += 1;
            const id = deliveries.current;
            setIncoming((now) => addIncoming(now, plan.files, id));
          }
          if (plan.screen) navigate(plan.screen);
        })
        .catch(() => {
          // nothing pending, or not running inside the desktop app
        });
    let unlisten: (() => void) | undefined;
    let cancelled = false;
    // listen first, then take: an event emitted before the listener existed is covered by the take
    onLaunchActions(apply)
      .then((fn) => {
        if (cancelled) fn();
        else unlisten = fn;
      })
      .catch(() => {
        // no events outside the desktop app
      })
      .then(apply);
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [tools, navigate]);

  const { screen } = navigation;
  const onJobs = screen.name === "jobs";

  // What ends while the Jobs screen is open is seen too.
  useEffect(() => {
    if (onJobs) setSeen((before) => markSeen(jobs, before));
  }, [onJobs, jobs]);

  const tool = findTool(screen, tools);
  const draft = tool && drafts[tool.id];
  const toolSaved = tool && saved ? saved[tool.id] : undefined;
  // The first visit to a tool creates its draft, with the saved default applied once those are
  // loaded. Setting state while rendering makes React render again at once.
  if (tool && toolSaved && !draft) {
    const first = newDraft(tool, toolSaved);
    setDrafts((all) => ({ ...all, [tool.id]: first }));
  }
  const backTool = findTool(backTarget(navigation), tools);
  const active = activeCounts(jobs);
  // On the Jobs screen everything is in view, even before the effect above has run.
  const unseen = onJobs ? { failed: 0, warnings: 0 } : unseenAlerts(jobs, seen);
  const alerts: HeaderAlert[] = [];
  if (unseen.failed > 0) alerts.push({ kind: "error", text: tn("nav.failed", unseen.failed) });
  if (unseen.warnings > 0) alerts.push({ kind: "warning", text: tn("nav.warnings", unseen.warnings) });

  return (
    <div className="app-shell">
      <AppHeader
        screen={screen}
        backTo={backTool ? { id: backTool.id, name: t(backTool.name) } : null}
        activeJobs={active.running + active.queued}
        alerts={alerts}
        onNavigate={navigate}
      />
      {/* The key makes each screen start at the top instead of keeping the scroll of the last one. */}
      <main className="app-main" key={screen.name === "tool" ? `tool-${screen.id}` : screen.name}>
        {loadError && (
          <p className="app-error" role="alert">
            {errorMessage(loadError)}
          </p>
        )}
        {screen.name === "home" && (
          <Home
            tools={tools}
            jobs={jobs}
            onOpenTool={(id) => navigate({ name: "tool", id })}
            onOpenJobs={() => navigate({ name: "jobs" })}
          />
        )}
        {tool && draft && toolSaved && (
          <ToolScreen
            tool={tool}
            draft={draft}
            saved={toolSaved}
            onSaveDefault={(values) => saveDefault(tool.id, values)}
            onDraft={(update) => setDrafts((all) => ({ ...all, [tool.id]: update(all[tool.id]) }))}
            advancedOpen={advancedOpen}
            onToggleAdvanced={() => setAdvancedOpen((now) => !now)}
            output={output}
            lastBatch={jobs.filter((job) => lastBatches[tool.id]?.includes(job.batch))}
            onStarted={(created) => {
              created.forEach(upsert);
              const batches = [...new Set(created.map((job) => job.batch))];
              if (batches.length > 0) setLastBatches((all) => ({ ...all, [tool.id]: batches }));
            }}
            onOpenJobs={() => navigate({ name: "jobs" })}
            onRetry={retry}
            incoming={incoming[tool.id]}
            onIncomingTaken={(id) => setIncoming((now) => takeIncoming(now, tool.id, id))}
          />
        )}
        {screen.name === "jobs" && <JobsScreen jobs={jobs} tools={tools} onReplace={replaceAll} />}
        {screen.name === "settings" && (
          <SettingsScreen preferences={preferences} output={output} shellMenu={shellMenu} version={version} />
        )}
      </main>
      {shellMenu.asking && <ShellMenuDialog menu={shellMenu} />}
      <AppFooter version={version === null ? null : `v${version}`} />
    </div>
  );
}
