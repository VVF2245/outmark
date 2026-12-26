// The only module that talks to the Rust engine (invoke / events / drag and drop / file dialog).
import { invoke } from "@tauri-apps/api/core";
import { getVersion } from "@tauri-apps/api/app";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open } from "@tauri-apps/plugin-dialog";
import type {
  ConversionError,
  ConversionRequest,
  FileInfo,
  Job,
  OptionValue,
  ToolDescriptor,
} from "./types";

export type * from "./types";

export const listTools = () => invoke<ToolDescriptor[]>("list_tools");

export const listJobs = () => invoke<Job[]>("list_jobs");

export const startJobs = (request: ConversionRequest) =>
  invoke<Job[]>("start_jobs", { request });

export const cancelJob = (id: string) => invoke<void>("cancel_job", { id });

/** Cancels every unfinished job of a batch. */
export const cancelBatch = (batch: string) => invoke<void>("cancel_batch", { batch });

/** Queues a new copy of a failed or cancelled job; returns the full list of jobs. */
export const retryJob = (id: string) => invoke<Job[]>("retry_job", { id });

/** Removes the finished jobs; returns the full list of jobs. */
export const clearFinished = () => invoke<Job[]>("clear_finished");

/** The tool's usual option values with the valid saved default ones on top. */
export const loadSavedOptions = (toolId: string) =>
  invoke<Record<string, OptionValue>>("load_saved_options", { toolId });

/** Remembers `values` as the tool's default options; the usual values forget what was saved. */
export const saveSavedOptions = (toolId: string, values: Record<string, OptionValue>) =>
  invoke<void>("save_saved_options", { toolId, values });

/** Called on every job state change. */
export const onJobUpdated = (callback: (job: Job) => void): Promise<UnlistenFn> =>
  listen<Job>("job-updated", (event) => callback(event.payload));

/** Called with the file paths dropped on the window; `hover` tells when files are over it. */
export const onFileDrop = (
  onDrop: (paths: string[]) => void,
  onHover: (hovering: boolean) => void,
): Promise<UnlistenFn> =>
  getCurrentWebview().onDragDropEvent((event) => {
    switch (event.payload.type) {
      case "enter":
      case "over":
        onHover(true);
        break;
      case "leave":
        onHover(false);
        break;
      case "drop":
        onHover(false);
        onDrop(event.payload.paths);
        break;
    }
  });

/**
 * Opens the system file dialog (several files allowed) filtered by `extensions` (lowercase,
 * without the dot) and returns the chosen paths, or an empty list if the user cancelled.
 * `filterName` is the already translated label of the filter.
 */
export async function pickFiles(extensions: string[], filterName: string): Promise<string[]> {
  const chosen = await open({
    multiple: true,
    filters: [{ name: filterName, extensions }],
  });
  return chosen ?? [];
}

/** Downloads folder, or `null` when the system does not know it. */
export const defaultOutputDir = () => invoke<string | null>("default_output_dir");

/** Whether `path` is an existing folder. */
export const folderExists = (path: string) => invoke<boolean>("folder_exists", { path });

/** Size and page count of a file; a field is `null` when it cannot be read. */
export const fileInfo = (path: string) => invoke<FileInfo>("file_info", { path });

/** Version of the app, as written in its configuration. */
export const appVersion = (): Promise<string> => getVersion();

/** Sets the window theme; `null` follows the system. */
export const setWindowTheme = (theme: "light" | "dark" | null): Promise<void> =>
  getCurrentWindow().setTheme(theme);

/** Opens the file manager with the file selected. */
export const revealInFolder = (path: string) => invoke<void>("reveal_in_folder", { path });

/** Opens the system folder dialog; `null` if the user cancelled. */
export async function pickFolder(title: string): Promise<string | null> {
  const chosen = await open({ directory: true, multiple: false, title });
  return chosen ?? null;
}

/**
 * What a launch from the command line asks the window to do. Written by hand: the Rust enum
 * is not exported by ts-rs. `open` shows the tool and adds the files (the window filters them
 * by type); `jobs` shows the Jobs screen.
 */
export type LaunchAction =
  | { kind: "open"; toolId: string; files: string[] }
  | { kind: "jobs"; batches: string[] };

/** Takes (and forgets) the actions the command line left for the window. */
export const takeLaunchActions = () => invoke<LaunchAction[]>("take_launch_actions");

/** Called when new launch actions are waiting; the callback then calls `takeLaunchActions`. */
export const onLaunchActions = (callback: () => void): Promise<UnlistenFn> =>
  listen("launch-actions", () => callback());

/** Tells Rust the language the window shows, so notifications written without it match. */
export const setUiLanguage = (language: "es" | "en") => invoke<void>("set_ui_language", { language });

/** Whether the right-click menu entries can exist here, are in the registry, and were asked about. */
export interface ShellMenuStatus {
  available: boolean;
  installed: boolean;
  asked: boolean;
  /** The uninstaller of a version installed before took the menu away: put it back. */
  restore: boolean;
}

/** Texts of the menu entries, already translated: `convert` is by tool id. */
export interface ShellMenuLabels {
  open: string;
  convert: Record<string, string>;
}

export const shellMenuStatus = () => invoke<ShellMenuStatus>("shell_menu_status");

/** Adds the entries (or points them all at this copy); counts as answering the question. */
export const shellMenuAdd = (labels: ShellMenuLabels) =>
  invoke<ShellMenuStatus>("shell_menu_add", { labels });

/** Changes the texts of the entries that exist (what they run stays) and adds the entries of
 * tools that are new in this version. Without a menu it does nothing. */
export const shellMenuRelabel = (labels: ShellMenuLabels) =>
  invoke<ShellMenuStatus>("shell_menu_relabel", { labels });

export const shellMenuRemove = () => invoke<ShellMenuStatus>("shell_menu_remove");

/** Remembers that the first-launch question was answered "not now". */
export const shellMenuSetAsked = () => invoke<void>("shell_menu_set_asked");

/** Commands reject with the serialized `ConversionError`. */
export function toConversionError(reason: unknown): ConversionError {
  if (typeof reason === "object" && reason !== null && "code" in reason) {
    return reason as ConversionError;
  }
  return { code: "internal", message: String(reason) };
}
