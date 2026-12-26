//! The tool registry: the single place that knows which tools exist.

use std::sync::Arc;

use outmark_core::{Tool, ToolDescriptor};

use crate::{MdToPdf, PdfToDocx, PdfToMd, ToolsConfig};

#[derive(Clone)]
pub struct Registry {
    tools: Vec<Arc<dyn Tool>>,
}

impl Registry {
    /// All tools of the application. Adding a tool means adding a line here. The order is the one
    /// of the home screen, and the first tool of an extension is the one "Open in OutMark" opens.
    pub fn new(config: &ToolsConfig) -> Self {
        Self {
            tools: vec![
                Arc::new(MdToPdf),
                Arc::new(PdfToMd::new(config)),
                Arc::new(PdfToDocx::new(config)),
            ],
        }
    }

    /// A registry with the given tools (used by tests of higher layers).
    pub fn from_tools(tools: Vec<Arc<dyn Tool>>) -> Self {
        Self { tools }
    }

    pub fn descriptors(&self) -> Vec<ToolDescriptor> {
        self.tools.iter().map(|t| t.descriptor()).collect()
    }

    pub fn get(&self, id: &str) -> Option<Arc<dyn Tool>> {
        self.tools.iter().find(|t| t.descriptor().id == id).cloned()
    }
}

impl Default for Registry {
    fn default() -> Self {
        Self::new(&ToolsConfig::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use outmark_core::OptionKind;

    #[test]
    fn lists_and_finds_every_tool() {
        let registry = Registry::default();
        let ids: Vec<String> = registry.descriptors().into_iter().map(|d| d.id).collect();
        assert_eq!(ids, ["md_to_pdf", "pdf_to_md", "pdf_to_docx"]);
        assert!(ids.iter().all(|id| registry.get(id).is_some()));
        assert!(registry.get("nope").is_none());
    }

    #[test]
    fn every_option_explains_itself() {
        for descriptor in Registry::default().descriptors() {
            for option in &descriptor.options {
                match (&option.help, &option.kind) {
                    (Some(help), _) => {
                        assert_eq!(help, &format!("{}.help", option.label), "{}: {}", descriptor.id, option.key)
                    }
                    // Without option-level help, the choices explain themselves.
                    (None, OptionKind::Choice { choices, .. }) => {
                        assert!(choices.iter().all(|c| c.help.is_some()), "{}: {}", descriptor.id, option.key)
                    }
                    (None, _) => panic!("{}: {} has no help", descriptor.id, option.key),
                }
            }
        }
    }

    #[test]
    fn pdf_to_md_choices_carry_their_own_help() {
        let descriptor = Registry::default().get("pdf_to_md").unwrap().descriptor();
        let cases = [
            ("mode", vec!["auto", "notes", "slides"]),
            ("images", vec!["auto", "embedded", "all", "none"]),
            ("repeatedText", vec!["margins", "page", "none"]),
        ];
        for (key, values) in cases {
            let option = descriptor.options.iter().find(|o| o.key == key).unwrap();
            assert_eq!(option.help, None, "{key}");
            let OptionKind::Choice { choices, .. } = &option.kind else { panic!("{key} is not a choice") };
            let helps: Vec<_> = choices.iter().map(|c| c.help.clone().unwrap()).collect();
            assert_eq!(helps, values.iter().map(|v| format!("{key}.{v}.help")).collect::<Vec<_>>());
        }
    }

    #[test]
    fn page_options_share_a_group_and_name_their_zero() {
        let descriptor = Registry::default().get("pdf_to_md").unwrap().descriptor();
        let mut grouped = Vec::new();
        for option in &descriptor.options {
            match (&option.kind, option.key.as_str()) {
                (OptionKind::Number { zero_label, .. }, "firstPage") => {
                    assert_eq!(zero_label.as_deref(), Some("pages.first"));
                    grouped.push(option.group.clone());
                }
                (OptionKind::Number { zero_label, .. }, "lastPage") => {
                    assert_eq!(zero_label.as_deref(), Some("pages.last"));
                    grouped.push(option.group.clone());
                }
                _ => assert_eq!(option.group, None, "{}", option.key),
            }
        }
        assert_eq!(grouped, vec![Some("option.pages".to_string()); 2]);
        for option in &Registry::default().get("md_to_pdf").unwrap().descriptor().options {
            assert_eq!(option.group, None);
            if let OptionKind::Number { zero_label, .. } = &option.kind {
                assert_eq!(*zero_label, None);
            }
        }
    }

    #[test]
    fn only_the_page_range_belongs_to_one_file() {
        let per_file = |id: &str| -> Vec<String> {
            let descriptor = Registry::default().get(id).unwrap().descriptor();
            descriptor.options.into_iter().filter(|o| o.per_file).map(|o| o.key).collect()
        };
        assert_eq!(per_file("pdf_to_md"), vec!["firstPage".to_string(), "lastPage".to_string()]);
        assert!(per_file("md_to_pdf").is_empty());
    }

    #[test]
    fn descriptor_ids_are_unique() {
        let ids: Vec<String> = Registry::default().descriptors().into_iter().map(|d| d.id).collect();
        let mut sorted = ids.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(ids.len(), sorted.len());
    }
}
