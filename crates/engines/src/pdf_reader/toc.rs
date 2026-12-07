//! Tables of contents in notes mode.
//!
//! An index line is a title, dot leaders and a page number. Its lines are often set bigger than
//! the body and close together, so without this stage they come out glued into one huge heading.
//! A run of such lines becomes a list, nested by section number (`4`, `4.1`, `8.1.3.a`), that
//! keeps each title and page number as written.
//!
//! An index without dot leaders is not recognised.

use super::lines::Line;
use super::slides::{Bullet, Marker};

/// Entries a run needs to be an index on its own.
const MIN_ENTRIES: usize = 3;
/// The two lines of a wrapped entry are at most this many line heights apart.
const WRAP_GAP: f32 = 1.6;
/// Lines whose sizes differ by more than this (points) are not one entry.
const SAME_SIZE: f32 = 0.5;
/// Left edges closer than this (in line heights) are the same indentation.
const INDENT_STEP: f32 = 0.5;

/// A line as the detection sees it.
pub(super) struct TocLine<'a> {
    pub(super) line: &'a Line,
    /// The text with the leaders already replaced by a space.
    pub(super) text: &'a str,
    /// The line had dot leaders.
    pub(super) leader: bool,
}

/// One index found in the lines.
pub(super) struct TocSpan {
    /// Index of the first line and of the one after the last.
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) page: u32,
    /// Baseline of the last line.
    pub(super) last_baseline: f32,
    pub(super) entries: Vec<Bullet>,
    /// Nesting level of each entry.
    pub(super) levels: Vec<usize>,
}

/// A run of entry lines, before it is known to be an index.
struct Run {
    start: usize,
    end: usize,
    /// Line ranges of the entries: one line, or two when the title wraps.
    entries: Vec<(usize, usize)>,
}

/// The indexes in `lines`, in order and without overlap.
///
/// A run of [`MIN_ENTRIES`] entries is an index. A shorter run counts only when it looks like
/// the rest of one that a footer or a page break cut off (see [`continues`]).
pub(super) fn detect(lines: &[TocLine]) -> Vec<TocSpan> {
    let runs = runs(lines);
    let accepted: Vec<&Run> = runs.iter().filter(|r| r.entries.len() >= MIN_ENTRIES).collect();
    runs.iter()
        .filter(|run| {
            run.entries.len() >= MIN_ENTRIES || accepted.iter().any(|index| continues(lines, run, index))
        })
        .map(|run| span(lines, run))
        .collect()
}

/// `rest` is on the same page as `index`, or the page before or after it, and is written like
/// it: with section numbers if the index has them; else with the size and left edge of one of
/// its entries. A lone `Total ..... 5` near an index is not part of it.
fn continues(lines: &[TocLine], rest: &Run, index: &Run) -> bool {
    let pages = |run: &Run| (lines[run.start].line.page, lines[run.end - 1].line.page);
    let ((first, last), (from, to)) = (pages(rest), pages(index));
    if !(first <= to + 1 && last + 1 >= from) {
        return false;
    }
    let numbered = |&(start, _): &(usize, usize)| section_depth(lines[start].text).is_some();
    if index.entries.iter().any(numbered) {
        return rest.entries.iter().all(numbered);
    }
    rest.entries.iter().all(|&(start, _)| {
        let a = lines[start].line;
        index.entries.iter().any(|&(other, _)| {
            let b = lines[other].line;
            (a.size - b.size).abs() < SAME_SIZE && (a.left - b.left).abs() <= INDENT_STEP * a.size
        })
    })
}

fn runs(lines: &[TocLine]) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let len = if is_entry(&lines[i]) {
            1
        } else if lines.get(i + 1).is_some_and(|next| wraps_into(&lines[i], next)) {
            2
        } else {
            i += 1;
            continue;
        };
        match runs.last_mut() {
            Some(run) if run.end == i => {
                run.end = i + len;
                run.entries.push((i, i + len));
            }
            _ => runs.push(Run { start: i, end: i + len, entries: vec![(i, i + len)] }),
        }
        i += len;
    }
    runs
}

/// Dot leaders, a title and a page number at the end.
fn is_entry(l: &TocLine) -> bool {
    !l.line.mono
        && l.leader
        && l.text.rsplit_once(char::is_whitespace).is_some_and(|(title, page)| {
            !title.trim().is_empty() && is_page_number(page)
        })
}

fn is_page_number(s: &str) -> bool {
    let digits = (1..=4).contains(&s.len()) && s.chars().all(|c| c.is_ascii_digit());
    // roman numerals of a preface, all in one case
    let roman = (1..=7).contains(&s.len())
        && (s.chars().all(|c| "ivxl".contains(c)) || s.chars().all(|c| "IVXL".contains(c)));
    digits || roman
}

/// `first` is the start of an entry whose title goes on in `second`: it has a section number and
/// no leaders, and `second` is an entry without a number right below it.
fn wraps_into(first: &TocLine, second: &TocLine) -> bool {
    let (a, b) = (first.line, second.line);
    let gap = a.baseline - b.baseline;
    !a.mono
        && !first.leader
        && section_depth(first.text).is_some()
        && is_entry(second)
        && section_depth(second.text).is_none()
        && a.page == b.page
        && (a.size - b.size).abs() < SAME_SIZE
        && gap > 0.0
        && gap <= WRAP_GAP * a.size
}

/// The depth of the section number that starts `text`: `4` is 0, `4. 1` and `5.3.` are 1,
/// `8.1.3.a` is 3. `None` when the text does not start with a number.
fn section_depth(text: &str) -> Option<usize> {
    let digits = |s: &str| s.chars().take_while(char::is_ascii_digit).count();
    let first = digits(text);
    if first == 0 {
        return None;
    }
    let mut rest = &text[first..];
    if !(rest.is_empty() || rest.starts_with(['.', ' '])) {
        return None; // `3D`, `2ª`
    }
    let mut depth = 0;
    while let Some(after_dot) = rest.strip_prefix('.') {
        let next = after_dot.trim_start();
        let n = digits(next);
        if n > 0 {
            rest = &next[n..];
        } else {
            // a letter part (`.a`) is written right after the dot and stands alone
            let mut chars = after_dot.chars();
            let letter = chars.next().is_some_and(|c| c.is_ascii_alphabetic());
            if !(letter && matches!(chars.clone().next(), None | Some(' ' | '.'))) {
                break;
            }
            rest = chars.as_str();
        }
        depth += 1;
    }
    Some(depth)
}

fn span(lines: &[TocLine], run: &Run) -> TocSpan {
    let entries: Vec<Bullet> = run
        .entries
        .iter()
        .map(|&(start, end)| {
            let left = lines[start].line.left;
            Bullet {
                marker: Marker { ordered: false, number: None },
                left,
                text_left: left,
                lines: lines[start..end].iter().map(|l| l.text.to_string()).collect(),
                // index entries are left without bold or italic, for now
                source: Vec::new(),
            }
        })
        .collect();
    let numbers: Vec<Option<usize>> = entries.iter().map(|e| section_depth(&e.lines[0])).collect();
    let depths: Vec<usize> = if numbers.iter().any(Option::is_some) {
        numbers.into_iter().map(|d| d.unwrap_or(0)).collect()
    } else {
        indent_depths(&entries, lines[run.start].line.size)
    };
    TocSpan {
        start: run.start,
        end: run.end,
        page: lines[run.start].line.page,
        last_baseline: lines[run.end - 1].line.baseline,
        entries,
        levels: nesting(&depths),
    }
}

/// For an index without numbers: the rank of each left edge.
fn indent_depths(entries: &[Bullet], size: f32) -> Vec<usize> {
    let step = INDENT_STEP * size;
    let mut edges: Vec<f32> = entries.iter().map(|e| e.left).collect();
    edges.sort_by(f32::total_cmp);
    let mut columns: Vec<f32> = Vec::new();
    for edge in edges {
        if columns.last().is_none_or(|last| edge - last > step) {
            columns.push(edge);
        }
    }
    entries.iter().map(|e| columns.iter().rposition(|c| e.left >= *c).unwrap_or(0)).collect()
}

/// List levels from section depths. An entry's level is the number of entries above it that
/// contain it, so a skipped depth (`8` then `8.1.1`) adds one level and `8.1.1`, `8.1.2` stay
/// side by side.
fn nesting(depths: &[usize]) -> Vec<usize> {
    let mut parents: Vec<usize> = Vec::new();
    depths
        .iter()
        .map(|&depth| {
            while parents.last().is_some_and(|p| *p >= depth) {
                parents.pop();
            }
            parents.push(depth);
            parents.len() - 1
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(page: u32, left: f32, baseline: f32) -> Line {
        Line {
            page,
            glyphs: Vec::new(),
            text: String::new(),
            left,
            right: 500.0,
            baseline,
            top: baseline + 12.0,
            size: 12.0,
            font: "F".into(),
            mono: false,
        }
    }

    /// (page, left, text, had leaders); the lines go down the page.
    fn found(rows: &[(u32, f32, &str, bool)]) -> Vec<TocSpan> {
        let lines: Vec<Line> = rows
            .iter()
            .enumerate()
            .map(|(i, r)| line(r.0, r.1, 700.0 - 15.0 * i as f32))
            .collect();
        let input: Vec<TocLine> = lines
            .iter()
            .zip(rows)
            .map(|(line, r)| TocLine { line, text: r.2, leader: r.3 })
            .collect();
        detect(&input)
    }

    #[test]
    fn section_numbers_give_the_depth() {
        assert_eq!(section_depth("4 Condiciones"), Some(0));
        assert_eq!(section_depth("8. Acuerdos"), Some(0));
        assert_eq!(section_depth("4. 1 Lugar"), Some(1));
        assert_eq!(section_depth("5.3. Responsable"), Some(1));
        assert_eq!(section_depth("8.1.3.a Tiempo"), Some(3));
        assert_eq!(section_depth("3D modelado"), None);
        assert_eq!(section_depth("Anexo 1"), None);
    }

    #[test]
    fn a_skipped_depth_keeps_siblings_side_by_side() {
        assert_eq!(nesting(&[0, 2, 2, 3, 0]), [0, 1, 1, 2, 0]);
        assert_eq!(nesting(&[2, 3, 2]), [0, 1, 0]);
    }

    #[test]
    fn three_entries_make_an_index_and_a_wrapped_title_is_one_entry() {
        let spans = found(&[
            (1, 70.0, "SUMARIO", false),
            (1, 70.0, "1 Objeto 3", true),
            (1, 70.0, "2 Cláusulas sobre sistemas de", false),
            (1, 70.0, "información 5", true),
            (1, 70.0, "2.1 Seguridad 6", true),
            (1, 70.0, "El texto sigue.", false),
        ]);
        assert_eq!(spans.len(), 1);
        assert_eq!((spans[0].start, spans[0].end), (1, 5));
        assert_eq!(spans[0].entries.len(), 3);
        assert_eq!(spans[0].entries[1].lines, ["2 Cláusulas sobre sistemas de", "información 5"]);
        assert_eq!(spans[0].levels, [0, 0, 1]);
    }

    #[test]
    fn two_entries_are_not_an_index() {
        let spans = found(&[(1, 70.0, "Nombre 1", true), (1, 70.0, "Apellido 2", true)]);
        assert!(spans.is_empty());
    }

    #[test]
    fn a_short_rest_next_to_an_index_counts_but_not_far_from_it() {
        let rows = [
            (1, 70.0, "Uno 1", true),
            (1, 70.0, "Dos 2", true),
            (1, 70.0, "Tres 3", true),
            (1, 70.0, "pie de página", false),
            (2, 70.0, "Cuatro 4", true),
            (2, 70.0, "texto", false),
            (5, 70.0, "Total 100", true),
        ];
        let starts: Vec<usize> = found(&rows).iter().map(|s| s.start).collect();
        assert_eq!(starts, [0, 4]);
    }

    #[test]
    fn the_rest_of_a_numbered_index_has_numbers_too() {
        let rows = |rest: &'static str| {
            [
                (1, 70.0, "1 Uno 1", true),
                (1, 70.0, "2 Dos 2", true),
                (1, 70.0, "3 Tres 3", true),
                (1, 70.0, "pie de página", false),
                (2, 70.0, rest, true),
            ]
        };
        assert_eq!(found(&rows("4 Cuatro 4")).len(), 2);
        assert_eq!(found(&rows("Total 5")).len(), 1);
    }

    #[test]
    fn the_rest_of_an_index_without_numbers_keeps_its_margin() {
        let spans = found(&[
            (1, 70.0, "Uno 1", true),
            (1, 70.0, "Dos 2", true),
            (1, 70.0, "Tres 3", true),
            (1, 70.0, "texto", false),
            (2, 300.0, "Total 5", true),
        ]);
        assert_eq!(spans.len(), 1);
    }

    #[test]
    fn lines_without_a_page_number_or_without_leaders_are_not_entries() {
        let spans = found(&[
            (1, 70.0, "Firma", true),
            (1, 70.0, "Fecha hoy", true),
            (1, 70.0, "Uno 1", false),
            (1, 70.0, "Dos 2", false),
        ]);
        assert!(spans.is_empty());
    }

    #[test]
    fn without_numbers_the_indentation_gives_the_levels() {
        let spans = found(&[
            (1, 70.0, "Prólogo iv", true),
            (1, 90.0, "Motivo v", true),
            (1, 70.0, "Final 9", true),
        ]);
        assert_eq!(spans[0].levels, [0, 1, 0]);
    }
}
