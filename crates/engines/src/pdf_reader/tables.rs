//! Tables: runs of lines that split into the same columns.
//!
//! A line is cut into cells where the gap between two glyphs is much wider than a word space.
//! Three or more consecutive lines with two or more cells each, whose cells line up in the
//! same columns, are a table. Anything less clear is left as text and reported
//! (`tableCandidate`), never guessed.
//!
//! An index (entries followed by dot leaders and a page number) and a program listing (line
//! numbers 1, 2, 3... beside the code) are not tables: they are left as text, as before.
//!
//! A header whose cells take several lines is read from the lines right above the first row
//! (see [`header_above`]) and reported (`tableHeaderJoined`), so it can be checked.
//!
//! Limits: a table that crosses a page is two tables, a cell with several lines in the body
//! is several rows, and merged cells are not understood. Otherwise the first row is taken as
//! the header; a header whose lines all have two or more cells is already in the table, so
//! its second line stays a row.

use std::ops::Range;

use outmark_core::TableAlign;

use super::clean::{fix_loose_accents, strip_dot_leaders};
use super::glyphs::Glyph;
use super::lines::Line;
use super::notes::PARAGRAPH_GAP;

/// A gap wider than this many font sizes separates two cells (a word space is about 0.15).
const CELL_GAP: f32 = 1.0;
/// A table has a header and at least two more rows.
pub(super) const MIN_ROWS: usize = 3;
pub(super) const MIN_COLUMNS: usize = 2;
/// A line further than this many line pitches below the previous one is not the next row.
const ROW_GAP: f32 = 2.2;
/// Most rows must fill every column, or the run is not read as a table.
const MIN_FULL_ROWS: f32 = 0.6;
/// A header of several lines has at most this many different heights.
const MAX_HEADER_LINES: usize = 6;
/// Two lines whose baselines are closer than this (in points) are at the same height.
const SAME_HEIGHT: f32 = 1.0;

/// A piece of a line between two wide gaps.
#[derive(Debug, Clone, PartialEq)]
pub struct Cell {
    pub left: f32,
    pub right: f32,
    pub text: String,
}

/// A table found in a list of lines.
#[derive(Debug, Clone, PartialEq)]
pub struct TableSpan {
    /// Index of the first line and of the one after the last.
    pub start: usize,
    pub end: usize,
    pub page: u32,
    /// Baseline of the last row.
    pub last_baseline: f32,
    pub header: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub aligns: Vec<TableAlign>,
    /// Some row has fewer cells than the table has columns.
    pub low_confidence: bool,
    /// The header was joined from several lines above the rows (see [`header_above`]).
    pub joined_header: bool,
}

/// What [`detect`] found.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Detection {
    pub tables: Vec<TableSpan>,
    /// Pages with a run of lines that looks like a table but is too short or irregular to
    /// convert.
    pub candidates: Vec<u32>,
}

/// Cuts a line into cells. A line without wide gaps is one cell.
pub fn cells(line: &Line) -> Vec<Cell> {
    let mut groups: Vec<Vec<Glyph>> = Vec::new();
    let mut last_visible: Option<&Glyph> = None;
    for glyph in &line.glyphs {
        let wide = !glyph.ch.is_whitespace()
            && last_visible.is_some_and(|p| glyph.left - p.right > CELL_GAP * glyph.size.max(p.size));
        if wide || groups.is_empty() {
            groups.push(Vec::new());
        }
        groups.last_mut().expect("a group exists").push(glyph.clone());
        if !glyph.ch.is_whitespace() {
            last_visible = Some(glyph);
        }
    }
    groups
        .into_iter()
        .filter_map(|glyphs| Line::from_glyphs(line.page, glyphs))
        .map(|cell| Cell { left: cell.left, right: cell.right, text: fix_loose_accents(&cell) })
        .collect()
}

/// A first column that counts 1, 2, 3... (the line numbers of a listing) beside the text.
///
/// Every row counts, the first one too: a real table with a numbered column has a header
/// ("No.", "#") above it, so it does not match. A headerless numbered table is read as a
/// listing and stays text.
fn is_numbered_listing(rows: &[Vec<Cell>]) -> bool {
    let numbers: Vec<Option<u32>> = rows
        .iter()
        .map(|r| r.first().and_then(|c| c.text.trim().parse::<u32>().ok()))
        .collect();
    numbers.iter().all(Option::is_some)
        && numbers.windows(2).all(|w| w[1].zip(w[0]).is_some_and(|(next, prev)| next == prev + 1))
}

fn is_numeric(text: &str) -> bool {
    let t = text.trim();
    !t.is_empty()
        && t.chars().any(|c| c.is_ascii_digit())
        && t.chars().all(|c| c.is_ascii_digit() || matches!(c, ',' | '.' | '%' | '-' | '\u{2212}' | '+' | ' '))
}

/// Merges the x-extents of all cells into columns (overlapping extents are one column).
///
/// The second value is `true` when a column was chained together by a cell that spans over
/// others (two cells of one column do not overlap each other): a header over two columns
/// merges them, so the table has fewer columns than it looks.
fn columns_of(rows: &[Vec<Cell>]) -> (Vec<(f32, f32)>, bool) {
    let mut spans: Vec<(f32, f32)> = rows.iter().flatten().map(|c| (c.left, c.right)).collect();
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut columns: Vec<(f32, f32)> = Vec::new();
    let mut min_right = f32::INFINITY;
    let mut chained = false;
    for (left, right) in spans {
        match columns.last_mut() {
            Some(last) if left <= last.1 => {
                chained |= left > min_right;
                last.1 = last.1.max(right);
                min_right = min_right.min(right);
            }
            _ => {
                columns.push((left, right));
                min_right = right;
            }
        }
    }
    (columns, chained)
}

/// Two or more separate numbers in one cell: the gap between two columns was too narrow to
/// cut them (`82.3 91.2`).
fn has_glued_numbers(text: &str) -> bool {
    text.split_whitespace().filter(|token| is_numeric(token)).count() >= 2
}

fn column_of(columns: &[(f32, f32)], cell: &Cell) -> Option<usize> {
    columns.iter().position(|(left, right)| cell.left <= *right && cell.right >= *left)
}

/// Builds the table of a run of rows, or `None` if the columns are not clear enough. `span`
/// is the lines it takes.
fn build(span: Range<usize>, page: u32, last_baseline: f32, rows: &[Vec<Cell>]) -> Option<TableSpan> {
    let (columns, chained) = columns_of(rows);
    if columns.len() < MIN_COLUMNS {
        return None;
    }
    let mut low_confidence = chained;
    let mut full = 0;
    let mut grid: Vec<Vec<String>> = Vec::with_capacity(rows.len());
    for row in rows {
        let mut texts = vec![String::new(); columns.len()];
        for cell in row {
            let index = column_of(&columns, cell)?;
            if !texts[index].is_empty() {
                // two cells in one column: the columns are not clean
                low_confidence = true;
                texts[index].push(' ');
            }
            texts[index].push_str(&cell.text);
        }
        if texts.iter().all(|t| !t.is_empty()) {
            full += 1;
        } else {
            low_confidence = true;
        }
        grid.push(texts);
    }
    if (full as f32) < MIN_FULL_ROWS * rows.len() as f32 {
        return None;
    }
    if grid[1..].iter().flatten().any(|text| has_glued_numbers(text)) {
        low_confidence = true;
    }

    let aligns = (0..columns.len())
        .map(|c| {
            let body: Vec<&str> = grid[1..].iter().map(|r| r[c].as_str()).filter(|t| !t.is_empty()).collect();
            if !body.is_empty() && body.iter().all(|t| is_numeric(t)) { TableAlign::Right } else { TableAlign::Left }
        })
        .collect();
    let mut grid = grid.into_iter();
    let header = grid.next().unwrap_or_default();
    Some(TableSpan {
        start: span.start,
        end: span.end,
        page,
        last_baseline,
        header,
        rows: grid.collect(),
        aligns,
        low_confidence,
        joined_header: false,
    })
}

/// The header of a table whose header cells take several lines, read from the lines right
/// above its first row (`first`), or `None`.
///
/// Such a header is not part of the run of rows: most of its lines have a single cell
/// ("anuales" under "Horas previstas"), and the PDF may store it column by column, so a
/// line at one height can come again after lower ones. Going back from `first` in reading
/// order (never to `stop` or before), a line joins the header while:
/// - it is on the same page, above the first row, and not code;
/// - each of its cells has letters (a cell of numbers is data) and belongs to one column of
///   the table: it does not touch the columns on either side, and of the columns that fit it
///   is the one whose centre is nearest (a title centred over right-aligned numbers still
///   counts for their column);
/// - it is as close to the header as the lines of a paragraph ([`PARAGRAPH_GAP`] pitches
///   from a line already in it), and the header's lowest line is at most [`ROW_GAP`]
///   pitches above the first row.
///
/// The header needs a line with two or more cells, text in two or more columns and at most
/// [`MAX_HEADER_LINES`] heights. It starts at its highest line with two or more cells: a
/// caption above it is left as text. Each column's pieces are joined from top to bottom, and
/// from left to right at one height. Returns the index of the header's first line and its
/// cells, one per column with text.
fn header_above(
    lines: &[&Line],
    cells: &[Vec<Cell>],
    first: usize,
    stop: usize,
    columns: &[(f32, f32)],
    pitch: f32,
) -> Option<(usize, Vec<Cell>)> {
    let row = lines[first];
    let centre = |(left, right): (f32, f32)| (left + right) / 2.0;
    let column_of_piece = |cell: &Cell| {
        if !cell.text.chars().any(char::is_alphabetic) {
            return None;
        }
        (0..columns.len())
            .filter(|&c| {
                (c == 0 || cell.left >= columns[c - 1].1)
                    && columns.get(c + 1).is_none_or(|next| cell.right <= next.0)
            })
            .min_by(|&a, &b| {
                let distance = |c: usize| (centre(columns[c]) - centre((cell.left, cell.right))).abs();
                distance(a).total_cmp(&distance(b))
            })
    };
    let placed_in = |i: usize| -> Option<Vec<usize>> {
        cells[i].iter().map(column_of_piece).collect::<Option<Vec<usize>>>().filter(|p| !p.is_empty())
    };
    let mut heights: Vec<f32> = Vec::new();
    let mut start = first;
    while start > stop {
        let line = lines[start - 1];
        let near = if heights.is_empty() {
            let above = line.baseline - row.baseline;
            above > 0.0 && above <= ROW_GAP * pitch
        } else {
            heights.iter().any(|h| (line.baseline - h).abs() <= PARAGRAPH_GAP * pitch)
        };
        let fits = line.page == row.page && line.baseline > row.baseline && !line.mono && near;
        if !fits || placed_in(start - 1).is_none() {
            break;
        }
        heights.push(line.baseline);
        start -= 1;
    }
    // The top of a header is a line with several cells (each column starts there). A line
    // above it, such as a caption, is not part of the header: it is left out when it comes
    // first, and the header is not joined when it comes in between, so no text is lost.
    let top = (start..first)
        .filter(|&i| cells[i].len() >= MIN_COLUMNS)
        .map(|i| lines[i].baseline)
        .max_by(f32::total_cmp)?;
    let above_top = |i: usize| lines[i].baseline - top >= SAME_HEIGHT;
    while start < first && above_top(start) {
        start += 1;
    }
    if (start..first).any(above_top) {
        return None;
    }
    // one height for the lines at the same height
    let mut levels: Vec<f32> = Vec::new();
    let mut pieces: Vec<(usize, f32, &Cell)> = Vec::new();
    for i in start..first {
        let baseline = lines[i].baseline;
        let level = match levels.iter().find(|h| (baseline - **h).abs() < SAME_HEIGHT) {
            Some(&h) => h,
            None => {
                levels.push(baseline);
                baseline
            }
        };
        let placed = placed_in(i)?;
        pieces.extend(placed.into_iter().zip(&cells[i]).map(|(c, cell)| (c, level, cell)));
    }
    let mut used: Vec<usize> = pieces.iter().map(|p| p.0).collect();
    used.sort_unstable();
    used.dedup();
    if used.len() < MIN_COLUMNS || levels.len() > MAX_HEADER_LINES {
        return None;
    }
    // top to bottom, then left to right
    pieces.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.2.left.total_cmp(&b.2.left)));
    let header = columns
        .iter()
        .enumerate()
        .filter_map(|(c, &(left, right))| {
            let words: Vec<&str> = pieces.iter().filter(|p| p.0 == c).map(|p| p.2.text.as_str()).collect();
            // a column without header text is left empty by `build`
            (!words.is_empty()).then(|| Cell { left, right, text: words.join(" ") })
        })
        .collect();
    Some((start, header))
}

/// The first row of a run reads as a header, not as data: all its cells have letters, and a
/// later row has a number in one of its columns. Above it there may be a second header line,
/// such as group names over several columns.
fn first_row_is_header(rows: &[Vec<Cell>], columns: &[(f32, f32)]) -> bool {
    let Some((first, body)) = rows.split_first() else { return false };
    let titled: Vec<usize> = first.iter().filter_map(|cell| column_of(columns, cell)).collect();
    first.iter().all(|cell| cell.text.chars().any(char::is_alphabetic))
        && body.iter().flatten().any(|cell| {
            is_numeric(&cell.text) && column_of(columns, cell).is_some_and(|c| titled.contains(&c))
        })
}

/// One header cell per column with text: the text of `upper` above that of `lower`.
fn stack(columns: &[(f32, f32)], upper: &[Cell], lower: &[Cell]) -> Vec<Cell> {
    columns
        .iter()
        .enumerate()
        .filter_map(|(c, &(left, right))| {
            let words: Vec<&str> = upper
                .iter()
                .chain(lower)
                .filter(|cell| column_of(columns, cell) == Some(c))
                .map(|cell| cell.text.as_str())
                .collect();
            (!words.is_empty()).then(|| Cell { left, right, text: words.join(" ") })
        })
        .collect()
}

/// Where the header of several lines above some rows starts (see [`header_above`]), for the
/// search for repeated text: those lines must stay when the table stays. `first` is the index
/// of the first row in `lines`, `rows` the cells of the rows from there on.
///
/// Only rows with a number somewhere count: the search also looks for a header in the middle
/// of a run of rows, and rows of words above a repeated stamp would look like one.
pub(super) fn header_start(
    lines: &[&Line],
    cells: &[Vec<Cell>],
    first: usize,
    stop: usize,
    rows: &[Vec<Cell>],
    pitch: f32,
) -> Option<usize> {
    if !rows.iter().flatten().any(|cell| is_numeric(&cell.text)) {
        return None;
    }
    let (columns, _) = columns_of(rows);
    header_above(lines, cells, first, stop, &columns, pitch).map(|(start, _)| start)
}

/// The cells of every line, computed once (code lines have none).
pub(super) fn line_cells(lines: &[&Line]) -> Vec<Vec<Cell>> {
    lines.iter().map(|line| if line.mono { Vec::new() } else { cells(line) }).collect()
}

/// The runs of consecutive lines that could be the rows of a table: all on one page, with
/// at least [`MIN_COLUMNS`] cells each, each one at most [`ROW_GAP`] pitches below the
/// previous one. Every line with enough cells is in one run, even if it is alone. `counts` is
/// the number of cells of each line (see [`line_cells`]; a code line has none).
///
/// [`detect`] and the search for repeated text both use it, so they cannot disagree.
pub(super) fn row_runs(lines: &[&Line], counts: &[usize], pitch: f32) -> Vec<Range<usize>> {
    let mut runs = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        if counts[i] < MIN_COLUMNS {
            i += 1;
            continue;
        }
        let mut j = i + 1;
        while j < lines.len() {
            let (prev, next) = (lines[j - 1], lines[j]);
            let below = prev.baseline - next.baseline;
            if next.page != prev.page || below <= 0.0 || below > ROW_GAP * pitch || counts[j] < MIN_COLUMNS {
                break;
            }
            j += 1;
        }
        runs.push(i..j);
        i = j;
    }
    runs
}

/// Finds the tables among `lines` (in reading order). `pitch` is the usual distance between
/// two lines of one paragraph.
pub fn detect(lines: &[&Line], pitch: f32) -> Detection {
    let mut found = Detection::default();
    let all = line_cells(lines);
    let counts: Vec<usize> = all.iter().map(Vec::len).collect();
    // runs that look like a table but are not one
    let mut loose: Vec<Range<usize>> = Vec::new();
    for run in row_runs(lines, &counts, pitch) {
        let rows = &all[run.clone()];
        // an index with dot leaders is text, not a table
        if rows.iter().flatten().any(|c| strip_dot_leaders(&c.text).1) || is_numbered_listing(rows) {
            continue;
        }
        let page = lines[run.start].page;
        let last_baseline = lines[run.end - 1].baseline;
        let table = (rows.len() >= MIN_ROWS).then(|| build(run.clone(), page, last_baseline, rows)).flatten();
        // a header of several lines above the rows, never inside the previous table
        let stop = found.tables.last().map_or(0, |t| t.end);
        let joined = table.as_ref().and_then(|_| {
            let (columns, _) = columns_of(rows);
            let (start, above) = header_above(lines, &all, run.start, stop, &columns, pitch)?;
            // a header of two levels: the first row is the lower level, not data
            let (header, body) = if first_row_is_header(rows, &columns) {
                (stack(&columns, &above, &rows[0]), &rows[1..])
            } else {
                (above, rows)
            };
            let with_header: Vec<Vec<Cell>> = std::iter::once(header).chain(body.iter().cloned()).collect();
            let table = build(start..run.end, page, last_baseline, &with_header)?;
            Some(TableSpan { joined_header: true, ..table })
        });
        match joined.or(table) {
            Some(table) => found.tables.push(table),
            None if rows.len() >= 2 => loose.push(run),
            None => {}
        }
    }
    // a run whose lines became a table's header is not a candidate any more
    for run in loose {
        let page = lines[run.start].page;
        let taken = found.tables.iter().any(|t| t.start <= run.start && run.end <= t.end);
        if !taken && !found.candidates.contains(&page) {
            found.candidates.push(page);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    /// A line made of `cells` (text, left x), each glyph half the size wide.
    fn row(cells: &[(&str, f32)], baseline: f32) -> Line {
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

    fn texts(cells: &[Cell]) -> Vec<&str> {
        cells.iter().map(|c| c.text.as_str()).collect()
    }

    #[test]
    fn a_line_is_cut_at_wide_gaps_only() {
        let line = row(&[("Alfa beta", 50.0), ("0,69", 200.0), ("0,51", 300.0)], 700.0);
        assert_eq!(texts(&cells(&line)), ["Alfa beta", "0,69", "0,51"]);
        let plain = row(&[("just a plain sentence of text", 50.0)], 700.0);
        assert_eq!(cells(&plain).len(), 1);
    }

    fn grid() -> Vec<Line> {
        vec![
            row(&[("Muestra", 50.0), ("Ensayo 1", 150.0), ("Ensayo 2", 250.0)], 700.0),
            row(&[("Alfa", 50.0), ("0,69", 170.0), ("0,51", 270.0)], 686.0),
            row(&[("Beta", 50.0), ("1,20", 170.0), ("1,18", 270.0)], 672.0),
            row(&[("Gamma", 50.0), ("3,40", 170.0), ("3,35", 270.0)], 658.0),
        ]
    }

    #[test]
    fn rows_that_line_up_make_a_table_with_header_and_alignments() {
        let lines = grid();
        let refs: Vec<&Line> = lines.iter().collect();
        let found = detect(&refs, 14.0);
        assert_eq!(found.tables.len(), 1);
        let table = &found.tables[0];
        assert_eq!((table.start, table.end), (0, 4));
        assert_eq!(table.header, ["Muestra", "Ensayo 1", "Ensayo 2"]);
        assert_eq!(table.rows.len(), 3);
        assert_eq!(table.rows[0], ["Alfa", "0,69", "0,51"]);
        assert_eq!(table.aligns, [TableAlign::Left, TableAlign::Right, TableAlign::Right]);
        assert!(!table.low_confidence);
        assert!(!table.joined_header);
    }

    const HEADER_PITCH: f32 = 12.5;

    /// A table whose header cells take one to four lines, stored column by column: the
    /// "Factor" line goes back up to the first height after the lines below it.
    fn tall_header() -> Vec<Line> {
        vec![
            row(&[("Puesto", 50.0), ("Horas previstas", 230.0)], 704.4),
            row(&[("anuales", 235.0)], 691.9),
            row(&[("Factor", 310.0), ("Horas", 390.0)], 704.4),
            row(&[("base", 385.0)], 691.9),
            row(&[("previstas", 383.0)], 679.3),
            row(&[("totales", 380.0)], 666.7),
        ]
    }

    fn tall_rows() -> Vec<Line> {
        vec![
            row(&[("COORDINACIÓN", 50.0), ("120,00", 250.0), ("1,50", 330.0), ("180,00", 400.0)], 642.5),
            row(&[("DISEÑO", 50.0), ("300,00", 250.0), ("1,20", 330.0), ("360,00", 400.0)], 618.2),
            row(&[("PROGRAMACIÓN", 50.0), ("900,00", 250.0), ("1,00", 330.0), ("900,00", 400.0)], 594.0),
            row(&[("TOTAL", 50.0), ("1.440,00", 400.0)], 569.7),
        ]
    }

    fn detect_all(lines: &[Line]) -> Detection {
        let refs: Vec<&Line> = lines.iter().collect();
        detect(&refs, HEADER_PITCH)
    }

    #[test]
    fn a_header_of_several_lines_above_the_rows_is_joined_by_column() {
        // a paragraph line further away than the lines of a paragraph stays text
        let mut lines = vec![row(&[("horas previstas son:", 50.0)], 724.7)];
        lines.extend(tall_header());
        lines.extend(tall_rows());
        let found = detect_all(&lines);
        assert_eq!(found.tables.len(), 1, "{found:?}");
        let table = &found.tables[0];
        assert_eq!((table.start, table.end), (1, lines.len()));
        assert_eq!(table.header, ["Puesto", "Horas previstas anuales", "Factor", "Horas base previstas totales"]);
        assert_eq!(table.rows.len(), 4);
        assert_eq!(table.rows[0], ["COORDINACIÓN", "120,00", "1,50", "180,00"]);
        assert_eq!(table.rows[3], ["TOTAL", "", "", "1.440,00"]);
        assert!(table.joined_header);
        assert!(found.candidates.is_empty(), "{found:?}");
    }

    #[test]
    fn a_line_over_two_columns_or_code_is_not_part_of_the_header() {
        let mut code = row(&[("let x = 1;", 50.0)], 716.9);
        code.mono = true;
        for above in [row(&[("a sentence of running text that goes over the first two columns", 50.0)], 716.9), code] {
            let mut lines = vec![above];
            lines.extend(tall_header());
            lines.extend(tall_rows());
            let table = &detect_all(&lines).tables[0];
            assert_eq!(table.start, 1);
            assert_eq!(table.header[0], "Puesto");
        }
    }

    #[test]
    fn a_caption_above_a_table_is_not_a_header() {
        let mut lines = vec![row(&[("Tabla 1", 50.0)], 714.0)];
        lines.extend(grid());
        let found = detect(&lines.iter().collect::<Vec<_>>(), 14.0);
        let table = &found.tables[0];
        assert_eq!(table.start, 1);
        assert_eq!(table.header, ["Muestra", "Ensayo 1", "Ensayo 2"]);
        assert!(!table.joined_header);
    }

    #[test]
    fn a_header_taller_than_six_lines_is_left_as_text() {
        let mut lines = vec![row(&[("Puesto", 50.0), ("Horas", 230.0)], 666.7 + 6.0 * HEADER_PITCH)];
        lines.extend((0..6).map(|i| row(&[("palabra", 383.0)], 666.7 + (5 - i) as f32 * HEADER_PITCH)));
        lines.extend(tall_rows());
        let table = &detect_all(&lines).tables[0];
        assert_eq!(table.start, 7);
        assert!(!table.joined_header);
        assert_eq!(table.header[0], "COORDINACIÓN");
    }

    #[test]
    fn header_lines_with_several_cells_are_no_longer_a_candidate() {
        let mut lines = vec![
            row(&[("Puesto", 50.0), ("Horas", 230.0)], 704.4),
            row(&[("Factor", 310.0), ("Horas", 390.0)], 691.9),
            row(&[("previstas", 383.0)], 679.3),
            row(&[("totales", 380.0)], 666.7),
        ];
        lines.extend(tall_rows());
        let found = detect_all(&lines);
        assert!(found.candidates.is_empty(), "{found:?}");
        let table = &found.tables[0];
        assert_eq!(table.start, 0);
        assert_eq!(table.header, ["Puesto", "Horas", "Factor", "Horas previstas totales"]);
    }

    #[test]
    fn a_caption_above_a_header_of_several_lines_stays_text() {
        let mut lines = vec![row(&[("Tabla 3", 50.0)], 716.9)];
        lines.extend(tall_header());
        lines.extend(tall_rows());
        let table = &detect_all(&lines).tables[0];
        assert_eq!(table.start, 1);
        assert_eq!(table.header[0], "Puesto");
        assert!(table.joined_header);
    }

    #[test]
    fn the_lower_line_of_a_header_of_two_levels_stays_in_the_header() {
        // a group line with two cells right above the header row would be a row itself: here a
        // one-cell line under it keeps it out of the run
        let lines = vec![
            row(&[("Grupo A", 175.0), ("Grupo B", 330.0)], 728.0),
            row(&[("(medias)", 335.0)], 714.0),
            row(&[("Muestra", 50.0), ("Uno", 150.0), ("Dos", 220.0), ("Uno", 300.0), ("Dos", 370.0)], 700.0),
            row(&[("Alfa", 50.0), ("0,69", 150.0), ("0,51", 220.0), ("0,53", 300.0), ("0,50", 370.0)], 686.0),
            row(&[("Beta", 50.0), ("1,20", 150.0), ("1,18", 220.0), ("1,22", 300.0), ("1,19", 370.0)], 672.0),
            row(&[("Gamma", 50.0), ("3,40", 150.0), ("3,35", 220.0), ("3,41", 300.0), ("3,38", 370.0)], 658.0),
        ];
        let found = detect(&lines.iter().collect::<Vec<_>>(), 14.0);
        let table = &found.tables[0];
        assert_eq!(table.start, 0);
        assert!(table.joined_header);
        assert_eq!(table.header.len(), 5);
        assert_eq!(table.header[0], "Muestra");
        let header = table.header.join(" | ");
        // nothing of the two levels is lost, and the lower one is no longer a row
        for word in ["Grupo A", "Grupo B", "(medias)"] {
            assert_eq!(header.matches(word).count(), 1, "{header}");
        }
        assert_eq!((header.matches("Uno").count(), header.matches("Dos").count()), (2, 2), "{header}");
        assert_eq!(table.rows.len(), 3);
        assert_eq!(table.rows[0][0], "Alfa");
    }

    #[test]
    fn rows_of_numbers_above_a_table_are_not_a_header() {
        // a group label, two short rows of data and another label, then the longer rows
        let mut lines = vec![
            row(&[("Primer grupo", 50.0)], 716.9),
            row(&[("ALFA", 50.0), ("96,6", 250.0), ("92,8", 330.0)], 704.4),
            row(&[("BETA", 50.0), ("96,4", 250.0), ("92,4", 330.0)], 691.9),
            row(&[("Segundo grupo", 50.0)], 679.3),
        ];
        lines.extend((0..3).map(|i| {
            let name = ["GAMMA", "DELTA", "EPSILON"][i];
            row(&[(name, 50.0), ("91,0", 250.0), ("90,5", 330.0)], 666.7 - i as f32 * HEADER_PITCH)
        }));
        let found = detect_all(&lines);
        let table = &found.tables[0];
        assert_eq!(table.start, 4);
        assert!(!table.joined_header);
        assert_eq!(found.candidates, [1], "the two short rows are still reported");
    }

    #[test]
    fn a_missing_cell_is_filled_and_reported() {
        let mut lines = grid();
        lines[2] = row(&[("Beta", 50.0), ("1,18", 270.0)], 672.0);
        let refs: Vec<&Line> = lines.iter().collect();
        let found = detect(&refs, 14.0);
        let table = &found.tables[0];
        assert!(table.low_confidence);
        assert_eq!(table.rows[1], ["Beta", "", "1,18"]);
    }

    #[test]
    fn an_index_with_dot_leaders_is_not_a_table() {
        let index: Vec<Line> = (0..4)
            .map(|i| {
                row(
                    &[("1.1. Introduccion . . . . . . . . . . . . . . .", 50.0), ("12", 400.0)],
                    700.0 - 14.0 * i as f32,
                )
            })
            .collect();
        let refs: Vec<&Line> = index.iter().collect();
        assert_eq!(detect(&refs, 14.0), Detection::default());
    }

    #[test]
    fn a_listing_with_line_numbers_is_not_a_table() {
        let listing: Vec<Line> = ["x := 1;", "y := x;", "END;", "BEGIN"]
            .iter()
            .enumerate()
            .map(|(i, code)| row(&[(&(i + 7).to_string(), 50.0), (code, 120.0)], 700.0 - 14.0 * i as f32))
            .collect();
        let refs: Vec<&Line> = listing.iter().collect();
        assert_eq!(detect(&refs, 14.0), Detection::default());
    }

    #[test]
    fn a_numbered_column_with_a_header_is_still_a_table() {
        let lines = vec![
            row(&[("No.", 50.0), ("Nombre", 150.0)], 700.0),
            row(&[("1", 50.0), ("Alfa", 150.0)], 686.0),
            row(&[("2", 50.0), ("Beta", 150.0)], 672.0),
            row(&[("3", 50.0), ("Gamma", 150.0)], 658.0),
        ];
        let refs: Vec<&Line> = lines.iter().collect();
        assert_eq!(detect(&refs, 14.0).tables.len(), 1);
    }

    #[test]
    fn numbers_cut_too_close_together_are_reported() {
        // "82.3 91.2" is one cell: the gap between the columns is narrower than a cell gap
        let mut lines = grid();
        lines[1] = row(&[("Alfa", 50.0), ("82.3 91.2", 170.0), ("0,51", 270.0)], 686.0);
        let refs: Vec<&Line> = lines.iter().collect();
        assert!(detect(&refs, 14.0).tables[0].low_confidence);
    }

    #[test]
    fn a_header_over_two_columns_lowers_the_confidence() {
        let lines = vec![
            row(&[("Resultados de los dos ensayos", 160.0), ("Notas", 330.0)], 700.0),
            row(&[("Alfa", 50.0), ("0,69", 170.0), ("0,51", 250.0), ("ok", 330.0)], 686.0),
            row(&[("Beta", 50.0), ("1,20", 170.0), ("1,18", 250.0), ("ok", 330.0)], 672.0),
            row(&[("Gamma", 50.0), ("3,40", 170.0), ("3,35", 250.0), ("ok", 330.0)], 658.0),
        ];
        let refs: Vec<&Line> = lines.iter().collect();
        let found = detect(&refs, 14.0);
        assert!(found.tables.first().is_none_or(|t| t.low_confidence), "{found:?}");
    }

    #[test]
    fn two_rows_are_only_a_candidate() {
        let lines = grid();
        let refs: Vec<&Line> = lines[..2].iter().collect();
        let found = detect(&refs, 14.0);
        assert!(found.tables.is_empty());
        assert_eq!(found.candidates, [1]);
    }

    #[test]
    fn plain_text_and_distant_lines_are_not_tables() {
        let text: Vec<Line> = (0..5)
            .map(|i| row(&[("an ordinary line of running text", 50.0)], 700.0 - 14.0 * i as f32))
            .collect();
        let refs: Vec<&Line> = text.iter().collect();
        assert_eq!(detect(&refs, 14.0), Detection::default());

        // rows far apart vertically are separate runs of one row each
        let far: Vec<Line> = (0..3)
            .map(|i| row(&[("Alfa", 50.0), ("0,69", 200.0)], 700.0 - 100.0 * i as f32))
            .collect();
        let refs: Vec<&Line> = far.iter().collect();
        assert!(detect(&refs, 14.0).tables.is_empty());
    }
}
