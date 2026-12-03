//! Which of the files of a request a tool can convert.

use std::path::Path;

use outmark_core::ToolDescriptor;

/// Splits `files` into those the tool accepts (by extension, case-insensitive) and the rest,
/// each keeping its order.
pub fn split_files(tool: &ToolDescriptor, files: Vec<String>) -> (Vec<String>, Vec<String>) {
    files.into_iter().partition(|file| {
        Path::new(file)
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| tool.inputs.iter().any(|i| i.eq_ignore_ascii_case(e)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use outmark_core::ToolCategory;

    fn tool(inputs: &[&str]) -> ToolDescriptor {
        ToolDescriptor {
            id: "t".into(),
            name: "n".into(),
            description: "d".into(),
            category: ToolCategory::Convert,
            inputs: inputs.iter().map(|s| s.to_string()).collect(),
            outputs: vec!["md".into()],
            options: Vec::new(),
        }
    }

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn files_split_by_extension_ignoring_case() {
        let (ok, skipped) = split_files(
            &tool(&["md", "markdown"]),
            strings(&["a.md", "b.PDF", "c.Markdown", "noext", "d.md.txt"]),
        );
        assert_eq!(ok, strings(&["a.md", "c.Markdown"]));
        assert_eq!(skipped, strings(&["b.PDF", "noext", "d.md.txt"]));
    }
}
