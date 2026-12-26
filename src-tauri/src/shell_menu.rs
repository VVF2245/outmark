//! The "OutMark" submenu of the Windows right-click menu.
//!
//! Every input extension of the tools gets one key,
//! `HKCU\Software\Classes\SystemFileAssociations\.<ext>\shell\OutMark`, which opens a submenu:
//! "Open in OutMark" first, then one "Convert…" for each tool that takes that extension. No
//! admin rights are needed and a file type's own default program is not touched. What goes into the
//! registry is decided by the functions below, tested with a registry in memory ([`Keys`]); the
//! code that really reads or writes it ([`Hkcu`]) is small and never called from tests.

use std::io;
use std::path::PathBuf;

use outmark_core::{ConversionError, ToolDescriptor};
use outmark_tools::{Registry, ToolsConfig};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

use crate::jobs::JobManager;
use crate::settings::SettingsStore;

/// Key of `options.json` that is `true` once the first-launch question was answered.
const ASKED_KEY: &str = "shellMenuAsked";

/// Key of `options.json` that is `true` when the uninstaller took the menu away. Installing a
/// new version over the old one uninstalls the old one first, so the next start puts it back.
const RESTORE_KEY: &str = "shellMenuRestore";

/// The flag the uninstaller runs the program with, before it deletes it (see
/// [`uninstall_cleanup`]). `src-tauri/windows/installer-hooks.nsh` writes it too: change both.
pub const UNINSTALL_FLAG: &str = "--uninstall-cleanup";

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
    /// Name of the command-line flag.
    fn name(self) -> &'static str {
        match self {
            Verb::Convert => "convert",
            Verb::Open => "open",
        }
    }
}

/// One entry of the submenu: a key below `HKCU` plus the command it runs.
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
    /// Label of the "open in OutMark" entry.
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
    /// The uninstaller of a version installed before took the menu away: put it back.
    pub restore: bool,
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

/// The input extensions of the tools, each once with the tools that take it, in a stable order.
/// A tool id or extension that could not be a plain key name is skipped, so a key can never
/// leave its parent.
#[cfg_attr(not(windows), allow(dead_code))]
fn extensions(tools: &[ToolDescriptor]) -> Vec<(&str, Vec<&str>)> {
    let mut list: Vec<(&str, Vec<&str>)> = Vec::new();
    for tool in tools {
        if !is_safe_segment(&tool.id, &['_', '-']) {
            continue;
        }
        for ext in tool.inputs.iter().filter(|e| is_safe_segment(e, &[])) {
            match list.iter_mut().find(|(known, _)| known == ext) {
                Some((_, ids)) => ids.push(&tool.id),
                None => list.push((ext, vec![&tool.id])),
            }
        }
    }
    list
}

/// The key of an extension's "OutMark" submenu: everything the menu writes for it is inside.
#[cfg_attr(not(windows), allow(dead_code))]
fn submenu_key(ext: &str) -> String {
    format!(r"{ASSOCIATIONS}\.{ext}\shell\OutMark")
}

/// The entries of every submenu. Explorer lists them by key name, hence the numbers: "open"
/// (with the first tool of the extension) goes on top.
#[cfg_attr(not(windows), allow(dead_code))]
fn entries(tools: &[ToolDescriptor], exe: &str) -> Vec<Entry> {
    let mut list = Vec::new();
    for (ext, ids) in extensions(tools) {
        let parent = submenu_key(ext);
        let mut push = |name: String, verb: Verb, id: &str| {
            list.push(Entry {
                tool_id: id.to_string(),
                verb,
                key: format!(r"{parent}\shell\{name}"),
                command: command_line(exe, verb, id),
            });
        };
        push("01open".to_string(), Verb::Open, ids[0]);
        for id in &ids {
            push(format!("02convert.{id}"), Verb::Convert, id);
        }
    }
    list
}

/// The menu text of an entry.
#[cfg_attr(not(windows), allow(dead_code))]
fn label<'a>(entry: &Entry, labels: &'a ShellMenuLabels) -> Option<&'a str> {
    match entry.verb {
        Verb::Convert => labels.convert.get(&entry.tool_id).map(String::as_str),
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
}

/// Everything `add` writes, worked out before the first write.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
struct Plan {
    /// The submenu keys, one per extension.
    parents: Vec<String>,
    entries: Vec<Planned>,
    icon: String,
    aumid_key: String,
}

/// Any bad label or identifier fails here, with nothing written. A tool without a "convert"
/// label is left out whole (no "open" either): a half-translated menu is worse than a missing
/// one, and the tool reappears as soon as the UI sends its label.
#[cfg_attr(not(windows), allow(dead_code))]
fn plan_add(
    tools: &[ToolDescriptor],
    exe: &str,
    identifier: &str,
    labels: &ShellMenuLabels,
) -> Result<Plan, ConversionError> {
    let mut convert = std::collections::BTreeMap::new();
    for (id, text) in &labels.convert {
        convert.insert(id.clone(), clean_label(text)?);
    }
    let cleaned = ShellMenuLabels { open: clean_label(&labels.open)?, convert };
    let aumid_key = app_user_model_key(identifier).ok_or_else(|| internal("bad app identifier"))?;
    let labelled: Vec<ToolDescriptor> =
        tools.iter().filter(|t| cleaned.convert.contains_key(&t.id)).cloned().collect();
    let parents = extensions(&labelled).into_iter().map(|(ext, _)| submenu_key(ext)).collect();
    let planned = entries(&labelled, exe)
        .into_iter()
        .filter_map(|e| {
            let text = label(&e, &cleaned)?.to_string();
            Some(Planned { key: e.key, label: text, command: e.command })
        })
        .collect();
    Ok(Plan { parents, entries: planned, icon: icon_value(exe), aumid_key })
}

/// The part of `plan` that is not in the registry yet: what a new version brings (a new tool, or
/// one for a new extension) to a menu that was added by an older one.
#[cfg_attr(not(windows), allow(dead_code))]
fn missing(plan: &Plan, exists: impl Fn(&str) -> bool) -> Plan {
    Plan {
        parents: plan.parents.iter().filter(|key| !exists(key)).cloned().collect(),
        entries: plan.entries.iter().filter(|entry| !exists(&entry.key)).cloned().collect(),
        ..plan.clone()
    }
}

/// Every key that removing the menu deletes: each submenu with what is inside, and the
/// notification name. Each one is OutMark's own key below `shell` (or the app's own id), never
/// a parent such as `shell` or `.pdf`.
#[cfg_attr(not(windows), allow(dead_code))]
fn keys_to_remove(tools: &[ToolDescriptor], identifier: &str) -> Result<Vec<String>, ConversionError> {
    let aumid = app_user_model_key(identifier).ok_or_else(|| internal("bad app identifier"))?;
    let mut keys: Vec<String> =
        extensions(tools).into_iter().map(|(ext, _)| submenu_key(ext)).collect();
    keys.push(aumid);
    Ok(keys)
}

/// Whether a stored `command` must be written again: it is missing or points elsewhere (the app
/// was moved or reinstalled). Windows paths ignore case, so a different case alone is no reason.
#[cfg_attr(not(windows), allow(dead_code))]
fn needs_repair(stored: Option<&str>, expected: &str) -> bool {
    stored.is_none_or(|s| !s.eq_ignore_ascii_case(expected))
}

/// Whether a stored `command` is this program's: the one the menu writes for it.
#[cfg_attr(not(windows), allow(dead_code))]
fn runs_here(stored: Option<&str>, expected: &str) -> bool {
    stored.is_some() && !needs_repair(stored, expected)
}

/// The keys below `HKCU`, by path. The tests use one in memory.
trait Keys {
    fn exists(&self, key: &str) -> bool;
    /// A text value, or `None` when the key or the value is missing. `""` is the default value.
    fn get(&self, key: &str, name: &str) -> Option<String>;
    /// Writes a text value, creating the key if needed.
    fn set(&self, key: &str, name: &str, value: &str) -> io::Result<()>;
    /// Deletes a key with everything inside; one that is already gone is fine.
    fn delete(&self, key: &str) -> io::Result<()>;
}

/// The real registry.
struct Hkcu;

#[cfg(windows)]
impl Keys for Hkcu {
    fn exists(&self, key: &str) -> bool {
        hkcu().open_subkey(key).is_ok()
    }

    fn get(&self, key: &str, name: &str) -> Option<String> {
        hkcu().open_subkey(key).and_then(|key| key.get_value(name)).ok()
    }

    fn set(&self, key: &str, name: &str, value: &str) -> io::Result<()> {
        let (key, _) = hkcu().create_subkey(key)?;
        key.set_value(name, &value)
    }

    fn delete(&self, key: &str) -> io::Result<()> {
        match hkcu().delete_subkey_all(key) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}

#[cfg(windows)]
fn hkcu() -> winreg::RegKey {
    winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
}

#[cfg(not(windows))]
impl Keys for Hkcu {
    fn exists(&self, _key: &str) -> bool {
        false
    }

    fn get(&self, _key: &str, _name: &str) -> Option<String> {
        None
    }

    fn set(&self, _key: &str, _name: &str, _value: &str) -> io::Result<()> {
        Err(io::Error::other("not available"))
    }

    fn delete(&self, _key: &str) -> io::Result<()> {
        Err(io::Error::other("not available"))
    }
}

/// What is done to the menu in the registry.
mod registry {
    use super::*;

    /// Writes the planned submenus and the notification name; a submenu that was there is
    /// replaced whole. On an error the submenus are deleted again, so a half-written one is
    /// neither shown nor counted as installed, and the first error is returned.
    pub fn add(keys: &impl Keys, plan: &Plan) -> io::Result<()> {
        remove(keys, &plan.parents)?;
        write(keys, plan).inspect_err(|_| {
            let _ = remove(keys, &plan.parents);
        })
    }

    fn write(keys: &impl Keys, plan: &Plan) -> io::Result<()> {
        for parent in &plan.parents {
            keys.set(parent, "MUIVerb", DISPLAY_NAME)?;
            keys.set(parent, "Icon", &plan.icon)?;
            keys.set(parent, "MultiSelectModel", "Player")?;
            // empty: the entries are the keys below `shell`
            keys.set(parent, "SubCommands", "")?;
        }
        for p in &plan.entries {
            keys.set(&p.key, "MUIVerb", &p.label)?;
            keys.set(&p.key, "Icon", &plan.icon)?;
            keys.set(&p.key, "MultiSelectModel", "Player")?;
            keys.set(&command_key(&p.key), "", &p.command)?;
        }
        keys.set(&plan.aumid_key, "DisplayName", DISPLAY_NAME)
    }

    fn command_key(entry: &str) -> String {
        format!(r"{entry}\command")
    }

    /// What the window does at every start and when its language changes: puts the entries that
    /// exist in that language and adds the ones this version brings. No menu is created where
    /// there was none.
    ///
    /// The menu belongs to the copy of OutMark opened last: in a release build, [`repair`] ran
    /// before this and pointed the entries at `exe`. A development build skips the repair, so
    /// the entries run another program and it adds nothing.
    pub fn refresh(keys: &impl Keys, tools: &[ToolDescriptor], exe: &str, plan: &Plan) -> io::Result<()> {
        for p in plan.entries.iter().filter(|p| keys.exists(&p.key)) {
            keys.set(&p.key, "MUIVerb", &p.label)?;
        }
        if runs(keys, tools, exe) { add_missing(keys, plan) } else { Ok(()) }
    }

    /// Writes only the submenus and entries that are missing. On an error the new ones are deleted
    /// again and the first error is returned; those that were there are not touched.
    fn add_missing(keys: &impl Keys, plan: &Plan) -> io::Result<()> {
        let new = missing(plan, |key| keys.exists(key));
        if new.entries.is_empty() {
            return Ok(());
        }
        write(keys, &new).inspect_err(|_| {
            let entries = new.entries.iter().map(|entry| entry.key.clone());
            let _ = remove(keys, &entries.chain(new.parents.iter().cloned()).collect::<Vec<_>>());
        })
    }

    /// Deletes the given keys; one that is already gone is fine.
    pub fn remove(keys: &impl Keys, list: &[String]) -> io::Result<()> {
        list.iter().try_for_each(|key| keys.delete(key))
    }

    pub fn installed(keys: &impl Keys, tools: &[ToolDescriptor]) -> bool {
        extensions(tools).iter().any(|(ext, _)| keys.exists(&submenu_key(ext)))
    }

    /// Whether some entry runs `exe`, and not another copy of OutMark.
    pub fn runs(keys: &impl Keys, tools: &[ToolDescriptor], exe: &str) -> bool {
        entries(tools, exe)
            .iter()
            .any(|entry| runs_here(keys.get(&command_key(&entry.key), "").as_deref(), &entry.command))
    }

    /// Points the existing entries at `exe` when they point elsewhere. Keeps `MUIVerb`; entries
    /// that do not exist are not created (the user removed the menu or never added it).
    #[cfg_attr(any(debug_assertions, not(windows)), allow(dead_code))]
    pub fn repair(keys: &impl Keys, tools: &[ToolDescriptor], exe: &str) -> io::Result<()> {
        for (ext, _) in extensions(tools) {
            let parent = submenu_key(ext);
            if keys.exists(&parent) {
                keys.set(&parent, "Icon", &icon_value(exe))?;
            }
        }
        for entry in entries(tools, exe) {
            let command = command_key(&entry.key);
            if keys.exists(&entry.key) && needs_repair(keys.get(&command, "").as_deref(), &entry.command) {
                keys.set(&command, "", &entry.command)?;
                keys.set(&entry.key, "Icon", &icon_value(exe))?;
            }
        }
        Ok(())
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
    let data = settings.read();
    let flag = |key: &str| data.get(key).and_then(|v| v.as_bool()).unwrap_or(false);
    ShellMenuStatus {
        available: cfg!(windows),
        installed: registry::installed(&Hkcu, &jobs.tools()),
        asked: flag(ASKED_KEY),
        restore: flag(RESTORE_KEY),
    }
}

fn mark_asked(settings: &SettingsStore) -> Result<(), ConversionError> {
    settings.update(|data| data.insert(ASKED_KEY.to_string(), true.into())).map_err(internal)?;
    Ok(())
}

/// The menu was added or removed by hand: there is nothing left to put back.
fn forget_restore(settings: &SettingsStore) -> Result<(), ConversionError> {
    if settings.read().contains_key(RESTORE_KEY) {
        settings.update(|data| data.remove(RESTORE_KEY)).map_err(internal)?;
    }
    Ok(())
}

/// Removes the menu with `remove`, and then remembers that it was there.
fn cleanup(remove: impl FnOnce() -> std::io::Result<()>, settings: &SettingsStore) -> std::io::Result<()> {
    remove()?;
    settings.update(|data| {
        data.insert(RESTORE_KEY.to_string(), true.into());
    })
}

/// Tauri's `app_config_dir`, worked out without an app: `%APPDATA%\<identifier>` on Windows.
fn config_dir(identifier: &str) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        std::env::var_os("APPDATA").map(|dir| PathBuf::from(dir).join(identifier))
    }
    #[cfg(not(windows))]
    {
        let _ = identifier;
        None
    }
}

/// What the uninstaller runs before it deletes the program ([`UNINSTALL_FLAG`]): the menu
/// entries would point at a program that is gone, so they are removed, and `options.json`
/// remembers that they were there. A menu that runs another copy (the portable one) is left
/// alone. It runs before Tauri starts, so it never reaches a copy of OutMark that is open.
pub fn uninstall_cleanup(identifier: &str) -> Result<(), ConversionError> {
    let tools = Registry::new(&ToolsConfig::default()).descriptors();
    let keys = keys_to_remove(&tools, identifier)?;
    if !registry::runs(&Hkcu, &tools, &current_exe()?) {
        return Ok(());
    }
    let dir = config_dir(identifier).ok_or_else(|| internal("no settings folder"))?;
    cleanup(|| registry::remove(&Hkcu, &keys), &SettingsStore::in_dir(&dir)).map_err(internal)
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
    let plan = plan_add(&jobs.tools(), &exe, &app.config().identifier, &labels)?;
    registry::add(&Hkcu, &plan).map_err(internal)?;
    // answered, and nothing left to put back
    settings
        .update(|data| {
            data.insert(ASKED_KEY.to_string(), true.into());
            data.remove(RESTORE_KEY);
        })
        .map_err(internal)?;
    Ok(status(&jobs, &settings))
}

/// Puts the existing entries in the language of the window and adds the ones this version brings
/// (see [`registry::refresh`]). The window calls it at every start when there is a menu.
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
    let (tools, exe) = (jobs.tools(), current_exe()?);
    let plan = plan_add(&tools, &exe, &app.config().identifier, &labels)?;
    registry::refresh(&Hkcu, &tools, &exe, &plan).map_err(internal)?;
    Ok(status(&jobs, &settings))
}

#[tauri::command]
pub fn shell_menu_remove(
    app: AppHandle,
    jobs: State<'_, JobManager>,
    settings: State<'_, SettingsStore>,
) -> Result<ShellMenuStatus, ConversionError> {
    let keys = keys_to_remove(&jobs.tools(), &app.config().identifier)?;
    registry::remove(&Hkcu, &keys).map_err(internal)?;
    forget_restore(&settings)?;
    Ok(status(&jobs, &settings))
}

#[tauri::command]
pub fn shell_menu_set_asked(settings: State<'_, SettingsStore>) -> Result<(), ConversionError> {
    mark_asked(&settings)
}

/// Called once from `setup`: when the app was moved or reinstalled, the entries still point to
/// the old exe, so they are pointed at this one. With two copies, the menu is of the one opened
/// last. Release builds on Windows only: a dev build
/// must not take the entries away from the installed app. Failures are only logged; a broken
/// menu must never stop the app from starting.
pub fn repair_at_startup(app: &AppHandle) {
    #[cfg(all(windows, not(debug_assertions)))]
    {
        use tauri::Manager;
        let result = current_exe()
            .and_then(|exe| registry::repair(&Hkcu, &app.state::<JobManager>().tools(), &exe).map_err(internal));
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
    use std::cell::RefCell;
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

    const PDF: &str = r"Software\Classes\SystemFileAssociations\.pdf\shell\OutMark";
    const MD: &str = r"Software\Classes\SystemFileAssociations\.md\shell\OutMark";
    const MARKDOWN: &str = r"Software\Classes\SystemFileAssociations\.markdown\shell\OutMark";

    #[test]
    fn each_extension_has_a_submenu_with_open_on_top() {
        let list = entries(&tools(), EXE);
        let keys: Vec<String> = list.iter().map(|e| e.key.clone()).collect();
        let expected: Vec<String> = [(PDF, "pdf_to_md"), (MD, "md_to_pdf"), (MARKDOWN, "md_to_pdf")]
            .iter()
            .flat_map(|(parent, id)| {
                [format!(r"{parent}\shell\01open"), format!(r"{parent}\shell\02convert.{id}")]
            })
            .collect();
        assert_eq!(keys, expected);
        assert_eq!(list[4].command, command_line(EXE, Verb::Open, "md_to_pdf"));
        assert_eq!(list[5].command, command_line(EXE, Verb::Convert, "md_to_pdf"));
    }

    #[test]
    fn two_tools_for_one_extension_share_its_submenu() {
        let two = vec![tool("pdf_to_md", &["pdf"]), tool("pdf_to_word", &["pdf"])];
        let keys: Vec<String> = entries(&two, EXE).into_iter().map(|e| e.key).collect();
        assert_eq!(
            keys,
            [
                format!(r"{PDF}\shell\01open"),
                format!(r"{PDF}\shell\02convert.pdf_to_md"),
                format!(r"{PDF}\shell\02convert.pdf_to_word"),
            ]
        );
    }

    #[test]
    fn labels_come_from_the_ui_per_tool() {
        let list = entries(&tools(), EXE);
        let l = labels();
        assert_eq!(label(&list[0], &l), Some("Open in OutMark"));
        assert_eq!(label(&list[1], &l), Some("Convert to Markdown"));
        assert_eq!(label(&list[3], &l), Some("Convert to PDF"));
    }

    #[test]
    fn a_tool_without_a_convert_label_has_no_entries() {
        let mut l = labels();
        l.convert.remove("md_to_pdf");
        let plan = plan_add(&tools(), EXE, "io.example.outmark", &l).unwrap();
        assert_eq!(plan.parents, [PDF]);
        assert_eq!(plan.entries.len(), 2);
    }

    #[test]
    fn a_menu_from_an_older_version_only_misses_what_is_new() {
        let old = plan_add(&tools(), EXE, "io.example.outmark", &labels()).unwrap();
        let exists = |key: &str| {
            old.parents.iter().any(|p| p == key) || old.entries.iter().any(|entry| entry.key == key)
        };
        // the same version: nothing to write
        let same = missing(&old, exists);
        assert!(same.parents.is_empty() && same.entries.is_empty());

        // a new tool for PDF, and one for an extension the menu did not have
        let mut new_tools = tools();
        new_tools.extend([tool("pdf_to_docx", &["pdf"]), tool("docx_to_pdf", &["docx"])]);
        let mut l = labels();
        l.convert.insert("pdf_to_docx".into(), "Convert to Word".into());
        l.convert.insert("docx_to_pdf".into(), "Convert to PDF".into());
        let plan = plan_add(&new_tools, EXE, "io.example.outmark", &l).unwrap();
        let new = missing(&plan, exists);
        const DOCX: &str = r"Software\Classes\SystemFileAssociations\.docx\shell\OutMark";
        assert_eq!(new.parents, [DOCX]);
        let keys: Vec<&str> = new.entries.iter().map(|entry| entry.key.as_str()).collect();
        assert_eq!(
            keys,
            [
                format!(r"{PDF}\shell\02convert.pdf_to_docx"),
                format!(r"{DOCX}\shell\01open"),
                format!(r"{DOCX}\shell\02convert.docx_to_pdf"),
            ]
        );
        assert_eq!(new.entries[0].label, "Convert to Word");
        assert_eq!(new.entries[0].command, command_line(EXE, Verb::Convert, "pdf_to_docx"));
    }

    /// A registry in memory: the values of each key. `fail_on` makes writing that key fail.
    #[derive(Default)]
    struct Memory {
        keys: RefCell<BTreeMap<String, BTreeMap<String, String>>>,
        fail_on: Option<String>,
    }

    impl Keys for Memory {
        fn exists(&self, key: &str) -> bool {
            self.keys.borrow().keys().any(|k| k == key || k.starts_with(&format!(r"{key}\")))
        }

        fn get(&self, key: &str, name: &str) -> Option<String> {
            self.keys.borrow().get(key)?.get(name).cloned()
        }

        fn set(&self, key: &str, name: &str, value: &str) -> io::Result<()> {
            if self.fail_on.as_deref() == Some(key) {
                return Err(io::Error::other("denied"));
            }
            self.keys.borrow_mut().entry(key.into()).or_default().insert(name.into(), value.into());
            Ok(())
        }

        fn delete(&self, key: &str) -> io::Result<()> {
            self.keys.borrow_mut().retain(|k, _| k != key && !k.starts_with(&format!(r"{key}\")));
            Ok(())
        }
    }

    impl Memory {
        /// The entries of the PDF submenu: name, text and exe they run.
        fn pdf_menu(&self) -> Vec<(String, String, String)> {
            let keys = self.keys.borrow();
            let prefix = format!(r"{PDF}\shell\");
            let names = keys.keys().filter_map(|k| k.strip_prefix(&prefix)).filter(|name| !name.contains('\\'));
            names
                .map(|name| {
                    let text = keys[&format!("{prefix}{name}")]["MUIVerb"].clone();
                    let command = &keys[&format!(r"{prefix}{name}\command")][""];
                    (name.to_string(), text, command.split('"').nth(1).unwrap().to_string())
                })
                .collect()
        }
    }

    /// The tools and texts of a version that also converts PDF to Word.
    fn new_version(exe: &str, open: &str) -> (Vec<ToolDescriptor>, Plan) {
        let mut tools = tools();
        tools.push(tool("pdf_to_docx", &["pdf"]));
        let mut l = labels();
        l.open = open.into();
        l.convert.insert("pdf_to_docx".into(), "Convert to Word".into());
        let plan = plan_add(&tools, exe, "io.example.outmark", &l).unwrap();
        (tools, plan)
    }

    fn row(name: &str, text: &str, exe: &str) -> (String, String, String) {
        (name.into(), text.into(), exe.into())
    }

    /// A start of a release build: `repair_at_startup`, and then the window calls `refresh`.
    fn release_start(keys: &Memory, exe: &str, (tools, plan): &(Vec<ToolDescriptor>, Plan)) {
        registry::repair(keys, tools, exe).unwrap();
        registry::refresh(keys, tools, exe, plan).unwrap();
    }

    const NEW_EXE: &str = r"D:\New\OutMark.exe";

    /// The menu that version 0.3.0, at `EXE`, wrote.
    fn old_menu() -> Memory {
        let keys = Memory::default();
        registry::add(&keys, &plan_add(&tools(), EXE, "io.example.outmark", &labels()).unwrap()).unwrap();
        keys
    }

    #[test]
    fn a_new_version_adds_its_entries_to_the_menu_it_finds() {
        // over the old one, and in another folder: the menu is of the copy opened last
        for exe in [EXE, NEW_EXE] {
            let keys = old_menu();
            release_start(&keys, exe, &new_version(exe, "Abrir"));
            assert_eq!(
                keys.pdf_menu(),
                [
                    row("01open", "Abrir", exe),
                    row("02convert.pdf_to_docx", "Convert to Word", exe),
                    row("02convert.pdf_to_md", "Convert to Markdown", exe),
                ]
            );
            // a second start changes nothing
            let before = keys.keys.borrow().clone();
            release_start(&keys, exe, &new_version(exe, "Abrir"));
            assert_eq!(*keys.keys.borrow(), before);
        }
    }

    #[test]
    fn a_development_build_only_changes_the_texts() {
        // it does not repair, so the menu still runs the installed copy
        let keys = old_menu();
        let (tools, plan) = new_version(NEW_EXE, "Abrir");
        registry::refresh(&keys, &tools, NEW_EXE, &plan).unwrap();
        assert_eq!(
            keys.pdf_menu(),
            [row("01open", "Abrir", EXE), row("02convert.pdf_to_md", "Convert to Markdown", EXE)]
        );
    }

    #[test]
    fn a_start_without_a_menu_creates_none() {
        let keys = Memory::default();
        release_start(&keys, EXE, &new_version(EXE, "Abrir"));
        assert!(keys.keys.borrow().is_empty());
        assert!(!registry::installed(&keys, &tools()));
    }

    #[test]
    fn a_failure_leaves_the_old_menu_and_no_half_entry() {
        let mut keys = old_menu();
        let before = keys.keys.borrow().clone();
        keys.fail_on = Some(format!(r"{PDF}\shell\02convert.pdf_to_docx\command"));
        let (tools, plan) = new_version(EXE, "Open in OutMark");
        assert!(registry::refresh(&keys, &tools, EXE, &plan).is_err());
        assert_eq!(*keys.keys.borrow(), before);
    }

    #[test]
    fn removal_covers_every_submenu_and_the_notification_name() {
        let keys = keys_to_remove(&tools(), "io.example.outmark").unwrap();
        assert_eq!(keys, [PDF, MD, MARKDOWN, r"Software\Classes\AppUserModelId\io.example.outmark"]);
    }

    #[test]
    fn removal_never_names_a_parent_key() {
        assert!(keys_to_remove(&tools(), "").is_err());
        assert!(keys_to_remove(&tools(), r"a\b").is_err());
        let odd = vec![tool("pdf_to_md", &["", r"pdf\shell", "pdf"]), tool(r"a\b", &["pdf"])];
        let keys = keys_to_remove(&odd, "io.example.outmark").unwrap();
        assert_eq!(keys.len(), 2);
        assert_eq!(keys[0], PDF);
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
        let plan = plan_add(&tools(), EXE, "io.example.outmark", &labels()).unwrap();
        assert_eq!(plan.parents, [PDF, MD, MARKDOWN]);
        assert_eq!(plan.entries.len(), 6);
        assert_eq!(plan.aumid_key, r"Software\Classes\AppUserModelId\io.example.outmark");
        assert_eq!(plan.icon, icon_value(EXE));
        assert_eq!(plan.entries[0].label, "Open in OutMark");
        assert_eq!(plan.entries[1].label, "Convert to Markdown");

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
            restore: false,
        })
        .unwrap();
        assert_eq!(json, r#"{"available":true,"installed":false,"asked":true,"restore":false}"#);
    }

    /// A fresh empty folder under the system temp folder, removed when dropped.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("outmark-menu-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn the_uninstaller_removes_the_menu_and_remembers_it() {
        let dir = TempDir::new("cleanup");
        let settings = SettingsStore::in_dir(&dir.0);
        let mut removed = false;
        cleanup(|| { removed = true; Ok(()) }, &settings).unwrap();
        assert!(removed);
        assert_eq!(settings.read().get(RESTORE_KEY), Some(&serde_json::Value::Bool(true)));

        forget_restore(&settings).unwrap();
        assert!(!settings.read().contains_key(RESTORE_KEY));
    }

    #[test]
    fn only_a_menu_that_runs_this_program_is_its_own() {
        let mine = command_line(EXE, Verb::Convert, "pdf_to_md");
        assert!(runs_here(Some(&mine), &mine));
        assert!(runs_here(Some(&mine.to_uppercase()), &mine));
        let portable = command_line(r"D:\Portable\OutMark.exe", Verb::Convert, "pdf_to_md");
        assert!(!runs_here(Some(&portable), &mine));
        assert!(!runs_here(None, &mine));
    }

    #[test]
    fn a_failed_removal_is_not_remembered() {
        let dir = TempDir::new("failed");
        let settings = SettingsStore::in_dir(&dir.0);
        assert!(cleanup(|| Err(std::io::Error::other("denied")), &settings).is_err());
        assert!(!settings.read().contains_key(RESTORE_KEY));
    }
}
