//! "Convert with OutMark" in the Windows right-click menu.
//!
//! The entries live under `HKCU\Software\Classes\SystemFileAssociations\.<ext>\shell`, one pair
//! (`OutMark.convert`, `OutMark.open`) for every input extension of every tool, so no admin
//! rights are needed and a file type's own default program is not touched. What goes into the
//! registry is decided by the pure functions below (tested); the code that really reads or writes
//! the registry is small, `cfg(windows)` and never called from tests.

use outmark_core::{ConversionError, ToolDescriptor};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

use crate::jobs::JobManager;
use crate::settings::SettingsStore;

/// Key of `options.json` that is `true` once the first-launch question was answered.
const ASKED_KEY: &str = "shellMenuAsked";

/// Where the menu entries of one file extension live, below `HKCU`.
#[cfg_attr(not(windows), allow(dead_code))]
const ASSOCIATIONS: &str = r"Software\Classes\SystemFileAssociations";

/// Where Windows looks up the display name of a program that has no package.
#[cfg_attr(not(windows), allow(dead_code))]
const APP_USER_MODEL_IDS: &str = r"Software\Classes\AppUserModelId";

/// Name shown in notifications.
#[cfg_attr(not(windows), allow(dead_code))]
const DISPLAY_NAME: &str = "OutMark";

/// Longest label the menu accepts, in characters.
#[cfg_attr(not(windows), allow(dead_code))]
const MAX_LABEL_CHARS: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
enum Verb {
    /// Convert the file at once, without opening the window.
    Convert,
    /// Open the window with the file added to the tool.
    Open,
}

impl Verb {
    /// Name of the registry key and of the command-line flag.
    fn name(self) -> &'static str {
        match self {
            Verb::Convert => "convert",
            Verb::Open => "open",
        }
    }
}

/// One menu entry: a key below `HKCU` plus the command it runs.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
struct Entry {
    tool_id: String,
    verb: Verb,
    /// Path of the key, relative to `HKCU`.
    key: String,
    /// Default value of the `command` subkey.
    command: String,
}

/// Texts of the entries, in the language the window shows (the UI owns the translations).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShellMenuLabels {
    /// Label of the "open in OutMark" entries.
    pub open: String,
    /// Label of the "convert" entry, per tool id.
    pub convert: std::collections::BTreeMap<String, String>,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShellMenuStatus {
    /// `false` off Windows: there is no menu to add to.
    pub available: bool,
    pub installed: bool,
    /// The first-launch question was already answered.
    pub asked: bool,
}

/// `"<exe>" --<verb> <tool> "%1"` for convert and open. The exe is always quoted: the install
/// folder may contain spaces. `%1` is the clicked file; Explorer starts one process per file.
#[cfg_attr(not(windows), allow(dead_code))]
fn command_line(exe: &str, verb: Verb, tool_id: &str) -> String {
    format!("\"{exe}\" --{} {tool_id} \"%1\"", verb.name())
}

/// The value of `Icon`: the program's own icon.
#[cfg_attr(not(windows), allow(dead_code))]
fn icon_value(exe: &str) -> String {
    format!("\"{exe}\"")
}

/// A key segment that cannot reach outside its place: letters, digits and a few separators.
#[cfg_attr(not(windows), allow(dead_code))]
fn is_safe_segment(s: &str, extra: &[char]) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || extra.contains(&c))
}

/// Every entry for the tools' input extensions, in a stable order. A tool id or extension that
/// could not be a plain key name is skipped, so a key can never leave its parent.
#[cfg_attr(not(windows), allow(dead_code))]
fn entries(tools: &[ToolDescriptor], exe: &str) -> Vec<Entry> {
    let mut list = Vec::new();
    for tool in tools {
        if !is_safe_segment(&tool.id, &['_', '-']) {
            continue;
        }
        for ext in tool.inputs.iter().filter(|e| is_safe_segment(e, &[])) {
            for verb in [Verb::Convert, Verb::Open] {
                list.push(Entry {
                    tool_id: tool.id.clone(),
                    verb,
                    key: format!(r"{ASSOCIATIONS}\.{ext}\shell\OutMark.{}", verb.name()),
                    command: command_line(exe, verb, &tool.id),
                });
            }
        }
    }
    list
}

/// The menu text of an entry. A tool without a "convert" label gets no entries at all (neither
/// convert nor open): a half-translated menu is worse than a missing one, and the tool would
/// reappear as soon as the UI sends its label.
#[cfg_attr(not(windows), allow(dead_code))]
fn label<'a>(entry: &Entry, labels: &'a ShellMenuLabels) -> Option<&'a str> {
    let convert = labels.convert.get(&entry.tool_id)?;
    match entry.verb {
        Verb::Convert => Some(convert.as_str()),
        Verb::Open => Some(labels.open.as_str()),
    }
}

/// Trims a label from the UI. It becomes registry text, so it must be non-empty, free of control
/// characters and not absurdly long.
#[cfg_attr(not(windows), allow(dead_code))]
fn clean_label(text: &str) -> Result<String, ConversionError> {
    let text = text.trim();
    if text.is_empty() {
        return Err(internal("menu label is empty"));
    }
    if text.chars().count() > MAX_LABEL_CHARS {
        return Err(internal("menu label is too long"));
    }
    if text.chars().any(char::is_control) {
        return Err(internal("menu label has control characters"));
    }
    Ok(text.to_string())
}

/// Key that gives the exe the name "OutMark" in notifications. `None` when the identifier could
/// not be a single plain key name (an empty one would point at the parent key).
#[cfg_attr(not(windows), allow(dead_code))]
fn app_user_model_key(identifier: &str) -> Option<String> {
    is_safe_segment(identifier, &['.', '_', '-']).then(|| format!(r"{APP_USER_MODEL_IDS}\{identifier}"))
}

/// What `add` writes for one entry.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
struct Planned {
    key: String,
    label: String,
    command: String,
    icon: String,
}

/// Everything `add` writes, worked out before the first write: the entries that have a label and
/// the notification key. Any bad label or identifier fails here, with nothing written.
#[cfg_attr(not(windows), allow(dead_code))]
fn plan_add(
    tools: &[ToolDescriptor],
    exe: &str,
    identifier: &str,
    labels: &ShellMenuLabels,
) -> Result<(Vec<Planned>, String), ConversionError> {
    let mut convert = std::collections::BTreeMap::new();
    for (id, text) in &labels.convert {
        convert.insert(id.clone(), clean_label(text)?);
    }
    let cleaned = ShellMenuLabels { open: clean_label(&labels.open)?, convert };
    let aumid = app_user_model_key(identifier).ok_or_else(|| internal("bad app identifier"))?;
    let planned = entries(tools, exe)
        .into_iter()
        .filter_map(|e| {
            let text = label(&e, &cleaned)?.to_string();
            Some(Planned { key: e.key, label: text, command: e.command, icon: icon_value(exe) })
        })
        .collect();
    Ok((planned, aumid))
}

/// Every key that removing the menu deletes: all entries and the notification name. Each one is
/// a leaf below `shell` (or the app's own id), never a parent such as `shell` or `.pdf`.
#[cfg_attr(not(windows), allow(dead_code))]
fn keys_to_remove(tools: &[ToolDescriptor], identifier: &str) -> Result<Vec<String>, ConversionError> {
    let aumid = app_user_model_key(identifier).ok_or_else(|| internal("bad app identifier"))?;
    let mut keys: Vec<String> = entries(tools, "").into_iter().map(|e| e.key).collect();
    keys.push(aumid);
    Ok(keys)
}

/// Whether a stored `command` must be written again: it is missing or points elsewhere (the app
/// was moved or reinstalled). Windows paths ignore case, so a different case alone is no reason.
#[cfg_attr(not(windows), allow(dead_code))]
fn needs_repair(stored: Option<&str>, expected: &str) -> bool {
    stored.is_none_or(|s| !s.eq_ignore_ascii_case(expected))
}

#[cfg(windows)]
mod registry {
    use std::io;

    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};
    use winreg::RegKey;

    use super::*;

    fn hkcu() -> RegKey {
        RegKey::predef(HKEY_CURRENT_USER)
    }

    /// Writes (or overwrites) the planned entries and the notification name. Stops at the first
    /// error; the caller can then call `remove`.
    pub fn add(planned: &[Planned], aumid_key: &str) -> io::Result<()> {
        let hkcu = hkcu();
        for p in planned {
            let (key, _) = hkcu.create_subkey(&p.key)?;
            key.set_value("MUIVerb", &p.label)?;
            key.set_value("Icon", &p.icon)?;
            key.set_value("MultiSelectModel", &"Player")?;
            let (command, _) = key.create_subkey("command")?;
            command.set_value("", &p.command)?;
        }
        let (aumid, _) = hkcu.create_subkey(aumid_key)?;
        aumid.set_value("DisplayName", &DISPLAY_NAME)
    }

    /// Writes the menu texts of the entries that already exist. Nothing is created, and the
    /// command and the icon stay: opening another copy of OutMark must not take the menu over.
    pub fn relabel(planned: &[Planned]) -> io::Result<()> {
        let hkcu = hkcu();
        for p in planned {
            let Ok(key) = hkcu.open_subkey_with_flags(&p.key, KEY_READ | KEY_WRITE) else {
                continue;
            };
            key.set_value("MUIVerb", &p.label)?;
        }
        Ok(())
    }

    /// Deletes the given keys; one that is already gone is fine.
    pub fn remove(keys: &[String]) -> io::Result<()> {
        let hkcu = hkcu();
        for key in keys {
            match hkcu.delete_subkey_all(key) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                _ => {}
            }
        }
        Ok(())
    }

    pub fn installed(tools: &[ToolDescriptor]) -> bool {
        let hkcu = hkcu();
        entries(tools, "").iter().any(|e| hkcu.open_subkey(&e.key).is_ok())
    }

    /// Points the existing entries at `exe` when they point elsewhere. Keeps `MUIVerb`; entries
    /// that do not exist are not created (the user removed the menu or never added it).
    #[cfg_attr(debug_assertions, allow(dead_code))]
    pub fn repair(tools: &[ToolDescriptor], exe: &str) -> io::Result<()> {
        let hkcu = hkcu();
        for entry in entries(tools, exe) {
            let Ok(key) = hkcu.open_subkey_with_flags(&entry.key, KEY_READ | KEY_WRITE) else {
                continue;
            };
            let (command, _) = key.create_subkey("command")?;
            let stored = command.get_value::<String, _>("").ok();
            if needs_repair(stored.as_deref(), &entry.command) {
                command.set_value("", &entry.command)?;
                key.set_value("Icon", &icon_value(exe))?;
            }
        }
        Ok(())
    }
}

#[cfg(not(windows))]
mod registry {
    use super::*;

    pub fn add(_planned: &[Planned], _aumid_key: &str) -> std::io::Result<()> {
        Err(std::io::Error::other("not available"))
    }

    pub fn relabel(_planned: &[Planned]) -> std::io::Result<()> {
        Err(std::io::Error::other("not available"))
    }

    pub fn remove(_keys: &[String]) -> std::io::Result<()> {
        Err(std::io::Error::other("not available"))
    }

    pub fn installed(_tools: &[ToolDescriptor]) -> bool {
        false
    }
}

fn internal(e: impl std::fmt::Display) -> ConversionError {
    ConversionError::Internal { message: e.to_string() }
}

/// The running program's path as text; it goes into the registry values.
fn current_exe() -> Result<String, ConversionError> {
    let path = std::env::current_exe().map_err(internal)?;
    Ok(path.to_string_lossy().into_owned())
}

fn status(jobs: &JobManager, settings: &SettingsStore) -> ShellMenuStatus {
    ShellMenuStatus {
        available: cfg!(windows),
        installed: registry::installed(&jobs.tools()),
        asked: settings.read().get(ASKED_KEY).and_then(|v| v.as_bool()).unwrap_or(false),
    }
}

fn mark_asked(settings: &SettingsStore) -> Result<(), ConversionError> {
    settings.update(|data| data.insert(ASKED_KEY.to_string(), true.into())).map_err(internal)?;
    Ok(())
}

#[tauri::command]
pub fn shell_menu_status(
    jobs: State<'_, JobManager>,
    settings: State<'_, SettingsStore>,
) -> ShellMenuStatus {
    status(&jobs, &settings)
}

/// Adds the entries (or rewrites them all to point at this exe) and records that the question
/// was answered. Only for when the user asks for it.
#[tauri::command]
pub fn shell_menu_add(
    app: AppHandle,
    jobs: State<'_, JobManager>,
    settings: State<'_, SettingsStore>,
    labels: ShellMenuLabels,
) -> Result<ShellMenuStatus, ConversionError> {
    if !cfg!(windows) {
        return Err(internal("not available"));
    }
    let exe = current_exe()?;
    let (planned, aumid) = plan_add(&jobs.tools(), &exe, &app.config().identifier, &labels)?;
    registry::add(&planned, &aumid).map_err(internal)?;
    mark_asked(&settings)?;
    Ok(status(&jobs, &settings))
}

/// Puts the existing entries in the language of the window, without changing what they run.
#[tauri::command]
pub fn shell_menu_relabel(
    app: AppHandle,
    jobs: State<'_, JobManager>,
    settings: State<'_, SettingsStore>,
    labels: ShellMenuLabels,
) -> Result<ShellMenuStatus, ConversionError> {
    if !cfg!(windows) {
        return Err(internal("not available"));
    }
    // the planned commands are not written here, so no exe path is needed
    let (planned, _) = plan_add(&jobs.tools(), "", &app.config().identifier, &labels)?;
    registry::relabel(&planned).map_err(internal)?;
    Ok(status(&jobs, &settings))
}

#[tauri::command]
pub fn shell_menu_remove(
    app: AppHandle,
    jobs: State<'_, JobManager>,
    settings: State<'_, SettingsStore>,
) -> Result<ShellMenuStatus, ConversionError> {
    let keys = keys_to_remove(&jobs.tools(), &app.config().identifier)?;
    registry::remove(&keys).map_err(internal)?;
    Ok(status(&jobs, &settings))
}

#[tauri::command]
pub fn shell_menu_set_asked(settings: State<'_, SettingsStore>) -> Result<(), ConversionError> {
    mark_asked(&settings)
}

/// Called once from `setup`: when the app was moved or reinstalled, the entries still point to
/// the old exe, so they are pointed at this one. Release builds on Windows only: a dev build
/// must not take the entries away from the installed app. Failures are only logged; a broken
/// menu must never stop the app from starting.
pub fn repair_at_startup(app: &AppHandle) {
    #[cfg(all(windows, not(debug_assertions)))]
    {
        use tauri::Manager;
        let result = current_exe()
            .and_then(|exe| registry::repair(&app.state::<JobManager>().tools(), &exe).map_err(internal));
        if let Err(e) = result {
            eprintln!("could not repair the right-click menu: {e}");
        }
    }
    #[cfg(not(all(windows, not(debug_assertions))))]
    let _ = app;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    const EXE: &str = r"C:\Apps\OutMark\OutMark.exe";

    fn tool(id: &str, inputs: &[&str]) -> ToolDescriptor {
        serde_json::from_value(serde_json::json!({
            "id": id,
            "name": "n",
            "description": "d",
            "category": "convert",
            "inputs": inputs,
            "outputs": ["x"],
            "options": []
        }))
        .unwrap()
    }

    fn tools() -> Vec<ToolDescriptor> {
        vec![tool("pdf_to_md", &["pdf"]), tool("md_to_pdf", &["md", "markdown"])]
    }

    fn labels() -> ShellMenuLabels {
        ShellMenuLabels {
            open: "Open in OutMark".into(),
            convert: BTreeMap::from([
                ("pdf_to_md".to_string(), "Convert to Markdown".to_string()),
                ("md_to_pdf".to_string(), "Convert to PDF".to_string()),
            ]),
        }
    }

    #[test]
    fn command_lines_quote_the_exe_and_the_file() {
        assert_eq!(
            command_line(EXE, Verb::Convert, "pdf_to_md"),
            r#""C:\Apps\OutMark\OutMark.exe" --convert pdf_to_md "%1""#
        );
        assert_eq!(
            command_line(EXE, Verb::Open, "md_to_pdf"),
            r#""C:\Apps\OutMark\OutMark.exe" --open md_to_pdf "%1""#
        );
        assert_eq!(icon_value(EXE), r#""C:\Apps\OutMark\OutMark.exe""#);
    }

    #[test]
    fn there_are_two_entries_per_input_extension() {
        let list = entries(&tools(), EXE);
        let keys: Vec<&str> = list.iter().map(|e| e.key.as_str()).collect();
        assert_eq!(
            keys,
            [
                r"Software\Classes\SystemFileAssociations\.pdf\shell\OutMark.convert",
                r"Software\Classes\SystemFileAssociations\.pdf\shell\OutMark.open",
                r"Software\Classes\SystemFileAssociations\.md\shell\OutMark.convert",
                r"Software\Classes\SystemFileAssociations\.md\shell\OutMark.open",
                r"Software\Classes\SystemFileAssociations\.markdown\shell\OutMark.convert",
                r"Software\Classes\SystemFileAssociations\.markdown\shell\OutMark.open",
            ]
        );
        assert_eq!(list[4].command, command_line(EXE, Verb::Convert, "md_to_pdf"));
        assert_eq!(list[5].command, command_line(EXE, Verb::Open, "md_to_pdf"));
    }

    #[test]
    fn labels_come_from_the_ui_per_tool() {
        let list = entries(&tools(), EXE);
        let l = labels();
        assert_eq!(label(&list[0], &l), Some("Convert to Markdown"));
        assert_eq!(label(&list[1], &l), Some("Open in OutMark"));
        assert_eq!(label(&list[2], &l), Some("Convert to PDF"));
    }

    #[test]
    fn a_tool_without_a_convert_label_has_no_entries() {
        let mut l = labels();
        l.convert.remove("md_to_pdf");
        let labelled: Vec<_> =
            entries(&tools(), EXE).into_iter().filter(|e| label(e, &l).is_some()).collect();
        assert_eq!(labelled.len(), 2);
        assert!(labelled.iter().all(|e| e.tool_id == "pdf_to_md"));
    }

    #[test]
    fn removal_covers_every_entry_and_the_notification_name() {
        let keys = keys_to_remove(&tools(), "io.example.outmark").unwrap();
        assert_eq!(keys.len(), 7);
        assert_eq!(keys[6], r"Software\Classes\AppUserModelId\io.example.outmark");
        assert!(keys[..6].iter().all(|k| k.contains(r"\shell\OutMark.")));
    }

    #[test]
    fn removal_never_names_a_parent_key() {
        assert!(keys_to_remove(&tools(), "").is_err());
        assert!(keys_to_remove(&tools(), r"a\b").is_err());
        let odd = vec![tool("pdf_to_md", &["", r"pdf\shell", "pdf"]), tool(r"a\b", &["pdf"])];
        let keys = keys_to_remove(&odd, "io.example.outmark").unwrap();
        assert_eq!(keys.len(), 3);
        assert!(keys[..2].iter().all(|k| k.ends_with(r"\shell\OutMark.convert")
            || k.ends_with(r"\shell\OutMark.open")));
    }

    #[test]
    fn labels_are_trimmed_and_checked() {
        assert_eq!(clean_label("  Open  ").unwrap(), "Open");
        assert!(clean_label("   ").is_err());
        assert!(clean_label("a\nb").is_err());
        assert!(clean_label("a\0b").is_err());
        assert!(clean_label(&"x".repeat(201)).is_err());
        assert!(clean_label(&"x".repeat(200)).is_ok());
    }

    #[test]
    fn the_plan_is_complete_or_fails_before_writing() {
        let (planned, aumid) = plan_add(&tools(), EXE, "io.example.outmark", &labels()).unwrap();
        assert_eq!(planned.len(), 6);
        assert_eq!(aumid, r"Software\Classes\AppUserModelId\io.example.outmark");
        assert_eq!(planned[0].label, "Convert to Markdown");
        assert_eq!(planned[1].label, "Open in OutMark");

        let mut bad = labels();
        bad.convert.insert("md_to_pdf".into(), "x\ny".into());
        assert!(plan_add(&tools(), EXE, "io.example.outmark", &bad).is_err());
        let mut bad = labels();
        bad.open = " ".into();
        assert!(plan_add(&tools(), EXE, "io.example.outmark", &bad).is_err());
        assert!(plan_add(&tools(), EXE, "", &labels()).is_err());
    }

    #[test]
    fn repair_only_when_the_command_differs() {
        let expected = command_line(EXE, Verb::Convert, "pdf_to_md");
        assert!(!needs_repair(Some(&expected), &expected));
        assert!(!needs_repair(Some(&expected.to_uppercase()), &expected));
        let moved = command_line(r"D:\Tools\OutMark.exe", Verb::Convert, "pdf_to_md");
        assert!(needs_repair(Some(&moved), &expected));
        assert!(needs_repair(None, &expected));
    }

    #[test]
    fn the_labels_use_camel_case_json() {
        let l: ShellMenuLabels =
            serde_json::from_str(r#"{"open":"Open","convert":{"pdf_to_md":"Convert"}}"#).unwrap();
        assert_eq!(l.open, "Open");
        let json = serde_json::to_string(&ShellMenuStatus {
            available: true,
            installed: false,
            asked: true,
        })
        .unwrap();
        assert_eq!(json, r#"{"available":true,"installed":false,"asked":true}"#);
    }
}
