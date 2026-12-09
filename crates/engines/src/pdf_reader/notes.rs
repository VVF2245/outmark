//! Notes mode: running text in portrait pages (class notes, articles, books).
//!
//! The structure comes from three signals: the size of a line (headings are bigger than the
//! body, and the distinct bigger sizes give the levels), the font (a monospaced run is code)
//! and the vertical and horizontal gaps (paragraph breaks, wrapped list items).
//!
//! A table of contents (dot leaders and page numbers) becomes a nested list (see `toc`).
//!
//! Lines are read in content-stream order: PDFs written by LaTeX list each column in turn.
//! That is not verified for files written by Word or InDesign.
//!
//! Bold and italic are kept in paragraphs and list items (see `style`); headings, index
//! entries and table cells are left plain.

use std::sync::Arc;

use outmark_core::{Block, BlockKind, ConversionWarning, Document, Inline};

use super::clean::{MarginBands, PARAGRAPH_GAP, body_size, join_lines, strip_dot_leaders};
use super::emphasis::{plain_style, push_line};
use super::lines::{Line, PageLines};
use super::repeated::{RepeatedText, lines_to_remove};
use super::slides::{Bullet, list_blocks, list_blocks_at, split_marker, text_start};
use super::style::{Source, Style, styled_inlines};
use super::tables::{self, TableSpan};
use super::toc::{self, TocLine, TocSpan};

/// Options of the notes conversion.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NoteOptions {
    /// Page numbers, running headers and footers, and other text repeated on many pages.
    pub repeated: RepeatedText,
}

/// A line this much bigger than the body may be a heading.
const HEADING_SIZE_FACTOR: f32 = 1.05;
/// Sizes closer than this (points) are the same heading level.
const SIZE_CLUSTER: f32 = 0.5;
/// A longer line is a paragraph set in a big size, not a heading.
const MAX_HEADING_CHARS: usize = 160;
/// In a document of at least this many pages, a size seen only on the first
/// [`TITLE_PAGE_SPAN`] pages, and on at most [`MAX_TITLE_PAGE_COUNT`] of them, is a title
/// page's, not a heading level (it would push the chapters down to level 3).
const MIN_PAGES_FOR_TITLE_PAGE: usize = 10;
const TITLE_PAGE_SPAN: u32 = 4;
const MAX_TITLE_PAGE_COUNT: usize = 3;
/// Markdown has six heading levels.
const MAX_HEADING_LEVEL: usize = 6;
/// A heading line closer than this (in line heights) below the previous one is the same heading.
const HEADING_WRAP_GAP: f32 = 1.4;
/// A line indented by more than this many line heights starts a new paragraph.
const INDENT_BREAK: f32 = 0.8;
/// A wrapped line must start within this many line heights of where the item text starts.
const HANGING_INDENT_TOLERANCE: f32 = 0.5;
/// A line this close (in body sizes) to the previous one, vertically, is the same text line.
const INLINE_RUN_OFFSET: f32 = 0.7;
/// A script (superscript, subscript) is set smaller than this fraction of the body.
const SCRIPT_SIZE_FACTOR: f32 = 0.9;
/// ...and this close horizontally to where the previous one ends (a word space after a
/// script, such as the `a` of `30.a`, can be about half a body size).
const INLINE_RUN_GAP: f32 = 0.6;
/// A numbered paragraph indents its first line; the other lines start at the column edge,
/// up to this many line heights to the left of the marker.
const FIRST_LINE_INDENT_MAX: f32 = 3.0;
/// Advance of a monospaced glyph, as a fraction of its size.
const MONO_ADVANCE: f32 = 0.6;
/// Line pitch as a fraction of the body size when it cannot be measured.
const DEFAULT_PITCH: f32 = 1.2;
/// A gap between lines smaller than this fraction of the body size is not the line pitch.
const MIN_PITCH: f32 = 0.9;

/// Converts running text into a [`Document`].
///
/// Warnings: `tableLowConfidence` for a table with missing cells, `tableHeaderJoined` for a
/// table whose header was joined from several lines, `tableCandidate` for a run of lines that
/// looks like a table but was left as text, and `repeatedTextRemoved` (see
/// [`RepeatedText::FirstOnly`]).
pub fn notes_to_document(pages: &[PageLines], options: NoteOptions) -> (Document, Vec<ConversionWarning>) {
    let body = body_size(pages);
    let plain = plain_style(pages);
    let (flags, repeated_warning) = lines_to_remove(
        pages,
        options.repeated,
        MarginBands::TopAndBottom,
        |lines| pitch_of(lines, body),
        |_| Vec::new(), // headings are bigger than the body, and that text always stays
    );

    let mut items: Vec<Item> = Vec::new();
    for (page, page_flags) in pages.iter().zip(&flags) {
        for (line, removed) in page.lines.iter().zip(page_flags) {
            if *removed {
                continue;
            }
            let (text, leader) = if line.mono {
                (line.text.trim_end().to_string(), false)
            } else {
                let fixed = super::clean::fix_loose_accents(line);
                let (text, leader) = strip_dot_leaders(&fixed);
                (text.trim().to_string(), leader)
            };
            if !text.trim().is_empty() {
                items.push(Item {
                    line,
                    more: Vec::new(),
                    text,
                    leader,
                    right: line.right,
                    small_tail: false,
                    parts: 1,
                });
            }
        }
    }
    if items.is_empty() {
        return (Document::default(), Vec::new());
    }
    let pitch = line_pitch(&items, body);

    // Indexes and tables first: their lines are entries and cells, not text, so they are not
    // merged or counted. Tables are searched in the stretches between the indexes.
    let indexes = find_indexes(&items, body);
    let mut split = Split::default();
    let mut remaining = items.into_iter();
    let mut taken = 0;
    for index in indexes {
        let before: Vec<Item> = remaining.by_ref().take(index.start - taken).collect();
        split.add_stretch(before, pitch, body);
        remaining.by_ref().take(index.end - index.start).for_each(drop);
        taken = index.end;
        split.placed.push((split.rest.len(), Placed::Index(index)));
    }
    split.add_stretch(remaining.collect(), pitch, body);
    let Split { rest, placed, candidates } = split;

    let sizes = heading_sizes(&rest, body);
    // the pitch of the running text: table rows are spaced differently
    let mut builder = Builder::new(line_pitch(&rest, body), plain);
    let mut next = 0;
    for (k, item) in rest.iter().enumerate() {
        while next < placed.len() && placed[next].0 == k {
            builder.push_placed(&placed[next].1);
            next += 1;
        }
        builder.push(item, classify(item, body, &sizes));
    }
    for (_, block) in &placed[next..] {
        builder.push_placed(block);
    }

    let tables = || {
        placed.iter().filter_map(|(_, p)| match p {
            Placed::Table(t) => Some(t),
            Placed::Index(_) => None,
        })
    };
    let mut warnings: Vec<ConversionWarning> = repeated_warning.into_iter().collect();
    warnings.extend(tables().filter(|t| t.low_confidence).map(|t| warning("tableLowConfidence", t.page)));
    warnings.extend(tables().filter(|t| t.joined_header).map(|t| warning("tableHeaderJoined", t.page)));
    warnings.extend(candidates.iter().map(|page| warning("tableCandidate", *page)));
    (Document { blocks: builder.finish(), ..Default::default() }, warnings)
}

fn warning(code: &str, page: u32) -> ConversionWarning {
    ConversionWarning { code: code.to_string(), detail: String::new(), page: Some(page) }
}

#[derive(Clone)]
struct Item<'a> {
    line: &'a Line,
    /// The lines merged into this one (a superscript and the text after it).
    more: Vec<&'a Line>,
    text: String,
    /// The line had dot leaders.
    leader: bool,
    /// Right edge of the text (it grows when a superscript is merged in).
    right: f32,
    /// The last part merged in was set smaller than the body (a superscript or subscript):
    /// the text that follows it continues the same line.
    small_tail: bool,
    /// How many lines of the page this item holds.
    parts: usize,
}

/// The indexes among `items`, as ranges of them.
///
/// They are searched with the superscripts already joined to their line, or an entry with one
/// would be cut in pieces. An index is often set bigger than the body, so the sizes are
/// compared with that of its own lines.
fn find_indexes(items: &[Item], body: f32) -> Vec<TocSpan> {
    let mut sizes: Vec<f32> = items.iter().filter(|i| i.leader).map(|i| i.line.size).collect();
    if sizes.is_empty() {
        return Vec::new();
    }
    sizes.sort_by(f32::total_cmp);
    let joined = merge_inline_runs(items.to_vec(), sizes[sizes.len() / 2].max(body));
    // where each joined item starts in `items`, and where the last one ends
    let mut starts = vec![0];
    for item in &joined {
        starts.push(starts[starts.len() - 1] + item.parts);
    }
    let lines: Vec<TocLine> =
        joined.iter().map(|i| TocLine { line: i.line, text: &i.text, leader: i.leader }).collect();
    let mut indexes = toc::detect(&lines);
    for index in &mut indexes {
        index.start = starts[index.start];
        index.end = starts[index.end];
    }
    indexes
}

/// A block whose lines were taken out of the running text.
enum Placed {
    Table(TableSpan),
    Index(TocSpan),
}

/// The running text and the blocks to put back into it.
#[derive(Default)]
struct Split<'a> {
    rest: Vec<Item<'a>>,
    /// (position in `rest` the block goes before, block)
    placed: Vec<(usize, Placed)>,
    /// Pages with something that looks like a table but was left as text.
    candidates: Vec<u32>,
}

impl<'a> Split<'a> {
    /// Takes the tables out of a stretch of lines; the others join the running text.
    fn add_stretch(&mut self, items: Vec<Item<'a>>, pitch: f32, body: f32) {
        let detection = {
            let lines: Vec<&Line> = items.iter().map(|i| i.line).collect();
            tables::detect(&lines, pitch)
        };
        let new: Vec<u32> =
            detection.candidates.into_iter().filter(|page| !self.candidates.contains(page)).collect();
        self.candidates.extend(new);
        let mut chunk: Vec<Item> = Vec::new();
        let mut upcoming = detection.tables.into_iter().peekable();
        for (index, item) in items.into_iter().enumerate() {
            if let Some(table) = upcoming.peek() {
                if index == table.start {
                    self.rest.extend(merge_inline_runs(std::mem::take(&mut chunk), body));
                    self.placed.push((self.rest.len(), Placed::Table(table.clone())));
                }
                if index >= table.start {
                    let end = table.end;
                    if index + 1 == end {
                        upcoming.next();
                    }
                    continue;
                }
            }
            chunk.push(item);
        }
        self.rest.extend(merge_inline_runs(chunk, body));
    }
}

/// A superscript or subscript (`2^n`) comes out of the line grouping as a line of its own,
/// a little higher or lower, and the rest of the sentence as another one. Text that starts
/// right where the previous item ends, only slightly above or below it, belongs to the same
/// line: it is merged (the position is that of the first part; the exponent is not marked).
///
/// One of the two must be small (the script itself, or the text right after it): two
/// body-size lines that happen to touch, like two columns with a narrow gutter, stay apart.
fn merge_inline_runs<'a>(items: Vec<Item<'a>>, body: f32) -> Vec<Item<'a>> {
    let mut out: Vec<Item<'a>> = Vec::with_capacity(items.len());
    for item in items {
        let merges = out.last().is_some_and(|prev| {
            let (a, b) = (prev.line, item.line);
            let offset = (a.baseline - b.baseline).abs();
            let gap = b.left - prev.right;
            let small = b.size < body * SCRIPT_SIZE_FACTOR;
            a.page == b.page
                && (small || prev.small_tail)
                && !a.mono
                && !b.mono
                && a.size <= body * HEADING_SIZE_FACTOR
                && b.size <= body * HEADING_SIZE_FACTOR
                && (offset > 0.0 || prev.small_tail)
                && offset <= INLINE_RUN_OFFSET * body
                && (-INLINE_RUN_GAP * body..=INLINE_RUN_GAP * body).contains(&gap)
        });
        if merges {
            let prev = out.last_mut().expect("checked above");
            prev.text.push(' ');
            prev.text.push_str(item.text.trim_start());
            prev.right = item.right;
            prev.leader |= item.leader;
            prev.parts += item.parts;
            prev.more.push(item.line);
            prev.more.extend(item.more);
            prev.small_tail = item.line.size < body * SCRIPT_SIZE_FACTOR;
        } else {
            out.push(item);
        }
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Heading(u8),
    Code,
    Body,
}

/// The distinct sizes bigger than the body, biggest first: index + 1 is the heading level.
///
/// The one-off sizes of a title page are left out (see [`MIN_PAGES_FOR_TITLE_PAGE`]): such a
/// line still reads as a heading, of the top level (see [`classify`]).
fn heading_sizes(items: &[Item], body: f32) -> Vec<f32> {
    let mut seen: Vec<(f32, u32)> = items
        .iter()
        .filter(|i| !i.line.mono && i.line.size > body * HEADING_SIZE_FACTOR && i.text.chars().count() <= MAX_HEADING_CHARS)
        .map(|i| (i.line.size, i.line.page))
        .collect();
    seen.sort_by(|a, b| b.0.total_cmp(&a.0));
    // (biggest size of the cluster, pages where it appears)
    let mut clusters: Vec<(f32, Vec<u32>)> = Vec::new();
    for (size, page) in seen {
        match clusters.last_mut() {
            Some((top, pages)) if *top - size <= SIZE_CLUSTER => {
                if !pages.contains(&page) {
                    pages.push(page);
                }
            }
            _ => clusters.push((size, vec![page])),
        }
    }
    let document_pages = {
        let mut p: Vec<u32> = items.iter().map(|i| i.line.page).collect();
        p.dedup(); // consecutive only: enough, items come in page order
        p.len()
    };
    // a size seen only on the first pages of a long document: a title page
    let first_page = items.first().map_or(0, |i| i.line.page);
    let front_only = |pages: &[u32]| {
        document_pages >= MIN_PAGES_FOR_TITLE_PAGE
            && pages.len() <= MAX_TITLE_PAGE_COUNT
            && pages.iter().all(|p| *p < first_page + TITLE_PAGE_SPAN)
    };
    let mut first = 0;
    while first + 1 < clusters.len() && front_only(&clusters[first].1) {
        first += 1;
    }
    clusters.iter().skip(first).take(MAX_HEADING_LEVEL).map(|(s, _)| *s).collect()
}

fn classify(item: &Item, body: f32, sizes: &[f32]) -> Kind {
    let line = item.line;
    if line.mono {
        return Kind::Code;
    }
    if line.size > body * HEADING_SIZE_FACTOR && item.text.chars().count() <= MAX_HEADING_CHARS {
        if let Some(index) = sizes.iter().position(|top| line.size >= top - SIZE_CLUSTER) {
            return Kind::Heading(index as u8 + 1);
        }
    }
    Kind::Body
}

/// The usual distance between the baselines of two consecutive lines of one paragraph.
fn line_pitch(items: &[Item], body: f32) -> f32 {
    pitch_of(&items.iter().map(|i| i.line).collect::<Vec<_>>(), body)
}

/// [`line_pitch`] of plain lines.
fn pitch_of(lines: &[&Line], body: f32) -> f32 {
    let mut gaps: Vec<f32> = lines
        .windows(2)
        .filter(|w| {
            let (a, b) = (w[0], w[1]);
            a.page == b.page && !a.mono && !b.mono && (a.size - b.size).abs() < 0.5
        })
        .map(|w| w[0].baseline - w[1].baseline)
        // lines never sit closer than their size: a smaller gap is a script or a formula part
        .filter(|gap| *gap > MIN_PITCH * body && *gap < 2.2 * body)
        .collect();
    if gaps.is_empty() {
        return DEFAULT_PITCH * body;
    }
    // The pitch breaks paragraphs and helps find tables and repeated text. Lower quartile, not
    // the median: paragraph gaps are bigger than line gaps. Rounded down: with four gaps or
    // fewer it is the smallest one.
    gaps.sort_by(f32::total_cmp);
    gaps[(gaps.len() - 1) / 4]
}

/// True when the text ends a sentence: the next line may then start a new paragraph.
fn ends_sentence(text: &str) -> bool {
    text.trim_end().chars().last().is_some_and(|c| ".!?:;\u{2026}\u{00BB}\u{201D}".contains(c))
}

#[derive(Clone, Copy)]
struct Previous {
    page: u32,
    baseline: f32,
}

struct Paragraph {
    page: u32,
    lines: Vec<String>,
    source: Source,
    /// Leftmost edge so far: a first line is indented, so a later line can lower it.
    min_left: f32,
}

struct Heading {
    page: u32,
    level: u8,
    lines: Vec<String>,
    size: f32,
    font: Arc<str>,
    baseline: f32,
}

struct CodeRow {
    left: f32,
    baseline: f32,
    size: f32,
    text: String,
}

struct Code {
    page: u32,
    rows: Vec<CodeRow>,
}

struct Builder {
    pitch: f32,
    /// The body style: only what differs from it is bold or italic.
    plain: Style,
    blocks: Vec<Block>,
    previous: Option<Previous>,
    paragraph: Option<Paragraph>,
    bullets: Vec<Bullet>,
    bullets_page: u32,
    heading: Option<Heading>,
    code: Option<Code>,
}

impl Builder {
    fn new(pitch: f32, plain: Style) -> Self {
        Self {
            pitch,
            plain,
            blocks: Vec::new(),
            previous: None,
            paragraph: None,
            bullets: Vec::new(),
            bullets_page: 0,
            heading: None,
            code: None,
        }
    }

    fn emit(&mut self, kind: BlockKind, page: u32) {
        let mut block = Block::new(kind);
        block.page = Some(page);
        self.blocks.push(block);
    }

    fn flush_paragraph(&mut self) {
        if let Some(p) = self.paragraph.take() {
            let text = join_lines(&p.lines);
            self.emit(BlockKind::Paragraph(styled_inlines(&text, &p.source)), p.page);
        }
    }

    fn flush_bullets(&mut self) {
        if !self.bullets.is_empty() {
            let page = self.bullets_page;
            for block in list_blocks(std::mem::take(&mut self.bullets)) {
                self.emit(block.kind, page);
            }
        }
    }

    fn flush_heading(&mut self) {
        if let Some(h) = self.heading.take() {
            let content = vec![Inline::Text(join_lines(&h.lines))];
            self.emit(BlockKind::Heading { level: h.level, content }, h.page);
        }
    }

    fn flush_code(&mut self) {
        if let Some(c) = self.code.take() {
            let code = code_text(&c.rows);
            self.emit(BlockKind::CodeBlock { lang: None, code }, c.page);
        }
    }

    fn finish(mut self) -> Vec<Block> {
        self.flush_heading();
        self.flush_code();
        self.flush_bullets();
        self.flush_paragraph();
        self.blocks
    }

    /// Emits a table or an index, closing whatever was open before it.
    fn push_placed(&mut self, placed: &Placed) {
        self.flush_heading();
        self.flush_code();
        self.flush_bullets();
        self.flush_paragraph();
        match placed {
            Placed::Table(table) => self.push_table(table),
            Placed::Index(index) => self.push_index(index),
        }
    }

    fn push_index(&mut self, index: &TocSpan) {
        for block in list_blocks_at(&index.entries, &index.levels) {
            self.emit(block.kind, index.page);
        }
        self.previous = Some(Previous { page: index.page, baseline: index.last_baseline });
    }

    fn push_table(&mut self, table: &TableSpan) {
        let cell = |text: &String| vec![Inline::Text(text.clone())];
        let header = table.header.iter().map(cell).collect();
        let rows = table.rows.iter().map(|row| row.iter().map(cell).collect()).collect();
        self.emit(BlockKind::Table { aligns: table.aligns.clone(), header, rows }, table.page);
        self.previous = Some(Previous { page: table.page, baseline: table.last_baseline });
    }

    fn push(&mut self, item: &Item, kind: Kind) {
        let line = item.line;
        match kind {
            Kind::Heading(level) => {
                self.flush_paragraph();
                self.flush_bullets();
                self.flush_code();
                let wraps = self.heading.as_ref().is_some_and(|h| {
                    let gap = h.baseline - line.baseline;
                    h.level == level
                        && h.page == line.page
                        && h.font == line.font
                        && (h.size - line.size).abs() < 0.5
                        && gap > 0.0
                        && gap <= HEADING_WRAP_GAP * line.size
                });
                if wraps {
                    let h = self.heading.as_mut().expect("a heading is open");
                    h.lines.push(item.text.clone());
                    h.baseline = line.baseline;
                } else {
                    self.flush_heading();
                    self.heading = Some(Heading {
                        page: line.page,
                        level,
                        lines: vec![item.text.clone()],
                        size: line.size,
                        font: line.font.clone(),
                        baseline: line.baseline,
                    });
                }
            }
            Kind::Code => {
                self.flush_heading();
                self.flush_paragraph();
                self.flush_bullets();
                let code = self.code.get_or_insert(Code { page: line.page, rows: Vec::new() });
                code.rows.push(CodeRow {
                    left: line.left,
                    baseline: line.baseline,
                    size: line.size,
                    text: item.text.clone(),
                });
            }
            Kind::Body => {
                self.flush_heading();
                self.flush_code();
                self.body_line(item);
            }
        }
        self.previous = Some(Previous { page: line.page, baseline: line.baseline });
    }

    /// The styled characters of an item: its line and those merged into it.
    fn source_of(&self, item: &Item) -> Source {
        let mut source = Source::new();
        for line in std::iter::once(item.line).chain(item.more.iter().copied()) {
            push_line(&mut source, line, self.plain);
        }
        source
    }

    fn body_line(&mut self, item: &Item) {
        let line = item.line;
        let (marker, rest) = split_marker(&item.text);
        // below the previous line on the same page: the usual flow; else a jump (next
        // column or page)
        let flowing = self.previous.is_some_and(|p| p.page == line.page && p.baseline - line.baseline > 0.0);
        let close = flowing
            && self.previous.is_some_and(|p| p.baseline - line.baseline <= PARAGRAPH_GAP * self.pitch);
        // a number that starts a line in the middle of a sentence is text, not a list item
        let mid_sentence = self.bullets.is_empty()
            && self.paragraph.as_ref().and_then(|p| p.lines.last()).is_some_and(|last| !ends_sentence(last));
        let marker = marker.filter(|m| !(m.ordered && close && mid_sentence));
        if let Some(marker) = marker {
            self.flush_paragraph();
            if self.bullets.is_empty() {
                self.bullets_page = line.page;
            }
            let text_left = text_start(line, &item.text, rest);
            let source = self.source_of(item);
            self.bullets.push(Bullet { marker, left: line.left, text_left, lines: vec![rest.to_string()], source });
            return;
        }

        if let Some(last) = self.bullets.last() {
            // wrapped under the item text (hanging indent), or, in a numbered paragraph with an
            // indented first line, back at the column edge
            let hanging = line.left > last.left + 0.3 * line.size
                && (line.left - last.text_left).abs() <= HANGING_INDENT_TOLERANCE * line.size;
            let first_line_indent = line.left < last.left - 0.3 * line.size
                && line.left >= last.left - FIRST_LINE_INDENT_MAX * line.size;
            let wraps = close && (hanging || first_line_indent);
            if wraps {
                let source = self.source_of(item);
                let bullet = self.bullets.last_mut().expect("a bullet is open");
                bullet.lines.push(item.text.clone());
                bullet.source.extend(source);
                return;
            }
            self.flush_bullets();
        }

        let mut new_column = false;
        if let Some(par) = &self.paragraph {
            let continues = if flowing {
                close && line.left - par.min_left <= INDENT_BREAK * line.size
            } else {
                // a column or page break inside a paragraph has no sentence end before it
                new_column = par.lines.last().is_some_and(|last| !ends_sentence(last));
                new_column
            };
            if !continues {
                self.flush_paragraph();
            }
        }
        let source = self.source_of(item);
        let par = self.paragraph.get_or_insert(Paragraph {
            page: line.page,
            lines: Vec::new(),
            source: Source::new(),
            min_left: line.left,
        });
        // the left edge of the paragraph is that of its current column
        par.min_left = if new_column { line.left } else { par.min_left.min(line.left) };
        par.lines.push(item.text.clone());
        par.source.extend(source);
    }
}

/// The text of a code block: indentation from the horizontal offsets, blank lines from the
/// vertical gaps. (Runs of spaces inside a line are read as one: the reader infers a space
/// per gap.)
fn code_text(rows: &[CodeRow]) -> String {
    let left = rows.iter().map(|r| r.left).fold(f32::INFINITY, f32::min);
    let pitch = rows
        .windows(2)
        .map(|w| w[0].baseline - w[1].baseline)
        .filter(|gap| *gap > 0.0)
        .fold(f32::INFINITY, f32::min);
    let mut out = String::new();
    for (i, row) in rows.iter().enumerate() {
        if i > 0 {
            out.push('\n');
            let gap = rows[i - 1].baseline - row.baseline;
            if pitch.is_finite() && gap > 0.0 {
                let blanks = (gap / pitch).round() as usize;
                for _ in 1..blanks.min(4) {
                    out.push('\n');
                }
            }
        }
        let indent = ((row.left - left) / (MONO_ADVANCE * row.size)).round().max(0.0) as usize;
        out.push_str(&" ".repeat(indent));
        out.push_str(row.text.trim_start());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(left: f32, baseline: f32, text: &str) -> CodeRow {
        CodeRow { left, baseline, size: 10.0, text: text.to_string() }
    }

    #[test]
    fn code_keeps_indentation_and_blank_lines() {
        let rows = [
            row(72.0, 700.0, "def f(x):"),
            row(84.0, 688.0, "return x"),
            row(72.0, 664.0, "f(1)"),
        ];
        assert_eq!(code_text(&rows), "def f(x):\n  return x\n\nf(1)");
    }

    fn text_line(text: &str, left: f32, baseline: f32, size: f32) -> Line {
        use crate::pdf_reader::glyphs::Glyph;
        let glyphs = text
            .chars()
            .enumerate()
            .map(|(i, ch)| Glyph {
                ch,
                left: left + i as f32 * size * 0.5,
                right: left + (i as f32 + 1.0) * size * 0.5,
                bottom: baseline,
                top: baseline + size,
                size,
                font: Arc::from("F"),
                mono: false,
                style: Default::default(),
            })
            .collect();
        Line::from_glyphs(1, glyphs).unwrap()
    }

    #[test]
    fn with_four_gaps_three_of_them_paragraph_breaks_the_pitch_is_the_line_gap() {
        // one wrapped paragraph (gap 14.7) and three paragraph breaks
        let lines: Vec<Line> = [742.7, 728.0, 707.3, 688.8, 666.1]
            .iter()
            .map(|baseline| text_line("texto de prueba", 70.0, *baseline, 11.0))
            .collect();
        let refs: Vec<&Line> = lines.iter().collect();
        assert!((pitch_of(&refs, 11.0) - 14.7).abs() < 0.01);
    }

    #[test]
    fn a_gap_smaller_than_the_body_is_not_the_pitch() {
        // a line only 6 pt below the previous one (a subscript left apart) among line gaps of 14.7
        let lines: Vec<Line> = [742.7, 728.0, 722.0, 707.3, 692.6]
            .iter()
            .map(|baseline| text_line("texto de prueba", 70.0, *baseline, 11.0))
            .collect();
        let refs: Vec<&Line> = lines.iter().collect();
        assert!((pitch_of(&refs, 11.0) - 14.7).abs() < 0.01);
    }

    fn item(line: &Line) -> Item<'_> {
        Item {
            line,
            more: Vec::new(),
            text: line.text.clone(),
            leader: false,
            right: line.right,
            small_tail: false,
            parts: 1,
        }
    }

    #[test]
    fn an_index_entry_cut_by_a_superscript_stays_one_entry() {
        // an index set bigger than the body; the second entry has a raised `2`
        let lines = vec![
            text_line("1 Terreno....... 3", 72.0, 700.0, 12.0),
            text_line("2 Riego por m", 72.0, 680.0, 12.0),
            text_line("2", 150.0, 684.0, 8.0),
            text_line("a goteo....... 4", 154.0, 680.0, 12.0),
            text_line("3 Abono....... 5", 72.0, 660.0, 12.0),
        ];
        let items: Vec<Item> = lines
            .iter()
            .map(|l| {
                let (text, leader) = strip_dot_leaders(&l.text);
                Item { text, leader, ..item(l) }
            })
            .collect();

        let indexes = find_indexes(&items, 10.0);

        assert_eq!(indexes.len(), 1);
        assert_eq!((indexes[0].start, indexes[0].end), (0, 5));
        let entries: Vec<String> = indexes[0].entries.iter().map(|e| e.lines.join(" ")).collect();
        assert_eq!(entries, ["1 Terreno 3", "2 Riego por m 2 a goteo 4", "3 Abono 5"]);
    }

    #[test]
    fn a_superscript_and_the_text_after_it_join_their_line() {
        let main = text_line("Con n bits, 2", 72.0, 700.0, 12.0);
        let script = text_line("n", main.right, 705.0, 8.0);
        let rest = text_line("valores.", script.right, 700.0, 12.0);
        let items = vec![item(&main), item(&script), item(&rest)];
        let merged = merge_inline_runs(items, 12.0);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].text, "Con n bits, 2 n valores.");
    }

    #[test]
    fn body_size_lines_that_touch_stay_apart() {
        // two columns with a narrow gutter, almost at the same height
        let left = text_line("end of the first column", 72.0, 700.0, 12.0);
        let right = text_line("start of the second", left.right + 2.0, 703.0, 12.0);
        let merged = merge_inline_runs(vec![item(&left), item(&right)], 12.0);
        assert_eq!(merged.len(), 2);
    }

    #[test]
    fn a_number_in_the_middle_of_a_sentence_is_not_a_list_item() {
        let first = text_line("the result is shown in", 72.0, 700.0, 12.0);
        let second = text_line("3. The next step", 72.0, 687.0, 12.0);
        let page = PageLines { number: 1, width: 595.0, height: 842.0, bottom: 0.0, lines: vec![first, second] };
        let (document, _) = notes_to_document(&[page], NoteOptions::default());
        assert_eq!(document.blocks.len(), 1);
        assert!(matches!(document.blocks[0].kind, BlockKind::Paragraph(_)));
    }

    /// A line made of cells (text, left x) with wide gaps between them.
    fn cells_line(cells: &[(&str, f32)], baseline: f32) -> Line {
        use crate::pdf_reader::glyphs::Glyph;
        let size = 10.0;
        let mut glyphs = Vec::new();
        for (text, left) in cells {
            for (i, ch) in text.chars().enumerate() {
                glyphs.push(Glyph {
                    ch,
                    left: left + i as f32 * size * 0.5,
                    right: left + (i as f32 + 1.0) * size * 0.5,
                    bottom: baseline,
                    top: baseline + size,
                    size,
                    font: Arc::from("F"),
                    mono: false,
                    style: Default::default(),
                });
            }
        }
        Line::from_glyphs(1, glyphs).unwrap()
    }

    fn table_page(rows: Vec<Line>) -> PageLines {
        PageLines { number: 1, width: 595.0, height: 842.0, bottom: 0.0, lines: rows }
    }

    #[test]
    fn a_table_becomes_a_block_and_a_missing_cell_is_reported_with_its_page() {
        let page = table_page(vec![
            cells_line(&[("Muestra", 50.0), ("Ensayo 1", 150.0), ("Ensayo 2", 250.0)], 700.0),
            cells_line(&[("Alfa", 50.0), ("0,69", 170.0), ("0,51", 270.0)], 686.0),
            cells_line(&[("Beta", 50.0), ("1,18", 270.0)], 672.0),
            cells_line(&[("Gamma", 50.0), ("3,40", 170.0), ("3,35", 270.0)], 658.0),
        ]);
        let (document, warnings) = notes_to_document(&[page], NoteOptions::default());
        assert_eq!(document.blocks.len(), 1);
        assert!(matches!(document.blocks[0].kind, BlockKind::Table { .. }));
        assert_eq!(document.blocks[0].page, Some(1));
        assert_eq!(warnings.len(), 1);
        assert_eq!((warnings[0].code.as_str(), warnings[0].page), ("tableLowConfidence", Some(1)));
    }

    #[test]
    fn a_run_of_two_rows_stays_text_and_is_reported() {
        let page = table_page(vec![
            cells_line(&[("Alfa", 50.0), ("0,69", 200.0)], 700.0),
            cells_line(&[("Beta", 50.0), ("1,20", 200.0)], 686.0),
        ]);
        let (document, warnings) = notes_to_document(&[page], NoteOptions::default());
        assert!(document.blocks.iter().all(|b| !matches!(b.kind, BlockKind::Table { .. })));
        assert_eq!(warnings.iter().map(|w| w.code.as_str()).collect::<Vec<_>>(), ["tableCandidate"]);
    }

    #[test]
    fn a_sentence_end_is_recognised() {
        assert!(ends_sentence("Done."));
        assert!(ends_sentence("Really?  "));
        assert!(!ends_sentence("and then the"));
    }

    /// A line of cells on page `n`.
    fn page_line(n: u32, cells: &[(&str, f32)], y: f32) -> Line {
        let mut line = cells_line(cells, y);
        line.page = n;
        line
    }

    fn page_of(n: u32, lines: Vec<Line>) -> PageLines {
        PageLines { number: n, width: 595.0, height: 842.0, bottom: 0.0, lines }
    }

    /// A text that differs for each page and index, so that no line of it repeats.
    fn word(n: u32, i: u32, k: usize) -> String {
        let letters: String = [n, i].iter().map(|&x| char::from_u32('a' as u32 + x).unwrap()).collect();
        letters.repeat(k)
    }

    fn table_headers(document: &Document) -> Vec<String> {
        document
            .blocks
            .iter()
            .filter_map(|b| match &b.kind {
                BlockKind::Table { header, .. } => Some(format!("{header:?}")),
                _ => None,
            })
            .collect()
    }

    fn assert_real_headers(document: &Document, count: usize) {
        let headers = table_headers(document);
        assert_eq!(headers.len(), count, "{headers:?}");
        assert!(headers.iter().all(|h| h.contains("Name") && h.contains("Result")), "{headers:?}");
    }

    #[test]
    fn a_dense_stamp_does_not_cost_the_headers_of_a_table_that_goes_on() {
        // the stamp lines are closer than any other: measured with them, the pitch is too small
        // to see the table, and its header would be left out as repeated text
        let pages: Vec<PageLines> = (1..=4)
            .map(|n| {
                let at = |cells: &[(&str, f32)], y: f32| page_line(n, cells, y);
                let mut lines: Vec<Line> =
                    (0..4).map(|i| at(&[(&word(n, i, 15), 50.0)], 700.0 - 14.0 * i as f32)).collect();
                lines.push(at(&[("Name", 50.0), ("Result", 250.0)], 500.0));
                lines.extend(
                    (0..3).map(|i| at(&[(&word(n, 4 + i, 3), 50.0), ("good", 250.0)], 478.0 - 22.0 * i as f32)),
                );
                lines.extend(
                    (0..4).map(|i| at(&[(&format!("Stamp line {}", "x".repeat(i)), 50.0)], 200.0 - 8.0 * i as f32)),
                );
                page_of(n, lines)
            })
            .collect();
        let (document, _) = notes_to_document(&pages, NoteOptions { repeated: RepeatedText::FirstOnly });
        assert_real_headers(&document, 4);
    }

    /// Four pages with a table whose header is in the top margin, above three body lines.
    fn pages_with_a_header_in_the_margin() -> Vec<PageLines> {
        (1..=4)
            .map(|n| {
                let at = |cells: &[(&str, f32)], y: f32| page_line(n, cells, y);
                let mut lines = vec![at(&[("Name", 50.0), ("Result", 250.0)], 760.0)];
                lines.extend(
                    (0..3).map(|i| at(&[(&word(n, i, 3), 50.0), ("good", 250.0)], 748.0 - 12.0 * i as f32)),
                );
                lines.extend((0..3).map(|i| at(&[(&word(n, 4 + i, 15), 50.0)], 500.0 - 14.0 * i as f32)));
                page_of(n, lines)
            })
            .collect()
    }

    #[test]
    fn a_table_header_in_the_margin_stays_when_only_the_first_appearance_does() {
        let pages = pages_with_a_header_in_the_margin();
        let (document, _) = notes_to_document(&pages, NoteOptions { repeated: RepeatedText::FirstOnly });
        assert_real_headers(&document, 4);
    }

    #[test]
    fn the_margins_mode_still_removes_that_header_on_every_page() {
        // on purpose: this mode does not change
        let pages = pages_with_a_header_in_the_margin();
        let (document, _) = notes_to_document(&pages, NoteOptions { repeated: RepeatedText::Margins });
        let headers = table_headers(&document);
        assert_eq!(headers.len(), 4);
        assert!(headers.iter().all(|h| !h.contains("Name")), "{headers:?}");
    }

    #[test]
    fn a_repeated_line_inside_a_table_does_not_hide_its_header() {
        // header and a row, a stamp, and two more rows: without the stamp they are one table
        let pages: Vec<PageLines> = (1..=4)
            .map(|n| {
                let at = |cells: &[(&str, f32)], y: f32| page_line(n, cells, y);
                let mut lines: Vec<Line> =
                    (0..3).map(|i| at(&[(&word(n, i, 15), 50.0)], 500.0 - 14.0 * i as f32)).collect();
                lines.push(at(&[("Name", 50.0), ("Result", 250.0)], 400.0));
                lines.push(at(&[(&word(n, 4, 3), 50.0), ("good", 250.0)], 388.0));
                lines.push(at(&[("Office stamp", 50.0)], 376.0));
                lines.extend(
                    (5..7).map(|i| at(&[(&word(n, i, 3), 50.0), ("good", 250.0)], 364.0 - 12.0 * (i - 5) as f32)),
                );
                page_of(n, lines)
            })
            .collect();
        let (document, _) = notes_to_document(&pages, NoteOptions { repeated: RepeatedText::FirstOnly });
        // pages 2 to 4: the stamp is out, and the table has its header and three rows; page 1
        // keeps the stamp, which splits its rows into two runs of two lines, so it has no table
        assert_real_headers(&document, 3);
        for block in &document.blocks {
            if let BlockKind::Table { rows, .. } = &block.kind {
                assert_eq!(rows.len(), 3);
            }
        }
        let text = format!("{:?}", document.blocks);
        assert_eq!(text.matches("Office stamp").count(), 1);
    }

    #[test]
    fn a_running_header_with_a_page_number_does_not_become_a_table_row() {
        // pages 8 to 14 print the numbers 6 to 12; tables start right below the running header
        // on some pages (not on the first, where the header stays)
        let pages: Vec<PageLines> = (8..=14)
            .map(|n| {
                let at = |cells: &[(&str, f32)], y: f32| page_line(n, cells, y);
                let printed = (n - 2).to_string();
                let mut lines = vec![at(&[("Example Author", 50.0), (&printed, 450.0)], 800.0)];
                if [10, 11, 13].contains(&n) {
                    lines.push(at(&[(&word(n, 0, 4), 50.0), ("Result", 250.0)], 788.0));
                    lines.extend(
                        (1..4).map(|i| at(&[(&word(n, i, 3), 50.0), ("good", 250.0)], 788.0 - 12.0 * i as f32)),
                    );
                }
                lines.extend((0..3).map(|i| at(&[(&word(n, 4 + i, 15), 50.0)], 500.0 - 14.0 * i as f32)));
                page_of(n, lines)
            })
            .collect();
        let (first_only, _) = notes_to_document(&pages, NoteOptions { repeated: RepeatedText::FirstOnly });
        let (margins, _) = notes_to_document(&pages, NoteOptions { repeated: RepeatedText::Margins });
        let tables = |d: &Document| -> Vec<BlockKind> {
            d.blocks.iter().filter(|b| matches!(b.kind, BlockKind::Table { .. })).map(|b| b.kind.clone()).collect()
        };
        assert_eq!(tables(&first_only).len(), 3);
        assert_eq!(tables(&first_only), tables(&margins));
        // only page 8 keeps its running header
        let text = format!("{:?}", first_only.blocks);
        assert_eq!(text.matches("Example Author").count(), 1);
    }
}
