//! PDF writer: IR -> Typst markup -> embedded Typst compiler -> PDF bytes.

mod markup;
mod world;

use std::collections::HashMap;

use outmark_core::{ConversionError, Document};
use typst::diag::SourceDiagnostic;
use typst::foundations::Bytes;
use typst_layout::PagedDocument;

pub use markup::to_typst;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Paper {
    A4,
    Letter,
}

impl Paper {
    /// Name Typst uses for the paper size.
    fn typst_name(self) -> &'static str {
        match self {
            Paper::A4 => "a4",
            Paper::Letter => "us-letter",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PdfOptions {
    pub paper: Paper,
    pub margin_cm: f64,
    pub font_size_pt: f64,
}

impl Default for PdfOptions {
    fn default() -> Self {
        Self { paper: Paper::A4, margin_cm: 2.2, font_size_pt: 11.0 }
    }
}

/// Renders `doc` to PDF bytes. The output is reproducible: no clock, no system fonts.
pub fn render_pdf(doc: &Document, options: &PdfOptions) -> Result<Vec<u8>, ConversionError> {
    let markup = to_typst(doc, options);
    let files = doc
        .assets
        .iter()
        .map(|a| (markup::asset_path(a), a.data.clone()))
        .collect();
    compile_typst(&markup, files)
}

/// Compiles Typst source to PDF bytes. `files` maps a path without leading slash
/// (e.g. `assets/img-1.png`) to the bytes the source can load.
///
/// **Not part of the supported API.** It exists so the test fixtures can be written
/// directly in Typst (slides, two columns...). Typst is a scripting language: the source
/// must be trusted, never user input (a loop in it would run without any limit).
#[doc(hidden)]
pub fn compile_typst(source: &str, files: HashMap<String, Vec<u8>>) -> Result<Vec<u8>, ConversionError> {
    let files = files.into_iter().map(|(path, data)| (path, Bytes::new(data))).collect();
    let world = world::MemoryWorld::new(source.to_string(), files);

    let warned = typst::compile::<PagedDocument>(&world);
    let paged = warned.output.map_err(|errors| internal_error(&errors))?;
    typst_pdf::pdf(&paged, &typst_pdf::PdfOptions::default()).map_err(|errors| internal_error(&errors))
}

/// One `Internal` error carrying every diagnostic message.
fn internal_error(diagnostics: &[SourceDiagnostic]) -> ConversionError {
    ConversionError::Internal {
        message: diagnostics.iter().map(|d| d.message.to_string()).collect::<Vec<_>>().join("; "),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markdown::parse_markdown;

    const SAMPLE: &str = "# Título\n\nPárrafo con **negrita**, *cursiva*, `código` y [enlace](https://example.com). \
        Especiales: # $ * _ @ < > [ ] \\ \" áéíóú ñ.\n\n\
        - uno\n- dos\n  - anidado\n\n1. primero\n2. segundo\n\n- [x] hecho\n- [ ] pendiente\n\n\
        ```rust\nfn main() {}\n```\n\n\
        | a | b |\n|:--|--:|\n| 1 | 2 |\n\n> cita\n\n---\n\nFin.\n";

    #[test]
    fn renders_a_valid_pdf() {
        let doc = parse_markdown(SAMPLE, None).document;
        let pdf = render_pdf(&doc, &PdfOptions::default()).unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
        assert!(pdf.len() > 1000);
    }

    #[test]
    fn output_is_deterministic() {
        let doc = parse_markdown(SAMPLE, None).document;
        let a = render_pdf(&doc, &PdfOptions::default()).unwrap();
        let b = render_pdf(&doc, &PdfOptions::default()).unwrap();
        assert_eq!(a, b);
    }

    #[test]
    fn empty_document_renders() {
        let pdf = render_pdf(&Document::default(), &PdfOptions::default()).unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
    }

    #[test]
    fn letter_and_a4_differ() {
        let doc = parse_markdown("hola\n", None).document;
        let a4 = render_pdf(&doc, &PdfOptions::default()).unwrap();
        let letter =
            render_pdf(&doc, &PdfOptions { paper: Paper::Letter, ..Default::default() }).unwrap();
        assert_ne!(a4, letter);
    }

    #[test]
    fn headings_follow_the_markdown_viewer_scale() {
        use crate::pdf_reader::{PdfSource, extract_pages, group_lines, test_support};
        let Some(location) = test_support::pdfium() else { return };
        let md = "# Uno\n\n## Dos\n\n### Tres\n\n#### Cuatro\n\n##### Cinco\n\n###### Seis\n\nTexto del cuerpo.\n";
        let pdf = test_support::pdf_from_markdown(md);
        let pages = extract_pages(&location, PdfSource::Bytes(&pdf), 1, 0).unwrap();
        let lines = group_lines(pages.into_iter().next().unwrap()).lines;
        let size = |text: &str| lines.iter().find(|l| l.text == text).map(|l| l.size).unwrap_or_else(|| panic!("{text} missing"));
        let body = size("Texto del cuerpo.");
        // the reader rounds sizes to 0.1 pt: 0.02 of an 11 pt body (0.22 pt) leaves room for it
        for (text, factor) in [("Uno", 2.0), ("Dos", 1.5), ("Tres", 1.25), ("Cuatro", 1.0), ("Cinco", 0.875), ("Seis", 0.85)] {
            let ratio = size(text) / body;
            assert!((ratio - factor).abs() < 0.02, "{text}: {ratio} times the body, expected {factor}");
        }
    }

    #[test]
    fn an_underlined_heading_is_never_left_alone_at_the_bottom_of_a_page() {
        use crate::pdf_reader::{PdfSource, extract_pages, group_lines, test_support};
        let Some(location) = test_support::pdfium() else { return };
        // push an `##` heading down line by line: it crosses to page 2 within this range (at 33)
        for filler in 20..=45 {
            let mut md: String = (1..=filler).map(|i| format!("Línea de relleno {i}.\n\n")).collect();
            md.push_str("## Título final\n\nPárrafo siguiente.\n");
            let pdf = test_support::pdf_from_markdown(&md);
            let pages = extract_pages(&location, PdfSource::Bytes(&pdf), 1, 0).unwrap();
            let page_of = |text: &str| {
                pages
                    .iter()
                    .find(|p| group_lines((*p).clone()).lines.iter().any(|l| l.text == text))
                    .map(|p| p.number)
                    .unwrap_or_else(|| panic!("{text} missing"))
            };
            assert_eq!(page_of("Título final"), page_of("Párrafo siguiente."), "{filler} filler lines");
        }
    }
}
