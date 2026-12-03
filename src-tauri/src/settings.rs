//! The app's settings file, `options.json` in the app configuration folder.
//!
//! It is a JSON object that the window and the windowless mode both read, so a choice made in
//! the window also applies to a conversion started from the right-click menu. Each feature owns
//! its top-level keys; keys this version does not know are kept as they are.
//!
//! A missing, unreadable or invalid file reads as an empty object: the app then uses its usual
//! values. Saving never loses what is there: a file that cannot be read makes the save fail, and
//! one that is not a JSON object is copied to `options.json.bak` first. Writes go to a temporary
//! file that then replaces the old one, so a crash never leaves half a file behind.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use outmark_core::{OptionValue, ToolDescriptor};
use outmark_tools::{load_saved, values_to_save};
use serde_json::{Map, Value};

/// File name inside the app configuration folder.
pub const FILE_NAME: &str = "options.json";

/// Top-level key with the saved default options: tool id -> option key -> value.
const TOOLS_KEY: &str = "tools";

/// Version of the file's layout, written on every save.
const FORMAT_VERSION: u64 = 1;

pub struct SettingsStore {
    path: PathBuf,
    /// Serializes read-modify-write cycles of this process.
    lock: Mutex<()>,
}

impl SettingsStore {
    /// A store for `options.json` inside `dir`. Nothing is read or created yet.
    pub fn in_dir(dir: &Path) -> Self {
        Self { path: dir.join(FILE_NAME), lock: Mutex::new(()) }
    }

    /// The whole file as a JSON object; empty when it is missing or is not a JSON object.
    pub fn read(&self) -> Map<String, Value> {
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        read_file(&self.path)
    }

    /// Reads the file, lets `f` change it and writes it back (creating the folder if needed).
    /// The file is read again on every call, so a change made by another process is kept.
    pub fn update<R>(&self, f: impl FnOnce(&mut Map<String, Value>) -> R) -> io::Result<R> {
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut data = read_for_update(&self.path)?;
        let result = f(&mut data);
        data.insert("version".to_string(), Value::from(FORMAT_VERSION));
        write_file(&self.path, &data)?;
        Ok(result)
    }

    /// The default options saved for `tool`: its usual values with the valid saved ones on top.
    /// The file is not trusted: a wrong shape or a value that no longer fits reads as unsaved.
    pub fn saved_options(&self, tool: &ToolDescriptor) -> BTreeMap<String, OptionValue> {
        let data = self.read();
        let saved: BTreeMap<String, OptionValue> = data
            .get(TOOLS_KEY)
            .and_then(Value::as_object)
            .and_then(|tools| tools.get(&tool.id))
            .and_then(Value::as_object)
            .map(|entry| {
                entry
                    .iter()
                    .filter_map(|(key, value)| {
                        let value = serde_json::from_value::<OptionValue>(value.clone()).ok()?;
                        Some((key.clone(), value))
                    })
                    .collect()
            })
            .unwrap_or_default();
        load_saved(&tool.options, &saved)
    }

    /// Remembers `values` as the default options of `tool`, or forgets what was saved when they
    /// are the usual ones (see `values_to_save`).
    pub fn save_options(
        &self,
        tool: &ToolDescriptor,
        values: &BTreeMap<String, OptionValue>,
    ) -> io::Result<()> {
        let to_save = values_to_save(&tool.options, values);
        self.update(|data| {
            // a "tools" that is not an object is replaced: it held nothing we can read
            let mut tools = match data.remove(TOOLS_KEY) {
                Some(Value::Object(tools)) => tools,
                _ => Map::new(),
            };
            match to_save {
                Some(saved) => {
                    let entry: Map<String, Value> = saved
                        .iter()
                        .filter_map(|(key, value)| {
                            Some((key.clone(), serde_json::to_value(value).ok()?))
                        })
                        .collect();
                    tools.insert(tool.id.clone(), Value::Object(entry));
                }
                None => {
                    tools.remove(&tool.id);
                }
            }
            if !tools.is_empty() {
                data.insert(TOOLS_KEY.to_string(), Value::Object(tools));
            }
        })
    }
}

fn read_file(path: &Path) -> Map<String, Value> {
    fs::read_to_string(path).ok().and_then(|text| parse(&text)).unwrap_or_default()
}

/// The JSON object in `text`. Notepad may put a byte order mark in front.
fn parse(text: &str) -> Option<Map<String, Value>> {
    match serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) {
        Ok(Value::Object(map)) => Some(map),
        _ => None,
    }
}

/// What a save starts from: empty only when there is no file, or after the invalid one was
/// copied aside.
fn read_for_update(path: &Path) -> io::Result<Map<String, Value>> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Map::new()),
        Err(e) => return Err(e),
    };
    if let Some(map) = std::str::from_utf8(&bytes).ok().and_then(parse) {
        return Ok(map);
    }
    fs::copy(path, path.with_extension("json.bak"))?;
    Ok(Map::new())
}

fn write_file(path: &Path, data: &Map<String, Value>) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let text = serde_json::to_string_pretty(data).map_err(io::Error::other)?;
    let temporary = path.with_extension("json.tmp");
    fs::write(&temporary, text)?;
    // `rename` replaces an existing file, on Windows too.
    fs::rename(&temporary, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fresh empty folder under the system temp folder, removed when dropped.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir()
                .join(format!("outmark-settings-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_missing_file_reads_as_empty() {
        let dir = TempDir::new("missing");
        assert!(SettingsStore::in_dir(&dir.0).read().is_empty());
    }

    #[test]
    fn an_invalid_file_reads_as_empty() {
        let dir = TempDir::new("invalid");
        fs::create_dir_all(&dir.0).unwrap();
        for text in ["not json", "[1, 2]", "\"text\""] {
            fs::write(dir.0.join(FILE_NAME), text).unwrap();
            assert!(SettingsStore::in_dir(&dir.0).read().is_empty(), "{text}");
        }
    }

    #[test]
    fn a_byte_order_mark_does_not_lose_the_file() {
        let dir = TempDir::new("bom");
        fs::create_dir_all(&dir.0).unwrap();
        fs::write(dir.0.join(FILE_NAME), "\u{feff}{\"kept\": 1}").unwrap();
        let store = SettingsStore::in_dir(&dir.0);
        store.update(|data| data.insert("other".into(), Value::from(2))).unwrap();
        assert_eq!(store.read()["kept"], 1);
        assert!(!dir.0.join("options.json.bak").exists());
    }

    #[test]
    fn an_invalid_file_is_copied_aside_before_saving() {
        let dir = TempDir::new("backup");
        fs::create_dir_all(&dir.0).unwrap();
        fs::write(dir.0.join(FILE_NAME), "{ half").unwrap();
        SettingsStore::in_dir(&dir.0).update(|data| data.insert("a".into(), Value::from(1))).unwrap();
        assert_eq!(fs::read_to_string(dir.0.join("options.json.bak")).unwrap(), "{ half");
    }

    #[test]
    fn a_file_that_cannot_be_read_is_not_overwritten() {
        let dir = TempDir::new("unreadable");
        // a folder in the file's place: reading fails with something other than "not found"
        fs::create_dir_all(dir.0.join(FILE_NAME)).unwrap();
        let store = SettingsStore::in_dir(&dir.0);
        assert!(store.update(|data| data.insert("a".into(), Value::from(1))).is_err());
        assert!(dir.0.join(FILE_NAME).is_dir());
    }

    #[test]
    fn update_creates_the_folder_and_keeps_unknown_keys() {
        let dir = TempDir::new("update");
        let store = SettingsStore::in_dir(&dir.0.join("nested"));
        store.update(|data| data.insert("future".into(), Value::from("kept"))).unwrap();
        store.update(|data| data.insert("other".into(), Value::from(2))).unwrap();
        let data = store.read();
        assert_eq!(data["future"], "kept");
        assert_eq!(data["other"], 2);
        assert_eq!(data["version"], FORMAT_VERSION);
        assert!(!dir.0.join("nested").join("options.json.tmp").exists());
    }

    fn sample_tool() -> ToolDescriptor {
        use outmark_core::{OptionChoice, OptionKind, OptionSpec, ToolCategory};
        let spec = |key: &str, kind: OptionKind, per_file: bool| OptionSpec {
            key: key.into(),
            label: format!("option.{key}"),
            help: None,
            group: None,
            kind,
            per_file,
        };
        ToolDescriptor {
            id: "sampleTool".into(),
            name: "tool.sample".into(),
            description: "tool.sample.description".into(),
            category: ToolCategory::Convert,
            inputs: vec!["pdf".into()],
            outputs: vec!["md".into()],
            options: vec![
                spec(
                    "mode",
                    OptionKind::Choice {
                        choices: vec![OptionChoice { value: "auto".into(), label: "a".into(), help: None }, OptionChoice { value: "manual".into(), label: "m".into(), help: None }],
                        default: "auto".into(),
                    },
                    false,
                ),
                spec(
                    "size",
                    OptionKind::Number { min: 10.0, max: 20.0, default: 12.0, step: 1.0, zero_label: None },
                    false,
                ),
                spec(
                    "firstPage",
                    OptionKind::Number { min: 1.0, max: 999.0, default: 0.0, step: 1.0, zero_label: Some("x".into()) },
                    true,
                ),
            ],
        }
    }

    fn values(pairs: &[(&str, OptionValue)]) -> BTreeMap<String, OptionValue> {
        pairs.iter().map(|(k, v)| ((*k).to_string(), v.clone())).collect()
    }

    fn usual_values() -> BTreeMap<String, OptionValue> {
        values(&[
            ("mode", OptionValue::Text("auto".into())),
            ("size", OptionValue::Number(12.0)),
            ("firstPage", OptionValue::Number(0.0)),
        ])
    }

    #[test]
    fn nothing_saved_reads_as_the_usual_values() {
        let dir = TempDir::new("usual");
        let store = SettingsStore::in_dir(&dir.0);
        assert_eq!(store.saved_options(&sample_tool()), usual_values());
    }

    #[test]
    fn saved_options_survive_a_new_store_and_keep_other_keys() {
        let dir = TempDir::new("roundtrip");
        let tool = sample_tool();
        let store = SettingsStore::in_dir(&dir.0);
        store.update(|data| data.insert("language".into(), Value::from("es"))).unwrap();
        let changed = values(&[
            ("mode", OptionValue::Text("manual".into())),
            ("size", OptionValue::Number(15.0)),
            ("firstPage", OptionValue::Number(7.0)),
        ]);
        store.save_options(&tool, &changed).unwrap();

        let again = SettingsStore::in_dir(&dir.0);
        let mut expected = changed.clone();
        expected.insert("firstPage".into(), OptionValue::Number(0.0));
        assert_eq!(again.saved_options(&tool), expected);
        let data = again.read();
        assert_eq!(data["language"], "es");
        assert_eq!(data["tools"]["sampleTool"]["size"], 15.0);
        assert!(data["tools"]["sampleTool"].get("firstPage").is_none());
    }

    #[test]
    fn saving_the_usual_values_forgets_the_entry_and_empty_tools() {
        let dir = TempDir::new("forget");
        let tool = sample_tool();
        let store = SettingsStore::in_dir(&dir.0);
        store.save_options(&tool, &values(&[("size", OptionValue::Number(15.0))])).unwrap();
        assert!(store.read().contains_key("tools"));
        store.save_options(&tool, &usual_values()).unwrap();
        assert!(!store.read().contains_key("tools"));
        assert_eq!(store.saved_options(&tool), usual_values());
    }

    #[test]
    fn saving_one_tool_keeps_the_entry_of_another() {
        let dir = TempDir::new("other");
        let store = SettingsStore::in_dir(&dir.0);
        let other = serde_json::json!({ "pageSize": "a4" });
        store.update(|data| data.insert("tools".into(), serde_json::json!({ "otherTool": other }))).unwrap();
        let tool = sample_tool();
        store.save_options(&tool, &values(&[("size", OptionValue::Number(15.0))])).unwrap();
        store.save_options(&tool, &usual_values()).unwrap();
        assert_eq!(store.read()["tools"]["otherTool"], other);
    }

    #[test]
    fn a_file_with_wrong_shapes_reads_as_the_usual_values() {
        let dir = TempDir::new("shapes");
        fs::create_dir_all(&dir.0).unwrap();
        let tool = sample_tool();
        for text in [
            r#"{"tools": 3}"#,
            r#"{"tools": ["sampleTool"]}"#,
            r#"{"tools": {"sampleTool": "x"}}"#,
            r#"{"tools": {"sampleTool": [1, 2]}}"#,
            r#"{"tools": {"sampleTool": {"mode": null, "size": {"a": 1}, "gone": 1}}}"#,
            r#"{"tools": {"sampleTool": {"mode": "removed", "size": 99, "firstPage": 4}}}"#,
        ] {
            fs::write(dir.0.join(FILE_NAME), text).unwrap();
            assert_eq!(SettingsStore::in_dir(&dir.0).saved_options(&tool), usual_values(), "{text}");
        }
    }

    #[test]
    fn a_wrong_tools_key_is_replaced_on_save() {
        let dir = TempDir::new("replace");
        fs::create_dir_all(&dir.0).unwrap();
        fs::write(dir.0.join(FILE_NAME), r#"{"tools": 3}"#).unwrap();
        let store = SettingsStore::in_dir(&dir.0);
        let tool = sample_tool();
        store.save_options(&tool, &values(&[("size", OptionValue::Number(15.0))])).unwrap();
        assert_eq!(store.saved_options(&tool)["size"], OptionValue::Number(15.0));
    }

    #[test]
    fn a_valid_field_is_kept_next_to_an_invalid_one() {
        let dir = TempDir::new("mixed");
        fs::create_dir_all(&dir.0).unwrap();
        fs::write(
            dir.0.join(FILE_NAME),
            r#"{"tools": {"sampleTool": {"mode": "removed", "size": 15}}}"#,
        )
        .unwrap();
        let saved = SettingsStore::in_dir(&dir.0).saved_options(&sample_tool());
        assert_eq!(saved["size"], OptionValue::Number(15.0));
        assert_eq!(saved["mode"], OptionValue::Text("auto".into()));
    }
}
