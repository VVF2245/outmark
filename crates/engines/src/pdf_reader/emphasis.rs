//! The styled characters of a block's lines (its *source*), for `style::styled_inlines`.
//!
//! Kept apart from `style` because it works on lines: `style` is used by `glyphs`, which
//! `lines` is built on, and the modules must depend on one another in one direction only.

use super::lines::{Line, PageLines};
use super::style::{Source, Style};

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pdf_reader::glyphs::Glyph;
    use std::sync::Arc;

    const PLAIN: Style = Style { bold: false, italic: false };
    const BOLD: Style = Style { bold: true, italic: false };

    #[test]
    fn a_body_set_in_bold_is_not_marked() {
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
