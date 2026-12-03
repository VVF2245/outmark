//! Starting OutMark from the command line (the right-click menu): `--convert` runs the saved
//! options in the background, `--open` shows the tool with the files in its list.
//!
//! Explorer starts one process per file. The first process keeps running, the others forward
//! their arguments to it (single-instance), and everything that arrives within a short quiet
//! time becomes one batch per tool.

mod args;
mod collect;
mod plan;
mod report;

use std::sync::Mutex;
use std::time::Duration;

use outmark_core::{ConversionError, ConversionRequest, Job};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindowBuilder};
use tauri_plugin_notification::NotificationExt;

use crate::jobs::JobManager;
use crate::settings::SettingsStore;
use args::{LaunchArgs, Mode};
use collect::{Collector, group};
use report::{
    LANGUAGE_KEY, Poll, Summary, Tracker, language_from_settings, notification_text, summarize,
    validate_language, window_failed_text,
};

/// Label of the one window, as in `tauri.conf.json`.
const MAIN_WINDOW: &str = "main";
/// Event telling the window that `take_launch_actions` has something.
const ACTIONS_EVENT: &str = "launch-actions";
/// How long no request may arrive before the collected ones are started.
const QUIET: Duration = Duration::from_millis(500);
/// How often the background batches are checked.
const POLL_EVERY: Duration = Duration::from_millis(300);
/// Gives the system time to show the last notification before the process ends.
const EXIT_DELAY: Duration = Duration::from_secs(1);

/// What the window must do. The JSON is read by hand-written TypeScript: keep it in step with
/// `LaunchAction` in `src/shared/ipc`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum LaunchAction {
    /// Show the tool and add the files (the window drops those of another type).
    Open { tool_id: String, files: Vec<String> },
    /// Show the Jobs screen.
    Jobs { batches: Vec<String> },
}

/// Managed from the start (before the first second process can arrive).
pub struct LaunchState {
    actions: Mutex<Vec<LaunchAction>>,
    collector: Collector<LaunchArgs>,
    tracker: Mutex<Tracker>,
}

impl LaunchState {
    pub fn new() -> Self {
        Self {
            actions: Mutex::new(Vec::new()),
            collector: Collector::new(QUIET),
            tracker: Mutex::new(Tracker::default()),
        }
    }

    fn queue(&self, actions: impl IntoIterator<Item = LaunchAction>) {
        self.actions.lock().unwrap_or_else(|e| e.into_inner()).extend(actions);
    }

    fn take(&self) -> Vec<LaunchAction> {
        std::mem::take(&mut *self.actions.lock().unwrap_or_else(|e| e.into_inner()))
    }

    fn nothing_pending(&self) -> bool {
        self.actions.lock().unwrap_or_else(|e| e.into_inner()).is_empty()
    }

    fn tracker(&self) -> std::sync::MutexGuard<'_, Tracker> {
        self.tracker.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[tauri::command]
pub fn take_launch_actions(state: State<'_, LaunchState>) -> Vec<LaunchAction> {
    state.take()
}

/// Remembers the language of the window, for the notifications of the background mode.
#[tauri::command]
pub fn set_ui_language(
    settings: State<'_, SettingsStore>,
    language: String,
) -> Result<(), ConversionError> {
    let lang = validate_language(&language)?;
    if settings.read().get(LANGUAGE_KEY).and_then(Value::as_str) == Some(lang.code()) {
        return Ok(());
    }
    settings
        .update(|data| {
            data.insert(LANGUAGE_KEY.to_string(), Value::from(lang.code()));
        })
        .map_err(|e| ConversionError::Internal { message: e.to_string() })
}

/// First-process work of `setup`: starts the collector and feeds it this process' arguments.
/// Creates the window, except for `--convert`.
pub fn start(app: &AppHandle) -> tauri::Result<()> {
    let own = args::from_process();
    let windowless = own.as_ref().is_some_and(|a| a.mode == Mode::Convert);

    let worker = app.clone();
    std::thread::spawn(move || {
        let state = worker.state::<LaunchState>();
        state.collector.run(|requests| flush(&worker, requests))
    });
    if let Some(own) = own {
        app.state::<LaunchState>().collector.push(own);
    }
    if !windowless {
        ensure_main_window(app)?;
    }
    Ok(())
}

/// A second process started: its arguments join the batch, or the window is shown.
pub fn forwarded(app: &AppHandle, argv: Vec<String>, cwd: String) {
    match args::from_forwarded(&argv, &cwd) {
        Some(request) => app.state::<LaunchState>().collector.push(request),
        None => show_main_window(app),
    }
}

/// `true` while the app must not exit although no window is open.
pub fn keep_running(app: &AppHandle) -> bool {
    app.state::<LaunchState>().tracker().is_busy()
}

fn has_window(app: &AppHandle) -> bool {
    app.get_webview_window(MAIN_WINDOW).is_some()
}

/// Creates the window if it is missing, else brings it to the front. Runs on a thread of its
/// own: building a window from the thread that handles events can hang on Windows.
pub fn show_main_window(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        if let Err(e) = ensure_main_window(&app) {
            eprintln!("could not show the window: {e}");
            notify(&app, window_failed_text(language(&app)).to_string());
            let state = app.state::<LaunchState>();
            if !has_window(&app) && !state.tracker().is_busy() {
                app.exit(1);
            }
        }
    });
}

fn ensure_main_window(app: &AppHandle) -> tauri::Result<()> {
    static CREATING: Mutex<()> = Mutex::new(());
    let _guard = CREATING.lock().unwrap_or_else(|e| e.into_inner());
    let window = match app.get_webview_window(MAIN_WINDOW) {
        Some(window) => window,
        None => {
            let config = app
                .config()
                .app
                .windows
                .iter()
                .find(|w| w.label == MAIN_WINDOW)
                .ok_or_else(|| tauri::Error::WindowNotFound)?;
            WebviewWindowBuilder::from_config(app, config)?.build()?
        }
    };
    let _ = window.unminimize();
    let _ = window.show();
    let _ = window.set_focus();
    Ok(())
}

fn notify(app: &AppHandle, body: String) {
    let result = app.notification().builder().title("OutMark").body(body).show();
    if let Err(e) = result {
        eprintln!("could not show the notification: {e}");
    }
}

fn language(app: &AppHandle) -> report::Lang {
    language_from_settings(&app.state::<SettingsStore>().read())
}

/// Starts what a quiet period collected.
fn flush(app: &AppHandle, requests: Vec<LaunchArgs>) {
    let jobs = app.state::<JobManager>();
    let settings = app.state::<SettingsStore>();
    let state = app.state::<LaunchState>();
    let window = has_window(app);
    let mut actions = Vec::new();
    let mut batches: Vec<String> = Vec::new();
    let mut skipped = 0;
    let mut failed_to_start = 0;
    for group in group(requests) {
        let Some(tool) = jobs.tools().into_iter().find(|t| t.id == group.tool_id) else {
            eprintln!("unknown tool on the command line: {}", group.tool_id);
            if group.mode == Mode::Convert {
                skipped += group.files.len();
            }
            continue;
        };
        match group.mode {
            Mode::Open => actions.push(LaunchAction::Open { tool_id: tool.id, files: group.files }),
            Mode::Convert => {
                let (accepted, rest) = plan::split_files(&tool, group.files);
                skipped += rest.len();
                if accepted.is_empty() {
                    continue;
                }
                let count = accepted.len();
                let request = ConversionRequest {
                    tool_id: tool.id.clone(),
                    inputs: accepted,
                    output_dir: None,
                    options: settings.saved_options(&tool),
                };
                match jobs.start(request) {
                    Ok(created) => {
                        for job in created {
                            if !batches.contains(&job.batch) {
                                batches.push(job.batch);
                            }
                        }
                    }
                    Err(e) => {
                        eprintln!("could not start the conversion: {e:?}");
                        failed_to_start += count;
                    }
                }
            }
        }
    }

    if window {
        if !batches.is_empty() {
            actions.push(LaunchAction::Jobs { batches: batches.clone() });
        }
        if skipped + failed_to_start > 0 {
            let summary = Summary { failed: failed_to_start, ..summarize(&[], skipped) };
            notify(app, notification_text(language(app), &summary));
        }
        // said above, once; the batches are tracked so that closing the window lets them end
        (skipped, failed_to_start) = (0, 0);
    }
    if state.tracker().add(batches, skipped, failed_to_start) {
        let watcher = app.clone();
        std::thread::spawn(move || watch(&watcher));
    }
    // Open and Jobs actions need the window; a background batch only when it has problems.
    if !actions.is_empty() {
        state.queue(actions);
        let _ = app.emit(ACTIONS_EVENT, ());
        show_main_window(app);
    } else if nothing_left(app) {
        // no window and nothing to wait for or to show: do not stay alive unseen
        app.exit(0);
    }
}

/// No window, no background work, nothing for a window to take and no request waiting.
fn nothing_left(app: &AppHandle) -> bool {
    let state = app.state::<LaunchState>();
    !has_window(app)
        && !state.tracker().is_busy()
        && state.nothing_pending()
        && state.collector.is_empty()
}

/// [`nothing_left`], and no requests being started right now: they are no longer waiting but
/// their jobs are not tracked yet. For every thread except the one that starts them.
fn is_idle(app: &AppHandle) -> bool {
    !app.state::<LaunchState>().collector.is_flushing() && nothing_left(app)
}

/// Waits for the background batches, then tells the user.
fn watch(app: &AppHandle) {
    let state = app.state::<LaunchState>();
    let jobs = app.state::<JobManager>();
    loop {
        std::thread::sleep(POLL_EVERY);
        // listed with the tracker locked: a batch added after the list was taken would
        // otherwise look finished
        let poll = {
            let mut tracker = state.tracker();
            tracker.poll(&jobs.list())
        };
        if let Poll::Done { batches, jobs, skipped, failed_to_start } = poll {
            finish(app, &jobs, batches, skipped, failed_to_start);
            return;
        }
    }
}

fn finish(
    app: &AppHandle,
    ours: &[Job],
    batches: Vec<String>,
    skipped: usize,
    failed_to_start: usize,
) {
    let state = app.state::<LaunchState>();
    // with a window open the results are in Jobs: only what no job tells about is notified
    if has_window(app) && skipped + failed_to_start == 0 {
        return;
    }
    let mut summary = summarize(ours, skipped);
    // only a job can be looked at in the Jobs screen
    let to_review = summary.has_problems() && !has_window(app);
    summary.failed += failed_to_start;
    notify(app, notification_text(language(app), &summary));

    if to_review {
        state.queue([LaunchAction::Jobs { batches }]);
        let _ = app.emit(ACTIONS_EVENT, ());
        show_main_window(app);
    } else if is_idle(app) {
        std::thread::sleep(EXIT_DELAY);
        // a request may have arrived in the meantime
        if is_idle(app) {
            app.exit(0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launch_action_json_matches_the_contract() {
        let open = LaunchAction::Open { tool_id: "pdf_to_md".into(), files: vec!["a.pdf".into()] };
        assert_eq!(
            serde_json::to_string(&open).unwrap(),
            r#"{"kind":"open","toolId":"pdf_to_md","files":["a.pdf"]}"#
        );
        let jobs = LaunchAction::Jobs { batches: vec!["batch-1".into(), "batch-2".into()] };
        assert_eq!(
            serde_json::to_string(&jobs).unwrap(),
            r#"{"kind":"jobs","batches":["batch-1","batch-2"]}"#
        );
        let back: LaunchAction = serde_json::from_str(r#"{"kind":"jobs","batches":["x"]}"#).unwrap();
        assert_eq!(back, LaunchAction::Jobs { batches: vec!["x".into()] });
    }
}
