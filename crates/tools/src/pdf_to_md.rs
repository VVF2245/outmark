//! PDF -> Markdown tool: reads the PDF (see `pdf_document`) and writes a `.md` with its images.

use std::io::Write;
use std::path::{Path, PathBuf};

use outmark_core::{
    CancelToken, ConversionError, ConversionOutcome, ConversionReport, ConversionRequest, Progress, Tool, ToolCategory,
    ToolDescriptor,
};
use outmark_engines::markdown_writer::{MarkdownOutput, to_markdown};
use outmark_engines::pdf_reader::PdfiumLocation;

use crate::config::ToolsConfig;
use crate::paths::{check_extension, claim_dir, claim_path, output_path};
use crate::pdf_document::{PDF_EXTENSIONS, PdfReadOptions, pdf_option_specs, read_pdf};

pub struct PdfToMd {
    pdfium: PdfiumLocation,
}

impl PdfToMd {
    pub const ID: &'static str = "pdf_to_md";

    pub fn new(config: &ToolsConfig) -> Self {
        Self { pdfium: config.pdfium.clone() }
    }
}

/// The folder that goes with `<stem>.md`: `<stem>_images`.
fn images_dir_name(markdown: &Path) -> String {
    format!("{}_images", markdown.file_stem().unwrap_or_default().to_string_lossy())
}

/// Writes the images and then the Markdown text into the already claimed `file`.
fn write_markdown(file: &mut std::fs::File, folder: &Path, markdown: &MarkdownOutput) -> std::io::Result<()> {
    for image in &markdown.images {
        let path = folder.join(&image.path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, &image.data)?;
    }
    file.write_all(markdown.text.as_bytes())
}

/// Name and description are translation keys, like every label of a descriptor.
impl Tool for PdfToMd {
    fn descriptor(&self) -> ToolDescriptor {
        ToolDescriptor {
            id: Self::ID.to_string(),
            name: "tool.pdfToMd.name".to_string(),
            description: "tool.pdfToMd.description".to_string(),
            category: ToolCategory::Convert,
            inputs: PDF_EXTENSIONS.iter().map(|e| e.to_string()).collect(),
            outputs: vec!["md".to_string()],
            options: pdf_option_specs("images"),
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

            // Claim `<name>.md` only if `<name>_images` is free too (a leftover folder from
            // an earlier run must not have its images overwritten).
            let mut wanted = output_path(input, request.output_dir.as_deref(), "md");
            // A conversion with images gets a folder of its own (the `.md` and its images
            // folder inside), so Downloads is not filled with loose pictures.
            let mut own_folder = None;
            if !document.assets.is_empty() {
                let parent = wanted.parent().map(Path::to_path_buf).unwrap_or_default();
                let stem = input.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                let folder = claim_dir(&parent, &stem)?;
                wanted = folder.join(wanted.file_name().unwrap_or_default());
                own_folder = Some(folder);
            }
            let folder_free = |md: &Path| {
                let folder = md.parent().map(Path::to_path_buf).unwrap_or_else(PathBuf::new);
                !folder.join(images_dir_name(md)).exists()
            };
            let (target, mut file) = match claim_path(&wanted, &folder_free) {
                Ok(claimed) => claimed,
                Err(e) => {
                    if let Some(folder) = &own_folder {
                        let _ = std::fs::remove_dir(folder);
                    }
                    return Err(e.into());
                }
            };
            let images_dir = images_dir_name(&target);
            let markdown = to_markdown(&document, &images_dir);

            let folder = target.parent().map(Path::to_path_buf).unwrap_or_default();
            if let Err(e) = write_markdown(&mut file, &folder, &markdown) {
                // do not leave half of the output behind
                let _ = std::fs::remove_file(&target);
                if !markdown.images.is_empty() {
                    let _ = std::fs::remove_dir_all(folder.join(&images_dir));
                }
                if let Some(own) = &own_folder {
                    let _ = std::fs::remove_dir(own); // only if empty
                }
                return Err(e.into());
            }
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
    use outmark_core::{NoProgress, OptionKind, OptionValue};
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    fn fixture(name: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/pdf").join(name)
    }

    fn tool() -> Option<PdfToMd> {
        Some(PdfToMd { pdfium: pdfium()? })
    }

    fn request(input: &Path, out_dir: &Path, options: &[(&str, OptionValue)]) -> ConversionRequest {
        ConversionRequest {
            tool_id: PdfToMd::ID.into(),
            inputs: vec![input.to_string_lossy().into_owned()],
            output_dir: Some(out_dir.to_string_lossy().into_owned()),
            options: options.iter().map(|(k, v)| (k.to_string(), v.clone())).collect::<BTreeMap<_, _>>(),
        }
    }

    fn run(tool: &PdfToMd, req: &ConversionRequest) -> Result<ConversionOutcome, ConversionError> {
        tool.run(req, &NoProgress, &CancelToken::new())
    }

    #[test]
    fn the_descriptor_offers_pdf_in_markdown_out_and_page_options() {
        let descriptor = PdfToMd { pdfium: PdfiumLocation::new(vec![]) }.descriptor();
        assert_eq!(descriptor.id, "pdf_to_md");
        assert_eq!(descriptor.inputs, ["pdf"]);
        assert_eq!(descriptor.outputs, ["md"]);
        let keys: Vec<&str> = descriptor.options.iter().map(|o| o.key.as_str()).collect();
        assert_eq!(keys, ["mode", "images", "firstPage", "lastPage", "repeatedText"]);
        assert!(matches!(descriptor.options[0].kind, OptionKind::Choice { .. }));
        assert!(matches!(descriptor.options[2].kind, OptionKind::Number { step: 1.0, .. }));
    }

    #[test]
    fn the_slides_fixture_converts_to_the_golden_markdown() {
        let Some(tool) = tool() else { return };
        let out = TempDir::new("pdf-md-golden");

        // the golden file is shared with the engine tests, which remove only the margins
        let margins = [("repeatedText", OptionValue::Text("margins".into()))];
        let outcome = run(&tool, &request(&fixture("slides.pdf"), out.path(), &margins)).unwrap();

        assert_eq!(outcome.outputs.len(), 1);
        assert!(outcome.outputs[0].ends_with("slides.md"));
        let written = std::fs::read_to_string(&outcome.outputs[0]).unwrap();
        let golden = std::fs::read_to_string(fixture("slides.expected.md")).unwrap();
        assert_eq!(written, golden.replace("\r\n", "\n"));
        // auto mode says what it chose
        assert_eq!(outcome.report.warnings.len(), 1);
        assert_eq!(outcome.report.warnings[0].code, "modeChosenSlides");
    }

    #[test]
    fn a_page_range_converts_only_those_pages() {
        let Some(tool) = tool() else { return };
        let out = TempDir::new("pdf-md-range");
        let req = request(
            &fixture("slides.pdf"),
            out.path(),
            &[("firstPage", OptionValue::Number(2.0)), ("lastPage", OptionValue::Number(2.0))],
        );
        let outcome = run(&tool, &req).unwrap();
        let text = std::fs::read_to_string(&outcome.outputs[0]).unwrap();
        assert!(text.starts_with("## ¿Qué es una base de datos?"), "{text}");
        assert_eq!(text.matches("## ").count(), 1);
    }

    #[test]
    fn an_invalid_page_range_is_an_error() {
        let Some(tool) = tool() else { return };
        let out = TempDir::new("pdf-md-badrange");
        let req = request(&fixture("slides.pdf"), out.path(), &[("firstPage", OptionValue::Number(50.0))]);
        assert!(matches!(run(&tool, &req), Err(ConversionError::InvalidPageRange { first: 50, .. })));
    }

    #[test]
    fn headers_and_footers_stay_when_asked() {
        let Some(tool) = tool() else { return };
        let out = TempDir::new("pdf-md-furniture");
        let req = request(&fixture("slides.pdf"), out.path(), &[("repeatedText", OptionValue::Text("none".into()))]);
        let outcome = run(&tool, &req).unwrap();
        let text = std::fs::read_to_string(&outcome.outputs[0]).unwrap();
        assert!(text.contains("Bases de datos · Curso 2026"), "{text}");
    }

    #[test]
    fn each_repeated_text_choice_reaches_the_output_and_the_report() {
        let Some(tool) = tool() else { return };
        let out = TempDir::new("pdf-md-repeated");
        // (option, stamp count, slide footer count, removed lines in the report)
        let cases = [
            (None, 1, 1, Some("36")),
            (Some("margins"), 10, 0, None),
            (Some("something else"), 1, 1, Some("36")),
            (Some("page"), 1, 1, Some("36")),
            (Some("none"), 10, 8, None),
        ];
        for (value, stamps, footers, removed) in cases {
            let options: Vec<_> =
                value.map(|v| ("repeatedText", OptionValue::Text(v.to_string()))).into_iter().collect();
            let convert = |name: &str| {
                let outcome = run(&tool, &request(&fixture(name), out.path(), &options)).unwrap();
                (std::fs::read_to_string(&outcome.outputs[0]).unwrap(), outcome.report.warnings)
            };
            let (text, warnings) = convert("repeated.pdf");
            assert_eq!(text.matches("Calle Inventada").count(), stamps, "{value:?}");
            let found = warnings.iter().find(|w| w.code == "repeatedTextRemoved");
            assert_eq!(found.map(|w| w.detail.as_str()), removed, "{value:?}");

            let (slides, _) = convert("slides.pdf");
            assert_eq!(slides.matches("Bases de datos · Curso 2026").count(), footers, "{value:?}");
        }
    }

    #[test]
    fn nothing_is_reported_when_no_text_repeats() {
        let Some(tool) = tool() else { return };
        let out = TempDir::new("pdf-md-no-repeats");
        let req = request(&fixture("table.pdf"), out.path(), &[("repeatedText", OptionValue::Text("page".into()))]);
        let outcome = run(&tool, &req).unwrap();
        assert!(outcome.report.warnings.iter().all(|w| w.code != "repeatedTextRemoved"));
    }

    #[test]
    fn it_never_overwrites_an_existing_markdown() {
        let Some(tool) = tool() else { return };
        let out = TempDir::new("pdf-md-unique");
        let req = request(&fixture("table.pdf"), out.path(), &[]);
        let first = run(&tool, &req).unwrap();
        let second = run(&tool, &req).unwrap();
        assert!(first.outputs[0].ends_with("table.md"));
        assert!(second.outputs[0].ends_with("table (1).md"));
    }

    #[test]
    fn a_pdf_without_text_has_no_extractable_text() {
        let Some(tool) = tool() else { return };
        let out = TempDir::new("pdf-md-empty");
        // a valid PDF with one blank page and no text at all (like a scan without OCR)
        let pdf = outmark_engines::pdf::compile_typst("#set page(paper: \"a4\")\n#v(1cm)\n", Default::default()).unwrap();
        let input = out.path().join("blank.pdf");
        std::fs::write(&input, pdf).unwrap();
        let req = request(&input, out.path(), &[]);
        assert_eq!(run(&tool, &req), Err(ConversionError::NoExtractableText));
    }

    #[test]
    fn bad_inputs_have_typed_errors() {
        let Some(tool) = tool() else { return };
        let out = TempDir::new("pdf-md-errors");

        let wrong = out.path().join("a.docx");
        std::fs::write(&wrong, "x").unwrap();
        assert_eq!(
            run(&tool, &request(&wrong, out.path(), &[])),
            Err(ConversionError::UnsupportedInput { extension: "docx".into() })
        );

        let garbage = out.path().join("garbage.pdf");
        std::fs::write(&garbage, "this is not a pdf").unwrap();
        assert_eq!(run(&tool, &request(&garbage, out.path(), &[])), Err(ConversionError::Corrupt));

        let missing = out.path().join("missing.pdf");
        assert!(matches!(run(&tool, &request(&missing, out.path(), &[])), Err(ConversionError::Io { .. })));
    }

    #[test]
    fn cancelling_before_the_start_does_nothing() {
        // needs no PDFium: the check comes first
        let tool = PdfToMd { pdfium: PdfiumLocation::new(vec![]) };
        let out = TempDir::new("pdf-md-cancel");
        let cancel = CancelToken::new();
        cancel.cancel();
        let req = request(&fixture("slides.pdf"), out.path(), &[]);
        assert_eq!(tool.run(&req, &NoProgress, &cancel), Err(ConversionError::Cancelled));
        assert!(!out.path().join("slides.md").exists());
    }

    /// Cancels the job as soon as the tool reports its first progress.
    struct CancelOnProgress(CancelToken);

    impl Progress for CancelOnProgress {
        fn report(&self, _fraction: f32) {
            self.0.cancel();
        }
    }

    #[test]
    fn cancelling_while_pages_are_being_read_stops_before_the_end_and_leaves_no_file() {
        let Some(tool) = tool() else { return };
        let out = TempDir::new("pdf-md-cancel-mid");
        let cancel = CancelToken::new();
        let req = request(&fixture("notes.pdf"), out.path(), &[]);

        let result = tool.run(&req, &CancelOnProgress(cancel.clone()), &cancel);

        assert_eq!(result, Err(ConversionError::Cancelled));
        assert!(!out.path().join("notes.md").exists());
    }

    fn mode_chosen(outcome: &ConversionOutcome) -> Vec<&str> {
        let codes = outcome.report.warnings.iter().map(|w| w.code.as_str());
        codes.filter(|c| c.starts_with("modeChosen")).collect()
    }

    #[test]
    fn auto_picks_notes_for_portrait_pages_and_slides_for_landscape_ones() {
        let Some(tool) = tool() else { return };
        let out = TempDir::new("pdf-md-auto");

        let notes = run(&tool, &request(&fixture("notes.pdf"), out.path(), &[])).unwrap();
        assert_eq!(mode_chosen(&notes), ["modeChosenNotes"]);

        let slides = run(&tool, &request(&fixture("slides.pdf"), out.path(), &[])).unwrap();
        assert_eq!(mode_chosen(&slides), ["modeChosenSlides"]);
    }

    #[test]
    fn a_forced_mode_is_used_and_not_reported() {
        let Some(tool) = tool() else { return };
        let out = TempDir::new("pdf-md-forced");
        let forced = |mode: &str| [("mode", OptionValue::Text(mode.to_string()))];

        // portrait pages forced to slides: one section per page, no heading levels from sizes
        let as_slides = run(&tool, &request(&fixture("notes.pdf"), out.path(), &forced("slides"))).unwrap();
        assert!(mode_chosen(&as_slides).is_empty());
        let text = std::fs::read_to_string(&as_slides.outputs[0]).unwrap();
        assert!(!text.contains("
# "), "{text}");

        let as_notes = run(&tool, &request(&fixture("notes.pdf"), out.path(), &forced("notes"))).unwrap();
        assert!(mode_chosen(&as_notes).is_empty());
        let text = std::fs::read_to_string(&as_notes.outputs[0]).unwrap();
        assert!(text.contains("# "), "{text}");
    }

    fn codes(outcome: &ConversionOutcome) -> Vec<&str> {
        outcome.report.warnings.iter().map(|w| w.code.as_str()).collect()
    }

    #[test]
    fn a_pdf_with_a_photo_gets_its_own_folder_with_the_image_inside() {
        let Some(tool) = tool() else { return };
        let out = TempDir::new("pdf-md-photo");
        let outcome = run(&tool, &request(&fixture("images.pdf"), out.path(), &[])).unwrap();

        let md = PathBuf::from(&outcome.outputs[0]);
        assert_eq!(md.parent().unwrap(), out.path().join("images"));
        let text = std::fs::read_to_string(&md).unwrap();
        assert!(text.contains("![p1-1](images_images/img-1.png)"), "{text}");
        assert!(out.path().join("images/images_images/img-1.png").is_file());
        // the repeated logo was dropped, and the report says so
        assert!(codes(&outcome).contains(&"imagesSkipped"), "{:?}", codes(&outcome));
        // a second conversion does not mix with the first
        let again = run(&tool, &request(&fixture("images.pdf"), out.path(), &[])).unwrap();
        assert_eq!(PathBuf::from(&again.outputs[0]).parent().unwrap(), out.path().join("images (1)"));
    }

    #[test]
    fn all_images_keeps_the_repeated_logo() {
        let Some(tool) = tool() else { return };
        let out = TempDir::new("pdf-md-all");
        let auto = run(&tool, &request(&fixture("images.pdf"), out.path(), &[])).unwrap();
        let all = run(&tool, &request(&fixture("images.pdf"), out.path(), &[("images", OptionValue::Text("all".into()))])).unwrap();

        let count = |outcome: &ConversionOutcome| {
            std::fs::read_to_string(&outcome.outputs[0]).unwrap().matches("![").count()
        };
        // auto keeps only the photo and drops one logo per page
        let logos: usize = auto
            .report
            .warnings
            .iter()
            .find(|w| w.code == "imagesSkipped")
            .and_then(|w| w.detail.parse().ok())
            .expect("imagesSkipped with a count");
        assert_eq!(count(&auto), 1);
        assert!(logos >= 2, "{logos}");
        // all keeps the photo and every logo, and has nothing to report
        assert!(!codes(&all).contains(&"imagesSkipped"), "{:?}", codes(&all));
        assert_eq!(count(&all), 1 + logos);
    }

    #[test]
    fn without_images_the_result_stays_loose() {
        let Some(tool) = tool() else { return };
        let out = TempDir::new("pdf-md-loose");
        let outcome = run(&tool, &request(&fixture("images.pdf"), out.path(), &[("images", OptionValue::Text("none".into()))])).unwrap();
        assert_eq!(PathBuf::from(&outcome.outputs[0]), out.path().join("images.md"));
        assert!(!out.path().join("images_images").exists());
    }

    #[test]
    fn a_slide_with_a_diagram_gets_a_picture_in_auto_and_all_modes() {
        let Some(tool) = tool() else { return };
        let out = TempDir::new("pdf-md-diagram");

        let auto = run(&tool, &request(&fixture("diagram.pdf"), out.path(), &[])).unwrap();
        let warning = auto.report.warnings.iter().find(|w| w.code == "pageRendered").expect("pageRendered");
        assert_eq!(warning.page, Some(1));
        let md = PathBuf::from(&auto.outputs[0]);
        assert!(std::fs::read_to_string(&md).unwrap().contains("![p1](diagram_images/img-1.png)"));
        assert!(md.parent().unwrap().join("diagram_images/img-1.png").is_file());

        let all = run(&tool, &request(&fixture("diagram.pdf"), out.path(), &[("images", OptionValue::Text("all".into()))])).unwrap();
        let warning = all.report.warnings.iter().find(|w| w.code == "pageRendered").expect("pageRendered");
        assert_eq!(warning.page, Some(1));

        let embedded =
            run(&tool, &request(&fixture("diagram.pdf"), out.path(), &[("images", OptionValue::Text("embedded".into()))])).unwrap();
        assert!(!codes(&embedded).contains(&"pageRendered"));
        assert!(PathBuf::from(&embedded.outputs[0]).ends_with("diagram.md"));
    }

    #[test]
    fn a_leftover_images_folder_makes_the_tool_pick_another_name() {
        let Some(tool) = tool() else { return };
        let out = TempDir::new("pdf-md-leftover");
        // `table.md` does not exist, but a folder from an earlier run does
        std::fs::create_dir_all(out.path().join("table_images")).unwrap();
        std::fs::write(out.path().join("table_images").join("img-1.png"), "old").unwrap();

        let outcome = run(&tool, &request(&fixture("table.pdf"), out.path(), &[])).unwrap();

        assert!(outcome.outputs[0].ends_with("table (1).md"), "{:?}", outcome.outputs);
        assert_eq!(std::fs::read(out.path().join("table_images").join("img-1.png")).unwrap(), b"old");
    }

    #[test]
    fn a_failed_write_leaves_no_empty_file_behind() {
        let Some(tool) = tool() else { return };
        let out = TempDir::new("pdf-md-nowrite");
        // an output folder that does not exist: nothing can be claimed there
        let missing = out.path().join("no-such-folder");
        let req = request(&fixture("table.pdf"), &missing, &[]);
        assert!(matches!(run(&tool, &req), Err(ConversionError::Io { .. })));
        assert!(!missing.exists());
    }
}
