//! Bold and italic: read from the fonts, and put back on the final text of a block.
//!
//! The later stages work on plain strings (accents recomposed, hyphens removed, markers
//! split off), so the style is not carried through them. Instead each paragraph or list item
//! keeps the styled characters of its lines (its *source*), and when the block is emitted the
//! final text is matched against them character by character (see [`styled_inlines`]).

use std::ops::Range;

use outmark_core::Inline;
use unicode_normalization::UnicodeNormalization;

use super::lines::{Line, PageLines};

/// Bold and italic flags of a glyph.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
}

/// The characters of a block's lines with their style, whitespace left out.
pub(super) type Source = Vec<(char, Style)>;

/// A font this heavy or more is bold (600 is semibold). Without a `FontWeight` in the PDF,
/// PDFium estimates the weight from the stem width (`StemV`), so a very dark regular font
/// could pass it: none did in the real files tried.
const BOLD_WEIGHT: u32 = 600;
/// A text character is looked for this many source characters ahead. What the text lacks is
/// a list marker, a hyphen removed at a line end, or a loose accent recomposed.
const LOOKAHEAD: usize = 12;

/// Math fonts set every variable in italic: that is notation, not emphasis. Their bold
/// (`\mathbf`, a bold symbol) is kept.
const MATH_FONTS: [&str; 7] = ["cmmi", "cmsy", "cmex", "msam", "msbm", "math", "symbol"];
/// TeX fonts give their style in the name (`CMBX10` bold, `CMTI10` italic).
const TEX_BOLD: [&str; 3] = ["cmbx", "cmssbx", "cmb1"];
const TEX_ITALIC: [&str; 6] = ["cmti", "cmsl", "cmbxti", "cmbxsl", "cmssi", "cmitt"];

/// The style of a font, from its name and from what the PDF says of it.
///
/// Many PDFs, those written by LaTeX in particular, do not set the weight or the italic flag,
/// so the name counts too: `Arial,Bold`, `Times-BoldItalic`, `MinionPro-It`, `CMBX10`. The
/// subset prefix of an embedded font (`ABCDEF+`) is ignored.
pub fn font_style(name: &str, weight: Option<u32>, italic_flag: bool, bold_flag: bool) -> Style {
    let name = name.rsplit('+').next().unwrap_or(name).to_lowercase();
    // the style part of the name: after the last `-` or `,`, without a trailing `MT` or `PS`
    let suffix = name.rsplit(['-', ',']).next().unwrap_or(&name);
    let suffix = suffix.strip_suffix("mt").or_else(|| suffix.strip_suffix("ps")).unwrap_or(suffix);
    let has_suffix = suffix.len() < name.len();

    // `bold` and `italic` are safe anywhere in the name; shorter words only in the style part
    // (`Academy` holds `demi`)
    let bold_name = name.contains("bold")
        || (has_suffix && ["black", "heavy", "demi", "bd"].iter().any(|w| suffix.contains(w)))
        || TEX_BOLD.iter().any(|t| name.starts_with(t));
    let italic_name = ["italic", "oblique", "kursiv"].iter().any(|w| name.contains(w))
        || (has_suffix && (suffix.ends_with("it") || suffix.contains("ital") || suffix.contains("obl")))
        || TEX_ITALIC.iter().any(|t| name.starts_with(t));
    let math = MATH_FONTS.iter().any(|m| name.contains(m));

    Style {
        bold: bold_name || bold_flag || weight.is_some_and(|w| w >= BOLD_WEIGHT),
        italic: !math && (italic_name || italic_flag),
    }
}

/// The style the body text is set in. A document set entirely in bold (or italic) does not
/// mark it: only what differs from the body is emphasis.
pub(super) fn plain_style(pages: &[PageLines]) -> Style {
    let (mut total, mut bold, mut italic) = (0usize, 0usize, 0usize);
    for g in pages.iter().flat_map(|p| &p.lines).flat_map(|l| &l.glyphs) {
        if g.ch.is_whitespace() || g.mono {
            continue;
        }
        total += 1;
        bold += usize::from(g.style.bold);
        italic += usize::from(g.style.italic);
    }
    Style { bold: bold * 2 > total, italic: italic * 2 > total }
}

/// Adds the styled characters of `line` to `source`, relative to the body style `plain`.
pub(super) fn push_line(source: &mut Source, line: &Line, plain: Style) {
    for g in line.glyphs.iter().filter(|g| !g.ch.is_whitespace()) {
        let style = Style { bold: g.style.bold && !plain.bold, italic: g.style.italic && !plain.italic };
        source.push((g.ch, style));
    }
}

/// The letter without its accents, to match `ó` in the text with the `o` of the source. The
/// dotless `ı` of LaTeX fonts (the `í` of `\'{\i}`) counts as `i`.
fn base(c: char) -> char {
    let c = if c == '\u{0131}' { 'i' } else { c };
    std::iter::once(c).nfd().next().unwrap_or(c)
}

/// The inlines of `text`: plain text, with `Strong` and `Emphasis` where `source` says so.
///
/// Each character of the text is looked for a little ahead in the source, and further on when
/// the text skipped a long stretch (see [`resync`]); one that is not found takes the style of
/// the character before it. Spaces follow [`resolve_spaces`]. A run with no letter or
/// digit (a bold bullet, a lone full stop) is left plain, and so is punctuation that would
/// keep a marker from working (see [`move_edge_punctuation`]). Without any style, the result
/// is a single `Text`, as before styles were read.
pub(super) fn styled_inlines(text: &str, source: &[(char, Style)]) -> Vec<Inline> {
    let chars: Vec<char> = text.chars().collect();
    let mut styles: Vec<Style> = Vec::with_capacity(chars.len());
    let (mut next, mut last) = (0usize, Style::default());
    for (i, &c) in chars.iter().enumerate() {
        if c.is_whitespace() {
            styles.push(Style::default()); // set by `resolve_spaces`
            continue;
        }
        if let Some(offset) = find_near(c, source, next) {
            last = source[next + offset].1;
            next += offset + 1;
        } else if !next_is_near(&chars[i + 1..], source, next) {
            // the next character is lost too: the text skipped a long stretch, not one odd
            // character (those keep the previous style and the place in the source)
            if let Some(found) = resync(&chars[i..], source, next) {
                last = source[found].1;
                next = found + 1;
            }
        }
        styles.push(last);
    }
    resolve_spaces(&chars, &mut styles);
    // a run with no letter or digit (a bold bullet, a lone full stop) is left plain
    let mut start = 0;
    while start < chars.len() {
        let end = (start..chars.len()).find(|&j| styles[j] != styles[start]).unwrap_or(chars.len());
        if !chars[start..end].iter().any(|c| c.is_alphanumeric()) {
            styles[start..end].fill(Style::default());
        }
        start = end;
    }
    move_edge_punctuation(&chars, &mut styles);
    resolve_spaces(&chars, &mut styles);
    nest(&chars, &styles)
}

/// Where `c` is among the [`LOOKAHEAD`] source characters from `next`, as an offset.
fn find_near(c: char, source: &[(char, Style)], next: usize) -> Option<usize> {
    let wanted = base(c);
    let window = &source[next.min(source.len())..(next + LOOKAHEAD).min(source.len())];
    window.iter().position(|(s, _)| base(*s) == wanted)
}

/// Whether the next visible character of `rest` is among the source characters from `next`.
/// At the end of the text there is nothing to lose: `true`.
fn next_is_near(rest: &[char], source: &[(char, Style)], next: usize) -> bool {
    rest.iter().find(|c| !c.is_whitespace()).is_none_or(|c| find_near(*c, source, next).is_some())
}

/// How many characters of the text must match in a row to pick up the source again further
/// on than [`LOOKAHEAD`].
const RESYNC_CHARS: usize = 3;

/// Where the source picks up again when the text skipped more than [`LOOKAHEAD`] of its
/// characters (the dot leaders of a line outside an index, for instance): the first position
/// from `from` on where the next [`RESYNC_CHARS`] characters of `rest` follow one another.
/// `None` near the end of the text, where too few characters are left to be sure.
fn resync(rest: &[char], source: &[(char, Style)], from: usize) -> Option<usize> {
    let wanted: Vec<char> = rest.iter().filter(|c| !c.is_whitespace()).take(RESYNC_CHARS).map(|c| base(*c)).collect();
    if wanted.len() < RESYNC_CHARS {
        return None;
    }
    (from..source.len().saturating_sub(RESYNC_CHARS - 1))
        .find(|&j| source[j..j + RESYNC_CHARS].iter().zip(&wanted).all(|((s, _), w)| base(*s) == *w))
}

/// A space is bold (or italic) only when the characters on both sides of it are, so markers
/// never wrap a space at their edge.
fn resolve_spaces(chars: &[char], styles: &mut [Style]) {
    for i in 0..chars.len() {
        if !chars[i].is_whitespace() {
            continue;
        }
        let before = (0..i).rev().find(|&j| !chars[j].is_whitespace()).map(|j| styles[j]);
        let after = (i + 1..chars.len()).find(|&j| !chars[j].is_whitespace()).map(|j| styles[j]);
        styles[i] = match (before, after) {
            (Some(a), Some(b)) => Style { bold: a.bold && b.bold, italic: a.italic && b.italic },
            _ => Style::default(),
        };
    }
}

/// Markdown does not open a `*` that has a letter before it and a punctuation mark after it
/// (`2*.`), nor close one that has a punctuation mark before it and a letter after it
/// (`.*a`): the asterisks would show. In those two places the punctuation at the edge of the
/// styled run takes the style of the letter on the other side. (A marker next to a space
/// always works: spaces are never moved.)
fn move_edge_punctuation(chars: &[char], styles: &mut [Style]) {
    let punct = |c: char| !c.is_alphanumeric() && !c.is_whitespace();
    for i in 1..chars.len() {
        let (before, after) = (styles[i - 1], styles[i]);
        let opens = (after.bold && !before.bold) || (after.italic && !before.italic);
        let closes = (before.bold && !after.bold) || (before.italic && !after.italic);
        if opens && punct(chars[i]) && chars[i - 1].is_alphanumeric() {
            let mut j = i;
            while j < chars.len() && styles[j] == after && punct(chars[j]) {
                styles[j] = before;
                j += 1;
            }
        }
        if closes && punct(chars[i - 1]) && chars[i].is_alphanumeric() {
            let mut k = i;
            while k > 0 && styles[k - 1] == before && punct(chars[k - 1]) {
                styles[k - 1] = after;
                k -= 1;
            }
        }
    }
}

/// Consecutive positions where `key` gives the same value.
fn ranges(styles: &[Style], key: impl Fn(&Style) -> bool) -> Vec<(bool, Range<usize>)> {
    let mut out: Vec<(bool, Range<usize>)> = Vec::new();
    for (i, style) in styles.iter().enumerate() {
        match out.last_mut() {
            Some((value, range)) if *value == key(style) => range.end = i + 1,
            _ => out.push((key(style), i..i + 1)),
        }
    }
    out
}

/// The inlines of styled characters: italic outermost and bold inside it, so a change of bold
/// within an italic phrase never puts two delimiters side by side (`**a***b*`).
fn nest(chars: &[char], styles: &[Style]) -> Vec<Inline> {
    let mut out = Vec::new();
    for (italic, outer) in ranges(styles, |s| s.italic) {
        let mut inner = Vec::new();
        for (bold, range) in ranges(&styles[outer.clone()], |s| s.bold) {
            let text = Inline::Text(chars[outer.start + range.start..outer.start + range.end].iter().collect());
            inner.push(if bold { Inline::Strong(vec![text]) } else { text });
        }
        if italic {
            out.push(Inline::Emphasis(inner));
        } else {
            out.extend(inner);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAIN: Style = Style { bold: false, italic: false };
    const BOLD: Style = Style { bold: true, italic: false };
    const ITALIC: Style = Style { bold: false, italic: true };

    fn source(parts: &[(&str, Style)]) -> Source {
        parts
            .iter()
            .flat_map(|(t, s)| t.chars().filter(|c| !c.is_whitespace()).map(move |c| (c, *s)))
            .collect()
    }

    fn text(t: &str) -> Inline {
        Inline::Text(t.to_string())
    }

    #[test]
    fn styles_come_from_the_font_name() {
        let bold = |n: &str| font_style(n, None, false, false).bold;
        let italic = |n: &str| font_style(n, None, false, false).italic;
        assert!(bold("Arial,Bold") && bold("Arial-BoldMT") && bold("ABCDEF+CMBX10") && bold("Helvetica-Black"));
        assert!(bold("MinionPro-Bd") && bold("LMRoman10-Bold"));
        assert!(!bold("Arial") && !bold("CMR10") && !bold("Calibri") && !bold("Lato-Regular"));
        assert!(italic("Times-Italic") && italic("TimesNewRomanPS-ItalicMT") && italic("MinionPro-It"));
        assert!(italic("MinionPro-BoldIt") && italic("ABCDEF+CMTI10") && italic("Helvetica-Oblique"));
        assert!(italic("CMSL10") && italic("CMBXTI10"));
        assert!(!italic("Helvetica-Light") && !italic("Arial") && !italic("CMR10") && !italic("Calibri"));
        let both = font_style("Arial,BoldItalic", None, false, false);
        assert!(both.bold && both.italic);
    }

    #[test]
    fn styles_come_from_the_pdf_flags_too() {
        assert!(font_style("F1", Some(700), false, false).bold);
        assert!(font_style("F1", Some(600), false, false).bold);
        assert!(!font_style("F1", Some(400), false, false).bold);
        assert!(font_style("F1", None, false, true).bold);
        assert!(font_style("F1", None, true, false).italic);
    }

    #[test]
    fn math_fonts_are_not_emphasis_but_keep_their_bold() {
        assert_eq!(font_style("ABCDEF+CMMI10", None, true, false), PLAIN);
        assert_eq!(font_style("CambriaMath", None, true, false), PLAIN);
        assert_eq!(font_style("NewCMMath-Bold", None, true, false), BOLD);
    }

    #[test]
    fn short_style_words_count_only_in_the_style_part_of_the_name() {
        let bold = |n: &str| font_style(n, None, false, false).bold;
        assert!(!bold("Academy-Regular") && !bold("Blackadder") && !bold("Heavyweight"));
        assert!(bold("Futura-DemiBold") && bold("Helvetica-Black") && bold("Avenir-Heavy"));
    }

    #[test]
    fn the_source_is_picked_up_again_after_a_long_skipped_stretch() {
        // dot leaders removed from the text: far more than the lookahead
        let dots = ".".repeat(40);
        let src = source(&[("Tema 1", BOLD), (&dots, PLAIN), (" 5 Texto normal", PLAIN)]);
        assert_eq!(
            styled_inlines("Tema 1 5 Texto normal", &src),
            vec![Inline::Strong(vec![text("Tema 1")]), text(" 5 Texto normal")]
        );
    }

    #[test]
    fn one_odd_character_does_not_send_the_source_ahead() {
        // LaTeX `í`: a loose accent and a dotless i; and a character the source lacks (`X`).
        // Neither may make the match jump to a later `software`.
        let src = source(&[("aqu\u{00B4}\u{0131} el ", PLAIN), ("software", ITALIC), (" y el software", PLAIN)]);
        assert_eq!(
            styled_inlines("aquí el software y el software", &src),
            vec![text("aquí el "), Inline::Emphasis(vec![text("software")]), text(" y el software")]
        );
        assert_eq!(
            styled_inlines("aquX el software y el software", &src),
            vec![text("aquX el "), Inline::Emphasis(vec![text("software")]), text(" y el software")]
        );
    }

    #[test]
    fn a_letterless_run_left_plain_does_not_break_a_marker() {
        // the bold full stop becomes plain first; then `a**.b**` must not come out
        let src = source(&[("a", PLAIN), (".", BOLD), ("b", ITALIC)]);
        let out = styled_inlines("a.b", &src);
        assert_eq!(out, vec![text("a."), Inline::Emphasis(vec![text("b")])]);
    }

    #[test]
    fn unstyled_text_is_a_single_text() {
        let src = source(&[("Hola mundo", PLAIN)]);
        assert_eq!(styled_inlines("Hola mundo", &src), vec![text("Hola mundo")]);
    }

    #[test]
    fn bold_and_italic_words_are_marked_without_the_spaces() {
        let src = source(&[("Una ", PLAIN), ("palabra clave", BOLD), (" y otra ", PLAIN), ("cursiva", ITALIC), (".", PLAIN)]);
        assert_eq!(
            styled_inlines("Una palabra clave y otra cursiva.", &src),
            vec![
                text("Una "),
                Inline::Strong(vec![text("palabra clave")]),
                text(" y otra "),
                Inline::Emphasis(vec![text("cursiva")]),
                text("."),
            ]
        );
    }

    #[test]
    fn bold_italic_nests_both() {
        let both = Style { bold: true, italic: true };
        let src = source(&[("muy ", PLAIN), ("importante", both)]);
        assert_eq!(
            styled_inlines("muy importante", &src),
            vec![text("muy "), Inline::Emphasis(vec![Inline::Strong(vec![text("importante")])])]
        );
    }

    #[test]
    fn bold_inside_an_italic_phrase_is_nested_in_it() {
        let both = Style { bold: true, italic: true };
        let src = source(&[("una ", ITALIC), ("frase", both), (" larga", ITALIC)]);
        assert_eq!(
            styled_inlines("una frase larga", &src),
            vec![Inline::Emphasis(vec![text("una "), Inline::Strong(vec![text("frase")]), text(" larga")])]
        );
    }

    #[test]
    fn punctuation_next_to_a_letter_leaves_the_styled_run() {
        // `2*. Como*` would not open: the full stop takes the style of the digit before it
        let src = source(&[("obtenido, ", ITALIC), ("1012", PLAIN), (". Como", ITALIC)]);
        assert_eq!(
            styled_inlines("obtenido, 1012. Como", &src),
            vec![Inline::Emphasis(vec![text("obtenido,")]), text(" 1012. "), Inline::Emphasis(vec![text("Como")])]
        );
        // and `.*a` would not close: the bracket takes the style of the letter after it
        let src = source(&[("(dato)", BOLD), ("s", PLAIN)]);
        assert_eq!(styled_inlines("(dato)s", &src), vec![Inline::Strong(vec![text("(dato")]), text(")s")]);
    }

    #[test]
    fn a_removed_hyphen_a_marker_and_a_loose_accent_keep_the_alignment() {
        // source as the glyphs come: marker, loose accent, hyphen at the line end
        let src = source(&[("1. La ", PLAIN), ("introducci\u{00B4}on", BOLD), (" es pre-", PLAIN), ("via", PLAIN)]);
        assert_eq!(
            styled_inlines("La introducción es previa", &src),
            vec![text("La "), Inline::Strong(vec![text("introducción")]), text(" es previa")]
        );
    }

    #[test]
    fn a_run_without_letters_stays_plain() {
        let src = source(&[("Fin", PLAIN), (".", BOLD), (" Otra ", PLAIN), ("•", BOLD)]);
        assert_eq!(styled_inlines("Fin. Otra •", &src), vec![text("Fin. Otra •")]);
    }

    #[test]
    fn text_missing_from_the_source_takes_the_previous_style() {
        assert_eq!(styled_inlines("abc", &[]), vec![text("abc")]);
        let src = source(&[("ab", BOLD)]);
        assert_eq!(styled_inlines("abX", &src), vec![Inline::Strong(vec![text("abX")])]);
    }

    #[test]
    fn a_body_set_in_bold_is_not_marked() {
        use crate::pdf_reader::glyphs::Glyph;
        use std::sync::Arc;
        let glyph = |ch: char, bold: bool| Glyph {
            ch,
            left: 0.0,
            right: 1.0,
            bottom: 0.0,
            top: 1.0,
            size: 10.0,
            font: Arc::from("F"),
            mono: false,
            style: Style { bold, italic: false },
        };
        let mut glyphs: Vec<Glyph> = "abcdef".chars().map(|c| glyph(c, true)).collect();
        glyphs.push(glyph('x', false));
        let line = Line::from_glyphs(1, glyphs).unwrap();
        let pages = vec![PageLines { number: 1, width: 100.0, height: 100.0, bottom: 0.0, lines: vec![line] }];
        let plain = plain_style(&pages);
        assert_eq!(plain, BOLD);
        let mut src = Source::new();
        push_line(&mut src, &pages[0].lines[0], plain);
        assert!(src.iter().all(|(_, s)| *s == PLAIN));
    }
}
