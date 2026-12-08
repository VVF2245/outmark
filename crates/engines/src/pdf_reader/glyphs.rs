//! Stage 1: every character of a page with its position, font and size.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use outmark_core::ConversionError;
use pdfium_render::prelude::{PdfFontWeight, PdfPageIndex};
use unicode_normalization::UnicodeNormalization;

use super::pdfium::{PdfSource, PdfiumLocation, with_document};
use super::style::{Style, font_style};

/// A character with the data the later stages need. Coordinates are PDF points,
/// origin at the bottom-left of the page.
#[derive(Debug, Clone, PartialEq)]
pub struct Glyph {
    pub ch: char,
    pub left: f32,
    pub right: f32,
    pub bottom: f32,
    pub top: f32,
    /// Effective size in points (font size scaled by the text matrix).
    pub size: f32,
    /// Shared between all glyphs of the same font (a page can have thousands).
    pub font: Arc<str>,
    pub mono: bool,
    /// Bold and italic, from the font (see [`font_style`]).
    pub style: Style,
}

/// All usable glyphs of one page, in content-stream order.
#[derive(Debug, Clone, PartialEq)]
pub struct PageGlyphs {
    /// 1-based page number.
    pub number: u32,
    pub width: f32,
    pub height: f32,
    /// y of the bottom edge of the visible page box (crop box, else media box). It is not 0
    /// when the page box does not start at the origin; glyph coordinates are not shifted.
    pub bottom: f32,
    pub glyphs: Vec<Glyph>,
}

/// Text turned more than this many degrees away from the page's main direction
/// (axis labels, watermarks) is dropped.
const MAX_ANGLE_DEGREES: f32 = 5.0;

/// Angular distance in degrees between two angles, in `0..=180`.
fn angular_distance(a: f32, b: f32) -> f32 {
    let d = (a - b).rem_euclid(360.0);
    d.min(360.0 - d)
}

/// Keeps the glyphs that run in the page's dominant direction.
///
/// The direction is measured, not assumed to be 0 degrees: PDFium reports angles in the
/// page's own space, so a page stored with `/Rotate 90` has all its text at 90 degrees.
/// Limitation: later stages assume horizontal lines, so such pages still read poorly.
fn keep_dominant_direction(raw: Vec<(Glyph, f32)>) -> Vec<Glyph> {
    // Histogram in 5-degree buckets; ties go to the smallest angle (deterministic).
    let mut buckets: BTreeMap<i32, usize> = BTreeMap::new();
    for (_, angle) in &raw {
        let bucket = (angle.rem_euclid(360.0) / MAX_ANGLE_DEGREES).round() as i32;
        *buckets.entry(bucket).or_default() += 1;
    }
    let mut dominant = 0.0;
    let mut best = 0;
    for (bucket, count) in buckets {
        if count > best {
            best = count;
            dominant = bucket as f32 * MAX_ANGLE_DEGREES;
        }
    }
    raw.into_iter()
        .filter(|(_, angle)| angular_distance(*angle, dominant) <= MAX_ANGLE_DEGREES)
        .map(|(glyph, _)| glyph)
        .collect()
}

/// Extracts the glyphs of pages `first..=last` (1-based). `last == 0` means "to the end".
///
/// A range that does not fit the document is an error, not an empty result.
pub fn extract_pages(
    location: &PdfiumLocation,
    source: PdfSource<'_>,
    first: u32,
    last: u32,
) -> Result<Vec<PageGlyphs>, ConversionError> {
    extract_pages_with(location, source, first, last, &|_, _| true)
}

/// Like [`extract_pages`], calling `keep_going(pages_read, pages_to_read)` before each page.
/// Returning `false` stops the work with `Cancelled`, so a long document can be cancelled
/// (and its progress shown) between pages.
pub fn extract_pages_with(
    location: &PdfiumLocation,
    source: PdfSource<'_>,
    first: u32,
    last: u32,
    keep_going: &dyn Fn(u32, u32) -> bool,
) -> Result<Vec<PageGlyphs>, ConversionError> {
    with_document(location, source, |document| {
        let total = document.pages().len() as u32;
        if total == 0 {
            return Err(ConversionError::Corrupt);
        }
        let first = first.max(1);
        let end = if last == 0 { total } else { last };
        if first > end || first > total {
            return Err(ConversionError::InvalidPageRange { first, last, total });
        }
        let end = end.min(total);

        let mut fonts: HashMap<String, Arc<str>> = HashMap::new();
        let mut pages = Vec::new();

        // Only the requested pages are loaded.
        for number in first..=end {
            if !keep_going(pages.len() as u32, end - first + 1) {
                return Err(ConversionError::Cancelled);
            }
            let page = document
                .pages()
                .get((number - 1) as PdfPageIndex)
                .map_err(|e| ConversionError::Internal { message: format!("page {number}: {e:?}") })?;
            let text = page
                .text()
                .map_err(|e| ConversionError::Internal { message: format!("page {number}: {e:?}") })?;

            // The style is read once per font and page. Not for the whole document: generated
            // names (`T3Font_0`, `F1`) can stand for different fonts on different pages.
            let mut styles: HashMap<String, Style> = HashMap::new();
            let mut raw: Vec<(Glyph, f32)> = Vec::new();
            let all = text.chars();
            let mut chars = all.iter().peekable();
            while let Some(c) = chars.next() {
                // Synthetic characters (line ends PDFium adds) are not part of the document.
                if c.is_generated().unwrap_or(false) {
                    continue;
                }
                let next_unit = chars.peek().map(|n| n.unicode_value());
                let (decoded, joined) = decode_unit(c.unicode_value(), next_unit);
                let low_half = if joined { chars.next() } else { None };
                let Some(ch) = decoded.map(plain_math_letter) else { continue };
                // PDFium writes U+0002 for the hyphen that ends a line broken inside a word.
                // Keep it as a hyphen: `join_lines` removes it again when the word is rejoined.
                let ch = if ch == '' { '-' } else { ch };
                if ch.is_control() {
                    continue;
                }
                let size = c.scaled_font_size().value;
                // Size 0 is how some rotated text shows up with the scaled size.
                if size <= 0.0 {
                    continue;
                }
                // the box of a joined character may be on either half, or split between them
                let low_box = low_half
                    .and_then(|h| h.loose_bounds().ok())
                    .filter(|b| b.width().value > 0.0 && b.height().value > 0.0);
                let Some(bounds) = c.loose_bounds().ok().or(low_box) else { continue };
                let (mut left, mut right) = (bounds.left().value, bounds.right().value);
                let (mut bottom, mut top) = (bounds.bottom().value, bounds.top().value);
                if let Some(more) = low_box {
                    left = left.min(more.left().value);
                    right = right.max(more.right().value);
                    bottom = bottom.min(more.bottom().value);
                    top = top.max(more.top().value);
                }
                let name = c.font_name();
                let style = match styles.get(&name) {
                    Some(style) => *style,
                    None => {
                        let weight = c.font_weight().map(weight_value);
                        let style = font_style(&name, weight, c.font_is_italic(), c.font_is_bold_reenforced());
                        styles.insert(name.clone(), style);
                        style
                    }
                };
                let font = match fonts.get(&name) {
                    Some(shared) => shared.clone(),
                    None => {
                        let shared: Arc<str> = Arc::from(name.as_str());
                        fonts.insert(name, shared.clone());
                        shared
                    }
                };
                let angle = c.angle_degrees().unwrap_or(0.0);
                raw.push((
                    Glyph {
                        ch,
                        left,
                        right,
                        bottom,
                        top,
                        size,
                        font,
                        mono: c.font_is_fixed_pitch(),
                        style,
                    },
                    angle,
                ));
            }
            pages.push(PageGlyphs {
                number,
                width: page.width().value,
                height: page.height().value,
                bottom: page
                    .boundaries()
                    .crop()
                    .or_else(|_| page.boundaries().media())
                    .map(|b| b.bounds.bottom().value)
                    .unwrap_or(0.0),
                glyphs: keep_dominant_direction(raw),
            });
        }
        Ok(pages)
    })
}

/// The character PDFium reports as the UTF-16 code unit `unit`, joined with `next` when the
/// two are the halves of a character beyond U+FFFF: math letters such as 𝐴 (U+1D434) come as
/// `0xD835 0xDC34`, and each half on its own is not a character. Returns the character and
/// whether `next` was used.
fn decode_unit(unit: u32, next: Option<u32>) -> (Option<char>, bool) {
    match (unit, next) {
        (0xD800..=0xDBFF, Some(low @ 0xDC00..=0xDFFF)) => {
            (char::from_u32(0x10000 + ((unit - 0xD800) << 10) + (low - 0xDC00)), true)
        }
        _ => (char::from_u32(unit), false),
    }
}

/// Math letters written as plain letters: italic `𝐴`, bold `𝐀`, sans-serif, monospace and their
/// digits and Greek letters (`𝜋` -> `π`), and the italic `ℎ` (U+210E). They only differ in
/// style, which Markdown cannot show, and as plain letters they read and search well.
///
/// Script, fraktur and double-struck letters stay as they are: they mean something else
/// (`ℝ` is the real numbers, not `R`).
fn plain_math_letter(c: char) -> char {
    let code = c as u32;
    let styled = matches!(code, 0x1D400..=0x1D7FF) || c == '\u{210E}';
    // script, bold script, fraktur, double-struck, bold fraktur; double-struck digits
    let distinct = matches!(code, 0x1D49C..=0x1D59F | 0x1D7D8..=0x1D7E1);
    if !styled || distinct {
        return c;
    }
    let mut plain = std::iter::once(c).nfkc();
    match (plain.next(), plain.next()) {
        (Some(single), None) => single,
        _ => c,
    }
}

/// The numeric weight (400 regular, 700 bold) of a PDFium weight.
fn weight_value(weight: PdfFontWeight) -> u32 {
    match weight {
        PdfFontWeight::Weight100 => 100,
        PdfFontWeight::Weight200 => 200,
        PdfFontWeight::Weight300 => 300,
        PdfFontWeight::Weight400Normal => 400,
        PdfFontWeight::Weight500 => 500,
        PdfFontWeight::Weight600 => 600,
        PdfFontWeight::Weight700Bold => 700,
        PdfFontWeight::Weight800 => 800,
        PdfFontWeight::Weight900 => 900,
        PdfFontWeight::Custom(value) => value,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pdf_reader::test_support;

    fn text_of(page: &PageGlyphs) -> String {
        page.glyphs.iter().map(|g| g.ch).collect()
    }

    fn glyph(ch: char) -> Glyph {
        Glyph {
            ch,
            left: 0.0,
            right: 1.0,
            bottom: 0.0,
            top: 1.0,
            size: 10.0,
            font: Arc::from("F"),
            mono: false,
            style: Style::default(),
        }
    }

    #[test]
    fn extracts_text_sizes_and_page_dimensions() {
        let Some(location) = test_support::pdfium() else { return };
        let pdf = test_support::pdf_from_markdown("# Título\n\nHola mundo con texto de cuerpo.\n");

        let pages = extract_pages(&location, PdfSource::Bytes(&pdf), 1, 0).unwrap();

        assert_eq!(pages.len(), 1);
        let page = &pages[0];
        assert_eq!(page.number, 1);
        assert!((page.width - 595.0).abs() < 2.0 && (page.height - 842.0).abs() < 2.0, "A4 expected");
        let text = text_of(page);
        assert!(text.contains("Título"), "{text}");
        assert!(text.contains("cuerpo"), "{text}");

        let heading = page.glyphs.iter().find(|g| g.ch == 'T').unwrap();
        let body = page.glyphs.iter().find(|g| g.ch == 'H').unwrap();
        assert!(heading.size > body.size, "heading {} vs body {}", heading.size, body.size);
        assert!(!heading.font.is_empty());
    }

    #[test]
    fn glyphs_of_the_same_font_share_one_allocation() {
        let Some(location) = test_support::pdfium() else { return };
        let pdf = test_support::pdf_from_markdown("abc def ghi\n");
        let pages = extract_pages(&location, PdfSource::Bytes(&pdf), 1, 0).unwrap();
        let glyphs = &pages[0].glyphs;
        assert!(Arc::ptr_eq(&glyphs[0].font, &glyphs[1].font));
    }

    #[test]
    fn monospaced_fonts_are_flagged() {
        let Some(location) = test_support::pdfium() else { return };
        let pdf = test_support::pdf_from_markdown("```\ncodigo\n```\n\nprosa\n");
        let pages = extract_pages(&location, PdfSource::Bytes(&pdf), 1, 0).unwrap();
        let glyphs = &pages[0].glyphs;
        assert!(glyphs.iter().find(|g| g.ch == 'c').unwrap().mono);
        assert!(!glyphs.iter().find(|g| g.ch == 'p').unwrap().mono);
    }

    fn long_pdf() -> Vec<u8> {
        let body = (1..=150).map(|i| format!("linea {i}\n\n")).collect::<String>();
        test_support::pdf_from_markdown(&body)
    }

    #[test]
    fn page_range_is_respected() {
        let Some(location) = test_support::pdfium() else { return };
        let pdf = long_pdf();
        let all = extract_pages(&location, PdfSource::Bytes(&pdf), 1, 0).unwrap();
        assert!(all.len() >= 3, "expected several pages, got {}", all.len());
        let second = extract_pages(&location, PdfSource::Bytes(&pdf), 2, 2).unwrap();
        assert_eq!(second.len(), 1);
        assert_eq!(second[0].number, 2);
        // A last page beyond the end is clamped, not an error.
        let tail = extract_pages(&location, PdfSource::Bytes(&pdf), 2, 999).unwrap();
        assert_eq!(tail.len(), all.len() - 1);
    }

    #[test]
    fn extraction_can_be_stopped_between_pages_and_reports_progress() {
        use std::cell::RefCell;
        let Some(location) = test_support::pdfium() else { return };
        let pdf = long_pdf();
        let calls = RefCell::new(Vec::new());

        // stop before the third page
        let result = extract_pages_with(&location, PdfSource::Bytes(&pdf), 1, 0, &|read, total| {
            calls.borrow_mut().push((read, total));
            read < 2
        });

        assert_eq!(result, Err(ConversionError::Cancelled));
        let calls = calls.into_inner();
        assert_eq!(calls.len(), 3, "asked before pages 1, 2 and 3: {calls:?}");
        assert_eq!(calls[0].0, 0);
        assert_eq!(calls[2].0, 2);
        assert!(calls.iter().all(|(_, total)| *total >= 3));
    }

    #[test]
    fn invalid_page_ranges_are_errors() {
        let Some(location) = test_support::pdfium() else { return };
        let pdf = test_support::pdf_from_markdown("hola\n");
        assert_eq!(
            extract_pages(&location, PdfSource::Bytes(&pdf), 10, 3),
            Err(ConversionError::InvalidPageRange { first: 10, last: 3, total: 1 })
        );
        assert_eq!(
            extract_pages(&location, PdfSource::Bytes(&pdf), 5, 0),
            Err(ConversionError::InvalidPageRange { first: 5, last: 0, total: 1 })
        );
    }

    #[test]
    fn off_axis_text_is_dropped_on_an_upright_page() {
        let raw = vec![
            (glyph('a'), 0.0),
            (glyph('b'), 1.0),
            (glyph('c'), 359.0),
            (glyph('y'), 90.0), // rotated axis label
        ];
        let kept: String = keep_dominant_direction(raw).iter().map(|g| g.ch).collect();
        assert_eq!(kept, "abc");
    }

    #[test]
    fn a_rotated_page_keeps_its_own_text() {
        // Page stored with /Rotate 90: all text reads at 90 degrees. It must not vanish.
        let raw = vec![(glyph('a'), 90.0), (glyph('b'), 90.0), (glyph('x'), 0.0)];
        let kept: String = keep_dominant_direction(raw).iter().map(|g| g.ch).collect();
        assert_eq!(kept, "ab");
    }

    #[test]
    fn the_two_halves_of_a_math_letter_make_one_character() {
        assert_eq!(decode_unit(0xD835, Some(0xDC34)), (Some('\u{1D434}'), true));
        assert_eq!(decode_unit(0x41, Some(0xDC34)), (Some('A'), false));
        // a half on its own is still not a character
        assert_eq!(decode_unit(0xD835, Some(0x41)), (None, false));
        assert_eq!(decode_unit(0xD835, None), (None, false));
    }

    #[test]
    fn math_letters_become_plain_letters_but_not_the_ones_with_another_meaning() {
        let plain: String = "\u{1D434}\u{1D44F}\u{210E}\u{1D400}\u{1D5BA}\u{1D68A}\u{1D70B}\u{1D7CF}"
            .chars()
            .map(plain_math_letter)
            .collect();
        assert_eq!(plain, "AbhAaaπ1");
        // double-struck, fraktur, script; and ordinary text and symbols
        for kept in ['\u{211D}', '\u{1D538}', '\u{1D504}', '\u{1D49C}', '\u{1D7D8}', 'ℏ', '⋅', 'é', 'Z'] {
            assert_eq!(plain_math_letter(kept), kept);
        }
    }

    #[test]
    fn no_glyphs_is_fine() {
        assert!(keep_dominant_direction(Vec::new()).is_empty());
    }

    #[test]
    fn angular_distance_wraps_around() {
        assert_eq!(angular_distance(359.0, 1.0), 2.0);
        assert_eq!(angular_distance(0.0, 180.0), 180.0);
    }
}
