//! PDF -> `Document`: what every tool that reads a PDF shares, from its options to the document
//! with its images. Each tool then only writes the document in its own format.
//!
//! Two modes: slides (every page is a slide, see `outmark_engines::pdf_reader::slides`) and
//! notes (running text, see `outmark_engines::pdf_reader::notes`). The `mode` option picks one;
//! `auto` looks at the page orientation and reports what it chose.
//!
//! Limit: the glyphs of the whole page range are held in memory at once (about 60 bytes
//! per character, so a 500-page book takes a few tens of MB). The slide heuristics need
//! document-wide statistics (body size, repeated footers), so the conversion cannot
//! stream page by page without reading the PDF twice.

use std::path::Path;

use outmark_core::{
    CancelToken, ConversionError, ConversionRequest, ConversionWarning, Document, OptionChoice, OptionKind, OptionSpec,
};
use outmark_engines::pdf_reader::images::{
    ExtractedMedia, GRAPHIC_PAGE_SHAPES, RENDER_WIDTH_PX, add_media, extract_media, filter_images, render_pages,
};
use outmark_engines::pdf_reader::notes::{NoteOptions, notes_to_document};
use outmark_engines::pdf_reader::repeated::RepeatedText;
use outmark_engines::pdf_reader::slides::{SlideOptions, slides_to_document};
use outmark_engines::pdf_reader::{PageLines, PdfSource, PdfiumLocation, extract_pages_with, group_lines};

/// The extensions these tools accept.
pub(crate) const PDF_EXTENSIONS: [&str; 1] = ["pdf"];

/// A page number option: 0 (the default) means "no limit".
fn page_option(request: &ConversionRequest, key: &str) -> u32 {
    request.number_option(key).unwrap_or(0.0).max(0.0).round() as u32
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Auto,
    Notes,
    Slides,
}

impl Mode {
    fn from_option(request: &ConversionRequest) -> Self {
        match request.text_option("mode") {
            Some("notes") => Self::Notes,
            Some("slides") => Self::Slides,
            _ => Self::Auto,
        }
    }
}

/// What to do with the images of the PDF.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ImagesMode {
    /// Embedded images, and a picture of each slide that holds a diagram (slides mode).
    Auto,
    Embedded,
    /// Like `Auto`, but icons and repeated logos are kept too.
    All,
    None,
}

impl ImagesMode {
    fn from_option(request: &ConversionRequest) -> Self {
        match request.text_option("images") {
            Some("embedded") => Self::Embedded,
            Some("all") => Self::All,
            Some("none") => Self::None,
            _ => Self::Auto,
        }
    }
}

/// The `repeatedText` option. Anything unknown is the default.
fn repeated_text_option(request: &ConversionRequest) -> RepeatedText {
    match request.text_option("repeatedText") {
        Some("margins") => RepeatedText::Margins,
        Some("none") => RepeatedText::Keep,
        _ => RepeatedText::FirstOnly,
    }
}

fn warning(code: &str, detail: String, page: Option<u32>) -> ConversionWarning {
    ConversionWarning { code: code.to_string(), detail, page }
}

/// Most pages portrait: running text. Otherwise (landscape, or an even split): slides.
fn looks_like_notes(pages: &[PageLines]) -> bool {
    let portrait = pages.iter().filter(|p| p.height > p.width).count();
    portrait * 2 > pages.len()
}

/// How to read the PDF, from the options of the request.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PdfReadOptions {
    first: u32,
    last: u32,
    repeated: RepeatedText,
    mode: Mode,
    images: ImagesMode,
}

impl PdfReadOptions {
    pub(crate) fn from_request(request: &ConversionRequest) -> Self {
        Self {
            first: page_option(request, "firstPage"),
            last: page_option(request, "lastPage"),
            repeated: repeated_text_option(request),
            mode: Mode::from_option(request),
            images: ImagesMode::from_option(request),
        }
    }
}

/// The options `PdfReadOptions` reads, for the descriptor of the tool. Their texts are
/// translation keys, like every label of a descriptor. `images_help` starts the keys that explain
/// the image choices (`<images_help>.auto.help`): where the images go depends on the output.
pub(crate) fn pdf_option_specs(images_help: &str) -> Vec<OptionSpec> {
    // The first and last page share a row; 0 means "no limit" and the UI shows `zero`.
    let page = |key: &str, label: &str, zero: &str| OptionSpec {
        key: key.to_string(),
        label: label.to_string(),
        help: Some(format!("{label}.help")),
        group: Some("option.pages".to_string()),
        kind: OptionKind::Number {
            min: 0.0,
            max: 100_000.0,
            default: 0.0,
            step: 1.0,
            zero_label: Some(zero.to_string()),
        },
        per_file: true,
    };
    vec![
        OptionSpec {
            key: "mode".to_string(),
            label: "option.mode".to_string(),
            help: None,
            group: None,
            kind: OptionKind::Choice {
                choices: ["auto", "notes", "slides"]
                    .iter()
                    .map(|m| OptionChoice {
                        value: m.to_string(),
                        label: format!("mode.{m}"),
                        help: Some(format!("mode.{m}.help")),
                    })
                    .collect(),
                default: "auto".to_string(),
            },
            per_file: false,
        },
        OptionSpec {
            key: "images".to_string(),
            label: "option.images".to_string(),
            help: None,
            group: None,
            kind: OptionKind::Choice {
                choices: ["auto", "embedded", "all", "none"]
                    .iter()
                    .map(|m| OptionChoice {
                        value: m.to_string(),
                        label: format!("images.{m}"),
                        help: Some(format!("{images_help}.{m}.help")),
                    })
                    .collect(),
                default: "auto".to_string(),
            },
            per_file: false,
        },
        page("firstPage", "option.firstPage", "pages.first"),
        page("lastPage", "option.lastPage", "pages.last"),
        OptionSpec {
            key: "repeatedText".to_string(),
            label: "option.repeatedText".to_string(),
            help: None,
            group: None,
            kind: OptionKind::Choice {
                choices: ["margins", "page", "none"]
                    .iter()
                    .map(|m| OptionChoice {
                        value: m.to_string(),
                        label: format!("repeatedText.{m}"),
                        help: Some(format!("repeatedText.{m}.help")),
                    })
                    .collect(),
                default: "page".to_string(),
            },
            per_file: false,
        },
    ]
}

/// Reads one PDF into a document with its images, plus the warnings for the report. `done`
/// gets the progress of this file, up to 0.8: the rest is for writing the result.
pub(crate) fn read_pdf(
    pdfium: &PdfiumLocation,
    input: &Path,
    options: PdfReadOptions,
    done: &dyn Fn(f32),
    cancel: &CancelToken,
) -> Result<(Document, Vec<ConversionWarning>), ConversionError> {
    let mut warnings = Vec::new();
    // Reading is half of the work; it reports and can be cancelled between pages.
    let pages = extract_pages_with(pdfium, PdfSource::Path(input), options.first, options.last, &|read, of| {
        done(0.5 * read as f32 / of.max(1) as f32);
        !cancel.is_cancelled()
    })?;
    done(0.5);
    cancel.check()?;

    let pages: Vec<PageLines> = pages.into_iter().map(group_lines).collect();

    let mut media = ExtractedMedia::default();
    if options.images != ImagesMode::None {
        media = extract_media(pdfium, PdfSource::Path(input), options.first, options.last, &|_, _| {
            !cancel.is_cancelled()
        })?;
        if options.images != ImagesMode::All {
            let dropped = filter_images(&mut media.pages);
            if dropped > 0 {
                warnings.push(warning("imagesSkipped", dropped.to_string(), None));
            }
        }
        if media.failed > 0 {
            warnings.push(warning("imagesFailed", media.failed.to_string(), None));
        }
    }
    let has_images = media.pages.iter().any(|p| !p.images.is_empty());
    if !has_images && pages.iter().all(|page| page.lines.is_empty()) {
        return Err(ConversionError::NoExtractableText);
    }
    let notes = match options.mode {
        Mode::Notes => true,
        Mode::Slides => false,
        Mode::Auto => {
            let notes = looks_like_notes(&pages);
            warnings.push(ConversionWarning {
                code: if notes { "modeChosenNotes" } else { "modeChosenSlides" }.to_string(),
                detail: String::new(),
                page: None,
            });
            notes
        }
    };
    let (mut document, mut text_warnings) = if notes {
        notes_to_document(&pages, NoteOptions { repeated: options.repeated })
    } else {
        slides_to_document(&pages, SlideOptions { repeated: options.repeated })
    };

    // A slide with a diagram is drawn with shapes, not images: it gets a picture.
    let mut renders = Vec::new();
    if !notes && matches!(options.images, ImagesMode::Auto | ImagesMode::All) {
        let graphic: Vec<u32> =
            media.pages.iter().filter(|p| p.graphics >= GRAPHIC_PAGE_SHAPES).map(|p| p.number).collect();
        if !graphic.is_empty() {
            renders = render_pages(pdfium, PdfSource::Path(input), &graphic, RENDER_WIDTH_PX)?;
            for (number, _) in &renders {
                warnings.push(warning("pageRendered", String::new(), Some(*number)));
            }
        }
    }
    // a page with pictures is not empty
    text_warnings.retain(|w| {
        w.code != "emptySlide"
            || !w.page.is_some_and(|n| {
                renders.iter().any(|(r, _)| *r == n)
                    || media.pages.iter().any(|p| p.number == n && !p.images.is_empty())
            })
    });
    add_media(&mut document, &media.pages, &renders);
    warnings.extend(text_warnings);
    done(0.8);
    Ok((document, warnings))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::default_values;
    use outmark_core::OptionValue;

    fn request(options: impl IntoIterator<Item = (String, OptionValue)>) -> ConversionRequest {
        ConversionRequest {
            tool_id: "any".into(),
            inputs: vec![],
            output_dir: None,
            options: options.into_iter().collect(),
        }
    }

    /// The defaults are written twice: in the specs, for the UI, and in the `_` arms here.
    #[test]
    fn a_request_without_options_uses_the_defaults_the_ui_shows() {
        let shown = request(default_values(&pdf_option_specs("images")));
        assert_eq!(PdfReadOptions::from_request(&request([])), PdfReadOptions::from_request(&shown));
    }

    #[test]
    fn page_options_are_rounded_and_never_negative() {
        let request = request([
            ("firstPage".to_string(), OptionValue::Number(-3.0)),
            ("lastPage".to_string(), OptionValue::Number(2.6)),
        ]);
        assert_eq!(page_option(&request, "firstPage"), 0);
        assert_eq!(page_option(&request, "lastPage"), 3);
        assert_eq!(page_option(&request, "missing"), 0);
    }
}
