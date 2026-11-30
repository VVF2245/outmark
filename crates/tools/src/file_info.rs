//! Size and page count of an input file, for the list of files the user chose.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

use outmark_core::FileInfo;
use outmark_engines::pdf_reader::page_count;

use crate::ToolsConfig;

/// Looks at `path` without ever failing: what cannot be read stays `None` (a missing file,
/// a broken or encrypted PDF, no PDFium library). Pages are only counted for `.pdf` files,
/// and no text is extracted.
pub fn file_info(path: &Path, config: &ToolsConfig) -> FileInfo {
    let size = std::fs::metadata(path).ok().map(|m| m.len());
    let is_pdf = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf"));
    let pages = if size.is_some() && is_pdf {
        // A panic inside the PDF library must not take the command down.
        catch_unwind(AssertUnwindSafe(|| page_count(&config.pdfium, path).ok())).ok().flatten()
    } else {
        None
    };
    FileInfo { size, pages }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::{TempDir, pdfium};

    fn fixture(name: &str) -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/pdf").join(name)
    }

    fn config() -> Option<ToolsConfig> {
        pdfium().map(|pdfium| ToolsConfig { pdfium })
    }

    #[test]
    fn a_good_pdf_has_size_and_pages() {
        let Some(config) = config() else { return };
        let path = fixture("slides.pdf");
        let info = file_info(&path, &config);
        assert_eq!(info.size, Some(std::fs::metadata(&path).unwrap().len()));
        assert!(info.pages.is_some_and(|p| p > 1), "{info:?}");
    }

    #[test]
    fn the_pdf_extension_is_case_insensitive() {
        let Some(config) = config() else { return };
        let dir = TempDir::new("info-upper");
        let copy = dir.path().join("SLIDES.PDF");
        std::fs::copy(fixture("slides.pdf"), &copy).unwrap();
        assert!(file_info(&copy, &config).pages.is_some());
    }

    #[test]
    fn a_text_file_named_pdf_has_size_but_no_pages() {
        let Some(config) = config() else { return };
        let dir = TempDir::new("info-fake");
        let fake = dir.path().join("fake.pdf");
        std::fs::write(&fake, "not a pdf").unwrap();
        assert_eq!(file_info(&fake, &config), FileInfo { size: Some(9), pages: None });
    }

    #[test]
    fn a_missing_file_has_nothing() {
        let config = ToolsConfig::default();
        let info = file_info(&fixture("no-such-file.pdf"), &config);
        assert_eq!(info, FileInfo { size: None, pages: None });
    }

    #[test]
    fn a_markdown_file_has_size_but_no_pages() {
        let dir = TempDir::new("info-md");
        let md = dir.path().join("a.md");
        std::fs::write(&md, "# hi").unwrap();
        // Pages are not even looked for, so this needs no PDFium.
        let config = ToolsConfig { pdfium: outmark_engines::pdf_reader::PdfiumLocation::default() };
        assert_eq!(file_info(&md, &config), FileInfo { size: Some(4), pages: None });
    }
}
