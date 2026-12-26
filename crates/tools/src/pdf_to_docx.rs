//! PDF -> Word tool: reads the PDF (see `pdf_document`) and writes one `.docx`, images included.

use std::path::Path;

use outmark_core::{
    CancelToken, ConversionError, ConversionOutcome, ConversionReport, ConversionRequest, Progress, Tool, ToolCategory,
    ToolDescriptor,
};
use outmark_engines::docx_writer::to_docx;
use outmark_engines::pdf_reader::PdfiumLocation;

use crate::config::ToolsConfig;
use crate::paths::{check_extension, output_path, write_new};
use crate::pdf_document::{PDF_EXTENSIONS, PdfReadOptions, pdf_option_specs, read_pdf};

pub struct PdfToDocx {
    pdfium: PdfiumLocation,
}

impl PdfToDocx {
    pub const ID: &'static str = "pdf_to_docx";

    pub fn new(config: &ToolsConfig) -> Self {
        Self { pdfium: config.pdfium.clone() }
    }
}

/// Name and description are translation keys, like every label of a descriptor.
impl Tool for PdfToDocx {
    fn descriptor(&self) -> ToolDescriptor {
        ToolDescriptor {
            id: Self::ID.to_string(),
            name: "tool.pdfToDocx.name".to_string(),
            description: "tool.pdfToDocx.description".to_string(),
            category: ToolCategory::Convert,
            inputs: PDF_EXTENSIONS.iter().map(|e| e.to_string()).collect(),
            outputs: vec!["docx".to_string()],
            options: pdf_option_specs("images.docx"),
        }
    }

    fn run(
        &self,
        request: &ConversionRequest,
        progress: &dyn Progress,
        cancel: &CancelToken,
    ) -> Result<ConversionOutcome, ConversionError> {
        let options = PdfReadOptions::from_request(request);
        let total = request.inputs.len().max(1) as f32;
        let mut outcome = ConversionOutcome::default();
        let mut report = ConversionReport::default();

        for (i, input) in request.inputs.iter().enumerate() {
            let done = |fraction: f32| progress.report((i as f32 + fraction) / total);
            cancel.check()?;
            let input = Path::new(input);
            check_extension(input, &PDF_EXTENSIONS)?;

            let (document, warnings) = read_pdf(&self.pdfium, input, options, &done, cancel)?;
            report.warnings.extend(warnings);
            cancel.check()?;

            let docx = to_docx(&document)?;
            cancel.check()?;

            let target = write_new(&output_path(input, request.output_dir.as_deref(), "docx"), &docx)?;
            outcome.outputs.push(target.to_string_lossy().into_owned());
            done(1.0);
        }

        outcome.report = report;
        Ok(outcome)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::{TempDir, pdfium};
    use outmark_core::{NoProgress, OptionValue};
    use std::path::PathBuf;

    fn fixture(name: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/pdf").join(name)
    }

    fn tool() -> Option<PdfToDocx> {
        Some(PdfToDocx { pdfium: pdfium()? })
    }

    fn request(input: &Path, out_dir: &Path, options: &[(&str, OptionValue)]) -> ConversionRequest {
        ConversionRequest {
            tool_id: PdfToDocx::ID.into(),
            inputs: vec![input.to_string_lossy().into_owned()],
            output_dir: Some(out_dir.to_string_lossy().into_owned()),
            options: options.iter().map(|(k, v)| (k.to_string(), v.clone())).collect(),
        }
    }

    fn run(tool: &PdfToDocx, req: &ConversionRequest) -> Result<ConversionOutcome, ConversionError> {
        tool.run(req, &NoProgress, &CancelToken::new())
    }

    /// Whether the package holds a PNG: images are stored as they are.
    fn has_png(path: &str) -> bool {
        std::fs::read(path).unwrap().windows(8).any(|bytes| bytes == b"\x89PNG\r\n\x1a\n")
    }

    #[test]
    fn a_pdf_becomes_one_docx_with_its_images_inside() {
        let Some(tool) = tool() else { return };
        let out = TempDir::new("pdf-docx");
        let outcome = run(&tool, &request(&fixture("images.pdf"), out.path(), &[])).unwrap();

        // no folder of its own, unlike Markdown
        assert_eq!(PathBuf::from(&outcome.outputs[0]), out.path().join("images.docx"));
        assert_eq!(std::fs::read_dir(out.path()).unwrap().count(), 1);
        assert!(std::fs::read(&outcome.outputs[0]).unwrap().starts_with(b"PK"));
        assert!(has_png(&outcome.outputs[0]));
        // the report of reading the PDF gets here
        let codes: Vec<&str> = outcome.report.warnings.iter().map(|w| w.code.as_str()).collect();
        assert!(codes.contains(&"imagesSkipped") && codes.contains(&"modeChosenNotes"), "{codes:?}");
    }

    #[test]
    fn the_options_reach_the_reader() {
        let Some(tool) = tool() else { return };
        let out = TempDir::new("pdf-docx-options");
        let none = [("images", OptionValue::Text("none".into())), ("mode", OptionValue::Text("notes".into()))];
        let outcome = run(&tool, &request(&fixture("images.pdf"), out.path(), &none)).unwrap();
        assert!(!has_png(&outcome.outputs[0]));
        assert!(outcome.report.warnings.is_empty(), "{:?}", outcome.report.warnings);
    }

    #[test]
    fn it_never_overwrites_an_existing_file() {
        let Some(tool) = tool() else { return };
        let out = TempDir::new("pdf-docx-unique");
        let req = request(&fixture("table.pdf"), out.path(), &[]);
        assert!(run(&tool, &req).unwrap().outputs[0].ends_with("table.docx"));
        assert!(run(&tool, &req).unwrap().outputs[0].ends_with("table (1).docx"));
    }

    #[test]
    fn a_wrong_input_or_a_cancelled_job_leaves_no_file() {
        // needs no PDFium: both checks come first
        let tool = PdfToDocx { pdfium: PdfiumLocation::new(vec![]) };
        let out = TempDir::new("pdf-docx-errors");
        assert_eq!(
            run(&tool, &request(Path::new("a.md"), out.path(), &[])),
            Err(ConversionError::UnsupportedInput { extension: "md".into() })
        );
        let cancel = CancelToken::new();
        cancel.cancel();
        let req = request(&fixture("slides.pdf"), out.path(), &[]);
        assert_eq!(tool.run(&req, &NoProgress, &cancel), Err(ConversionError::Cancelled));
        assert_eq!(std::fs::read_dir(out.path()).unwrap().count(), 0);
    }
}
