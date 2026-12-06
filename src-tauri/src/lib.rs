//! Tauri shell: thin commands over [`jobs::JobManager`], and the composition root.

mod jobs;
mod launch;
mod reveal;
mod settings;
mod shell_menu;

use std::collections::BTreeMap;
use std::sync::Arc;

use outmark_core::{ConversionError, ConversionRequest, FileInfo, Job, OptionValue, ToolDescriptor};
use outmark_tools::{Registry, ToolsConfig};
use tauri::{AppHandle, Emitter, Manager, State};

use jobs::{JobManager, JobSink};

/// Name of the event carrying every job state change (payload: `Job`).
const JOB_EVENT: &str = "job-updated";

struct TauriSink(AppHandle);

impl JobSink for TauriSink {
    fn updated(&self, job: &Job) {
        // The window may be closing; a lost UI update is not an error.
        let _ = self.0.emit(JOB_EVENT, job);
    }
}

#[tauri::command]
fn list_tools(jobs: State<'_, JobManager>) -> Vec<ToolDescriptor> {
    jobs.tools()
}

#[tauri::command]
fn list_jobs(jobs: State<'_, JobManager>) -> Vec<Job> {
    jobs.list()
}

#[tauri::command]
fn start_jobs(
    jobs: State<'_, JobManager>,
    request: ConversionRequest,
) -> Result<Vec<Job>, ConversionError> {
    jobs.start(request)
}

#[tauri::command]
fn cancel_job(jobs: State<'_, JobManager>, id: String) {
    jobs.cancel(&id);
}

#[tauri::command]
fn cancel_batch(jobs: State<'_, JobManager>, batch: String) {
    jobs.cancel_batch(&batch);
}

#[tauri::command]
fn retry_job(jobs: State<'_, JobManager>, id: String) -> Result<Vec<Job>, ConversionError> {
    jobs.retry(&id)
}

#[tauri::command]
fn clear_finished(jobs: State<'_, JobManager>) -> Vec<Job> {
    jobs.clear_finished()
}

/// The user's Downloads folder, where results go unless another one is chosen. `None` when
/// the system does not know it: the window then says that results go next to the originals.
#[tauri::command]
fn default_output_dir(app: AppHandle) -> Option<String> {
    app.path().download_dir().ok().map(|p| p.to_string_lossy().into_owned())
}

/// Opens the file manager with `path` selected. Only results of this session's jobs.
#[tauri::command]
fn reveal_in_folder(jobs: State<'_, JobManager>, path: String) -> Result<(), ConversionError> {
    reveal::reveal(&path, &jobs.list())
}

/// Whether `path` is an existing folder (a remembered destination may be gone).
#[tauri::command]
fn folder_exists(path: String) -> bool {
    std::path::Path::new(&path).is_dir()
}

/// Size and page count of an input file; what cannot be read is `None`. `async` runs it on
/// a worker thread: a sync command would block the main thread while PDFium is busy.
#[tauri::command(async)]
fn file_info(config: State<'_, ToolsConfig>, path: String) -> FileInfo {
    outmark_tools::file_info(std::path::Path::new(&path), &config)
}

/// The tool with this id, or an internal error for an id the app does not have.
fn find_tool(jobs: &JobManager, tool_id: &str) -> Result<ToolDescriptor, ConversionError> {
    jobs.tools().into_iter().find(|tool| tool.id == tool_id).ok_or_else(|| {
        ConversionError::Internal { message: format!("unknown tool: {tool_id}") }
    })
}

/// The tool's usual option values with the valid saved default ones on top.
#[tauri::command]
fn load_saved_options(
    jobs: State<'_, JobManager>,
    settings: State<'_, settings::SettingsStore>,
    tool_id: String,
) -> Result<BTreeMap<String, OptionValue>, ConversionError> {
    Ok(settings.saved_options(&find_tool(&jobs, &tool_id)?))
}

/// Remembers `values` as the tool's default options (or forgets them when they are the usual ones).
#[tauri::command]
fn save_saved_options(
    jobs: State<'_, JobManager>,
    settings: State<'_, settings::SettingsStore>,
    tool_id: String,
    values: BTreeMap<String, OptionValue>,
) -> Result<(), ConversionError> {
    let tool = find_tool(&jobs, &tool_id)?;
    settings
        .save_options(&tool, &values)
        .map_err(|e| ConversionError::Internal { message: e.to_string() })
}

/// Where the tools look for the PDFium library: the packaged resource folder of the app
/// first, then the usual places next to the executable (see `ToolsConfig::new`).
fn tools_config(app: &AppHandle) -> ToolsConfig {
    let mut folders = Vec::new();
    if let Ok(resources) = app.path().resource_dir() {
        folders.push(resources.join("pdfium"));
        folders.push(resources);
    }
    // `npm run tauri dev`: use the library `scripts/get-pdfium` downloaded into the repo.
    #[cfg(debug_assertions)]
    {
        let downloads = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../pdfium");
        folders.push(downloads.join("win-x64/bin"));
        folders.push(downloads.join("mac-univ/lib"));
    }
    ToolsConfig::new(folders)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let context = tauri::generate_context!();
    // The uninstaller runs the program once with this flag. Handled before Tauri starts, so it
    // is never handed over to a copy of OutMark that is open.
    if std::env::args_os().nth(1).is_some_and(|arg| arg == shell_menu::UNINSTALL_FLAG) {
        if let Err(e) = shell_menu::uninstall_cleanup(&context.config().identifier) {
            eprintln!("could not remove the right-click menu: {e}");
            std::process::exit(1);
        }
        return;
    }
    let builder = tauri::Builder::default();
    // First plugin: a second process hands its arguments over and ends.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, argv, cwd| {
        launch::forwarded(app, argv, cwd);
    }));
    let app = builder
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(launch::LaunchState::new())
        .setup(|app| {
            let sink = Arc::new(TauriSink(app.handle().clone()));
            let config = tools_config(app.handle());
            app.manage(JobManager::new(Registry::new(&config), sink));
            app.manage(config);
            app.manage(settings::SettingsStore::in_dir(&app.path().app_config_dir()?));
            shell_menu::repair_at_startup(app.handle());
            launch::start(app.handle())?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_tools,
            list_jobs,
            start_jobs,
            cancel_job,
            cancel_batch,
            retry_job,
            clear_finished,
            default_output_dir,
            reveal_in_folder,
            folder_exists,
            file_info,
            load_saved_options,
            save_saved_options,
            launch::take_launch_actions,
            launch::set_ui_language,
            shell_menu::shell_menu_status,
            shell_menu::shell_menu_add,
            shell_menu::shell_menu_relabel,
            shell_menu::shell_menu_remove,
            shell_menu::shell_menu_set_asked
        ])
        .build(context)
        .expect("error while building tauri application");

    app.run(|app, event| {
        // The last window closed while a background conversion still runs: let it finish.
        if let tauri::RunEvent::ExitRequested { code: None, api, .. } = event
            && launch::keep_running(app)
        {
            api.prevent_exit();
        }
    });
}
