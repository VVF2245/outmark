//! Text repeated on many pages (headers, footers, stamps): which lines to leave out.
//!
//! In the margins the rules are those of [`super::clean::repeated_margin_lines`]. The rest of
//! the page usually holds the content, so there the rules are stricter: see [`page_groups`].
//! In [`RepeatedText::FirstOnly`] the rows of a table that goes on over several pages are kept
//! wherever they are, margins included, but not a running header with a page number: see
//! [`protect_table_rows`].

use std::collections::{BTreeSet, HashMap};

use outmark_core::ConversionWarning;

use super::clean::{
    LineRef, MIN_REPEATS, MarginBands, POSITION_TOLERANCE, TITLE_SIZE_FACTOR, body_size, margin_groups,
    margin_minimum, pages_in, repeated_margin_lines,
};
use super::lines::{Line, PageLines};
use super::tables;

/// What to do with the text repeated on many pages.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum RepeatedText {
    /// Remove it from the margins.
    #[default]
    Margins,
    /// Look for it on the whole page and keep only its first appearance, in the margins too.
    /// The rows of a table that goes on over several pages are kept, so its header stays.
    FirstOnly,
    /// Leave everything as it is.
    Keep,
}

/// Outside the margins, text must be on at least this fraction of the pages to be repeated.
const MIN_PAGE_FRACTION: f32 = 0.8;

/// For each page, one flag per line (`true` = leave it out), and the warning that says so.
///
/// Only [`RepeatedText::FirstOnly`] gives a warning. `pitch` gives the usual distance between
/// two lines, to find the tables (see [`protect_table_rows`]); the other modes never call it. `titles`
/// gives the indices, among the lines of one page, of those that must stay because they are its
/// title. It is never called without lines.
pub(super) fn lines_to_remove(
    pages: &[PageLines],
    mode: RepeatedText,
    bands: MarginBands,
    pitch: impl Fn(&[&Line]) -> f32,
    titles: impl Fn(&[&Line]) -> Vec<usize>,
) -> (Vec<Vec<bool>>, Option<ConversionWarning>) {
    match mode {
        RepeatedText::Keep => (no_flags(pages), None),
        RepeatedText::Margins => (repeated_margin_lines(pages, bands), None),
        RepeatedText::FirstOnly => {
            let mut margins = margin_groups(pages, bands);
            let mut groups = page_groups(pages, &margins, titles);
            protect_table_rows(pages, &mut margins, &mut groups, pitch);
            let (flags, removed) = removal_flags(pages, margins.iter().chain(&groups));
            let warning = (removed > 0).then(|| ConversionWarning {
                code: "repeatedTextRemoved".to_string(),
                detail: removed.to_string(),
                page: None,
            });
            (flags, warning)
        }
    }
}

/// Outside the margins, a group needs this many pages, among `pages`.
fn page_minimum(pages: usize) -> usize {
    MIN_REPEATS.max((MIN_PAGE_FRACTION * pages as f32).ceil() as usize)
}

fn no_flags(pages: &[PageLines]) -> Vec<Vec<bool>> {
    pages.iter().map(|p| vec![false; p.lines.len()]).collect()
}

/// The flags of the lines to leave out (all but the first appearance of each group), and how
/// many there are.
fn removal_flags<'a>(
    pages: &[PageLines],
    groups: impl Iterator<Item = &'a Vec<LineRef>>,
) -> (Vec<Vec<bool>>, usize) {
    let mut flags = no_flags(pages);
    let mut removed = 0;
    for group in groups {
        let first = group.iter().map(|&(page, _)| page).min();
        for &(page, line) in group.iter().filter(|&&(page, _)| Some(page) != first) {
            flags[page][line] = true;
            removed += 1;
        }
    }
    (flags, removed)
}

fn flags_of<'a>(pages: &[PageLines], groups: impl IntoIterator<Item = &'a Vec<LineRef>>) -> Vec<Vec<bool>> {
    let mut flags = no_flags(pages);
    for &(page, line) in groups.into_iter().flatten() {
        flags[page][line] = true;
    }
    flags
}

/// Splits a text into what is around its numbers and the numbers: `Page 6 / 41` gives
/// `["Page ", " / ", ""]` and `["6", "41"]`.
fn split_numbers(text: &str) -> (Vec<String>, Vec<String>) {
    let (mut around, mut numbers) = (vec![String::new()], Vec::<String>::new());
    let mut in_number = false;
    for c in text.chars() {
        if c.is_ascii_digit() {
            if !in_number {
                numbers.push(String::new());
                around.push(String::new());
            }
            numbers.last_mut().expect("pushed above").push(c);
        } else {
            around.last_mut().expect("never empty").push(c);
        }
        in_number = c.is_ascii_digit();
    }
    (around, numbers)
}

/// How a number behaves from one page to the next.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum NumberRule {
    Same(String),
    /// The number minus the page number: it grows with the pages.
    FollowsPage(i64),
}

impl NumberRule {
    /// The rules that `number`, seen on `page`, could be following.
    fn candidates(number: &str, page: u32) -> Vec<Self> {
        let mut rules = vec![Self::Same(number.to_string())];
        // a longer number (a verification code) does not fit, and is never a page number
        if let Ok(value) = number.parse::<i64>() {
            rules.push(Self::FollowsPage(value - i64::from(page)));
        }
        rules
    }
}

/// The lines of `group` whose numbers are all either the same on every page or follow the
/// page number. Amounts and dates that change are data, so their lines are dropped.
fn with_steady_numbers(
    mut group: Vec<LineRef>,
    pages: &[PageLines],
    numbers: &HashMap<LineRef, Vec<String>>,
) -> Vec<LineRef> {
    let slots = group.first().map_or(0, |line| numbers[line].len());
    for slot in 0..slots {
        let rules = |line: &LineRef| NumberRule::candidates(&numbers[line][slot], pages[line.0].number);
        let mut votes: HashMap<NumberRule, usize> = HashMap::new();
        for rule in group.iter().flat_map(rules) {
            *votes.entry(rule).or_default() += 1;
        }
        // comparing the rules too gives the same result on every run when there is a tie
        let best = votes.into_iter().max_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
        let Some((rule, _)) = best else { return Vec::new() };
        group.retain(|line| rules(line).contains(&rule));
    }
    group
}

/// The window of `lines` (sorted by height) that fits in [`POSITION_TOLERANCE`] and covers the most
/// pages, as `(pages, first, last)`. With the same pages, the lowest window wins.
fn best_window(lines: &[(f32, LineRef)]) -> (usize, usize, usize) {
    let mut best = (0, 0, 0);
    let mut on_page: HashMap<usize, usize> = HashMap::new();
    let mut end = 0; // the window is lines[start..end]
    for start in 0..lines.len() {
        while end < lines.len() && lines[end].0 - lines[start].0 <= POSITION_TOLERANCE {
            *on_page.entry(lines[end].1.0).or_default() += 1;
            end += 1;
        }
        if on_page.len() > best.0 {
            best = (on_page.len(), start, end - 1);
        }
        let count = on_page.get_mut(&lines[start].1.0).expect("it is in the window");
        *count -= 1;
        if *count == 0 {
            on_page.remove(&lines[start].1.0);
        }
    }
    best
}

/// Splits lines with the same text, given with their distance from the page bottom, into groups
/// at the same height. Unlike [`super::clean::groups_by_height`], the whole group fits in the
/// tolerance, not only each line next to the previous one: a chain of lines 4 pt apart is
/// different content, not a stamp that drifts. Each group is the window that covers the most
/// pages, so a lone line just outside it does not split the cluster, and it stays on its own.
/// Only groups on at least `needed` pages are returned.
fn groups_in_a_window(mut found: Vec<(f32, LineRef)>, needed: usize) -> Vec<Vec<LineRef>> {
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut groups = Vec::new();
    // each group takes at least `needed` lines out, so this ends fast even with many lines
    while found.len() >= needed {
        let (pages, first, last) = best_window(&found);
        if pages < needed {
            break;
        }
        groups.push(found.drain(first..=last).map(|(_, line)| line).collect());
    }
    groups
}

/// Groups of lines that repeat outside the margins. The lines of a group:
/// - have the same text, with letters, at the same height;
/// - have the same numbers, except those that follow the page number;
/// - are on most pages (see [`MIN_PAGE_FRACTION`]);
/// - are not code, titles or text bigger than the body.
///
/// The rows of a table that goes on over several pages are taken out later, see
/// [`protect_table_rows`]. The lines of the `margins` groups are skipped.
fn page_groups(
    pages: &[PageLines],
    margins: &[Vec<LineRef>],
    titles: impl Fn(&[&Line]) -> Vec<usize>,
) -> Vec<Vec<LineRef>> {
    let body = body_size(pages);
    let in_margins = flags_of(pages, margins);
    // For each page, the lines left and their index in the page.
    let left: Vec<Vec<(usize, &Line)>> = pages
        .iter()
        .zip(&in_margins)
        .map(|(page, flags)| page.lines.iter().enumerate().filter(|(i, _)| !flags[*i]).collect())
        .collect();

    let mut numbers: HashMap<LineRef, Vec<String>> = HashMap::new();
    let mut by_text: HashMap<Vec<String>, Vec<(f32, LineRef)>> = HashMap::new();
    for (page_index, lines) in left.iter().enumerate() {
        if lines.is_empty() {
            continue;
        }
        let only_lines: Vec<&Line> = lines.iter().map(|(_, line)| *line).collect();
        let title = titles(&only_lines);
        for (position, &(line_index, line)) in lines.iter().enumerate() {
            if line.mono
                || line.size > body * TITLE_SIZE_FACTOR
                || title.contains(&position)
                || !line.text.chars().any(char::is_alphabetic)
            {
                continue;
            }
            let (around, found) = split_numbers(&line.text);
            let at = (page_index, line_index);
            numbers.insert(at, found);
            by_text.entry(around).or_default().push((line.baseline - pages[page_index].bottom, at));
        }
    }

    let needed = page_minimum(pages.len());
    by_text
        .into_values()
        .flat_map(|found| groups_in_a_window(found, needed))
        .map(|group| with_steady_numbers(group, pages, &numbers))
        .filter(|group| pages_in(group) >= needed)
        .collect()
}

/// The text with the spaces between two digits taken out, so that a kerned `4 7` is the 47.
fn joined_digits(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let between_digits = |i: usize| {
        chars[i] == ' ' && i > 0 && chars[i - 1].is_ascii_digit() && chars.get(i + 1).is_some_and(char::is_ascii_digit)
    };
    chars.iter().enumerate().filter(|&(i, _)| !between_digits(i)).map(|(_, c)| *c).collect()
}

/// The lines of the margin groups with a page number: running headers and footers like
/// `Example Author    47`. They are page furniture, never the row of a table.
///
/// A number follows the page when its value minus the page number is the same offset on at
/// least [`margin_minimum`] different pages of the group; only the lines with such an offset
/// count. Any number of a line may be the one: the lines of a group may not have the same
/// number of digit runs, so the numbers are not matched by position. A number that does not
/// change (a year) gives a different offset on every page, so it can only reach the minimum
/// by chance with as many numbers as pages. Pages are counted, not lines, so several lines
/// of one page do not prove anything. A line with no numbers, only the same numbers or
/// amounts that change is not furniture: a table header that repeats looks like that.
fn page_furniture(pages: &[PageLines], margins: &[Vec<LineRef>]) -> Vec<Vec<bool>> {
    let needed = margin_minimum(pages.len());
    let mut flags = no_flags(pages);
    for group in margins {
        let offsets: Vec<(LineRef, Vec<i64>)> = group
            .iter()
            .map(|&(page, line)| {
                let text = &pages[page].lines[line].text;
                let numbers = [text.clone(), joined_digits(text)].into_iter().flat_map(|t| split_numbers(&t).1);
                let rules = numbers.flat_map(|number| NumberRule::candidates(&number, pages[page].number));
                let offsets = rules.filter_map(|rule| match rule {
                    NumberRule::FollowsPage(offset) => Some(offset),
                    NumberRule::Same(_) => None,
                });
                ((page, line), offsets.collect())
            })
            .collect();
        let mut pages_with: HashMap<i64, BTreeSet<usize>> = HashMap::new();
        for ((page, _), found) in &offsets {
            for &offset in found {
                pages_with.entry(offset).or_default().insert(*page);
            }
        }
        for ((page, line), found) in &offsets {
            if found.iter().any(|offset| pages_with[offset].len() >= needed) {
                flags[*page][*line] = true;
            }
        }
    }
    flags
}

/// Takes out of the groups, margin groups and page groups alike, the lines that are rows of a
/// table with other rows that do not repeat (the header of a table that goes on over several
/// pages): leaving rows out of a table would break it, unless the whole table repeats.
///
/// Keeping some rows can leave a group on too few pages (the minimum of its own kind), and then
/// it removes nothing. Its other rows no longer repeat and may belong to another table: start
/// again until nothing changes.
///
/// A table is protected as a run of rows (see [`tables::row_runs`]), not as a built table: a
/// stamp in the next line joins the run and makes it a bad table, but the header must stay
/// anyway. In doubt, the text stays, so the runs that `tables::detect` skips (indexes,
/// listings) are protected too. The runs are searched over all the lines of the page, the
/// margins included, or a header in the margin would not be part of its run. Lines in a group
/// that are not rows (fewer than [`tables::MIN_COLUMNS`] cells, code too) are left out of the
/// search: they may go, and the final detection would see the rows around them joined. Taking
/// them out can only join runs, never split one, because a run never holds such a line.
///
/// A header of several lines right above a protected run (see `tables::header_start`) stays
/// too, so a table that goes on over several pages keeps its header on each one; not when a
/// running header with a page number would be part of it.
///
/// The lines of a margin group with a page number (see [`page_furniture`]) are left out of the
/// search too, and never protected: a running header with a page number, right above a table,
/// would become its first row. Only the lines still in a group count: if protecting other rows
/// leaves their group on too few pages, it removes nothing, its lines stay and are searched
/// again, so the last pass always agrees with what is really removed. A running header in
/// columns WITHOUT a page number cannot be told apart from the header of a table: if it is
/// right above a table, it stays.
fn protect_table_rows(
    pages: &[PageLines],
    margins: &mut Vec<Vec<LineRef>>,
    groups: &mut Vec<Vec<LineRef>>,
    pitch: impl Fn(&[&Line]) -> f32,
) {
    let (margin_needed, page_needed) = (margin_minimum(pages.len()), page_minimum(pages.len()));
    let page_lines: Vec<Vec<&Line>> = pages.iter().map(|page| page.lines.iter().collect()).collect();
    let page_cells: Vec<Vec<Vec<tables::Cell>>> = page_lines.iter().map(|lines| tables::line_cells(lines)).collect();
    let page_counts: Vec<Vec<usize>> =
        page_cells.iter().map(|cells| cells.iter().map(Vec::len).collect()).collect();
    let furniture = page_furniture(pages, margins);
    loop {
        // The final detection runs on the lines that remain once the groups are out, so the
        // pitch is measured on those: a dense stamp measured too would lower it, and the table
        // would not be found. When the loop ends, groups and pitch are those of the end result.
        let (gone, _) = removal_flags(pages, margins.iter().chain(&*groups));
        let remaining: Vec<&Line> = pages
            .iter()
            .zip(&gone)
            .flat_map(|(page, flags)| page.lines.iter().zip(flags).filter(|(_, gone)| !**gone).map(|(l, _)| l))
            .collect();
        let pitch = pitch(&remaining);

        let repeated = flags_of(pages, margins.iter().chain(&*groups));
        let mut keep = no_flags(pages);
        for (page_index, lines) in page_lines.iter().enumerate() {
            let counts = &page_counts[page_index];
            let searched: Vec<usize> = (0..lines.len())
                .filter(|&line| {
                    let can_go = repeated[page_index][line];
                    !(can_go && (counts[line] < tables::MIN_COLUMNS || furniture[page_index][line]))
                })
                .collect();
            let searched_lines: Vec<&Line> = searched.iter().map(|&line| lines[line]).collect();
            let searched_counts: Vec<usize> = searched.iter().map(|&line| counts[line]).collect();
            let mut stop = 0;
            for run in tables::row_runs(&searched_lines, &searched_counts, pitch) {
                let rows = &searched[run];
                if rows.len() >= tables::MIN_ROWS && !rows.iter().all(|&line| repeated[page_index][line]) {
                    for &line in rows {
                        keep[page_index][line] = true;
                    }
                    // A header of several lines stays with the rows, unless a running header
                    // with a page number is part of it. It is right above the run, or it is
                    // the start of the run itself: its one-cell lines were left out of the
                    // search, so its lines with several cells joined the rows below.
                    let cells = &page_cells[page_index];
                    let row_cells: Vec<Vec<tables::Cell>> = rows.iter().map(|&line| cells[line].clone()).collect();
                    for k in 0..rows.len() {
                        if k > 0 && rows[k] == rows[k - 1] + 1 {
                            continue;
                        }
                        let header = tables::header_start(lines, cells, rows[k], stop, &row_cells[k..], pitch)
                            .filter(|&start| k == 0 || start <= rows[0])
                            .filter(|&start| !(start..rows[k]).any(|line| furniture[page_index][line]));
                        for line in header.into_iter().flat_map(|start| start..rows[k]) {
                            keep[page_index][line] = true;
                        }
                    }
                    // the next header is never searched inside this table
                    stop = rows[rows.len() - 1] + 1;
                }
            }
        }
        let before: usize = margins.iter().chain(&*groups).map(Vec::len).sum();
        for (kind, needed) in [(&mut *margins, margin_needed), (&mut *groups, page_needed)] {
            for group in kind.iter_mut() {
                group.retain(|&(page, line)| !keep[page][line]);
            }
            kind.retain(|group| pages_in(group) >= needed);
        }
        if margins.iter().chain(&*groups).map(Vec::len).sum::<usize>() == before {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pdf_reader::glyphs::Glyph;
    use std::sync::Arc;

    const PITCH: f32 = 12.0;

    /// A line made of cells (text, left x), each glyph half the size wide.
    fn cells_line(page: u32, cells: &[(&str, f32)], baseline: f32, size: f32, mono: bool) -> Line {
        let glyphs = cells
            .iter()
            .flat_map(|&(text, left)| {
                text.chars().enumerate().map(move |(i, ch)| Glyph {
                    ch,
                    left: left + i as f32 * size * 0.5,
                    right: left + (i as f32 + 1.0) * size * 0.5,
                    bottom: baseline,
                    top: baseline + size,
                    size,
                    font: Arc::from("F"),
                    mono,
                    style: Default::default(),
                })
            })
            .collect();
        Line::from_glyphs(page, glyphs).unwrap()
    }

    fn line(page: u32, text: &str, baseline: f32) -> Line {
        cells_line(page, &[(text, 50.0)], baseline, 10.0, false)
    }

    /// Pages `first..=last` with a body line that differs on each page, plus `extra`.
    fn pages(first: u32, last: u32, extra: impl Fn(u32) -> Vec<Line>) -> Vec<PageLines> {
        (first..=last)
            .map(|n| {
                let word = char::from_u32('a' as u32 + n).unwrap().to_string().repeat(40);
                let mut lines = vec![line(n, &word, 500.0)];
                lines.extend(extra(n));
                PageLines { number: n, width: 595.0, height: 842.0, bottom: 0.0, lines }
            })
            .collect()
    }

    fn remove(pages: &[PageLines], mode: RepeatedText) -> (Vec<Vec<bool>>, Option<ConversionWarning>) {
        lines_to_remove(pages, mode, MarginBands::TopAndBottom, |_| PITCH, |_| Vec::new())
    }

    /// The texts left out by `FirstOnly`, with their page numbers.
    fn removed(pages: &[PageLines]) -> Vec<(u32, &str)> {
        let (flags, warning) = remove(pages, RepeatedText::FirstOnly);
        let out: Vec<(u32, &str)> = pages
            .iter()
            .zip(&flags)
            .flat_map(|(p, f)| p.lines.iter().zip(f).filter(|(_, gone)| **gone).map(|(l, _)| (p.number, l.text.as_str())))
            .collect();
        // the report always counts exactly what is left out
        assert_eq!(warning.map(|w| (w.code, w.detail, w.page)), (!out.is_empty()).then(|| {
            ("repeatedTextRemoved".to_string(), out.len().to_string(), None)
        }));
        out
    }

    #[test]
    fn numbers_are_split_from_the_text() {
        let (around, numbers) = split_numbers("Page 6 / 41");
        assert_eq!(around, ["Page ", " / ", ""]);
        assert_eq!(numbers, ["6", "41"]);
        // a `#` in the text is never taken for a number
        assert_ne!(split_numbers("C#").0, split_numbers("C5").0);
    }

    #[test]
    fn each_mode_treats_a_footer_outside_the_margins_differently() {
        let doc = pages(1, 4, |n| vec![line(n, "Example Street", 140.0)]);
        for mode in [RepeatedText::Margins, RepeatedText::Keep] {
            let (flags, warning) = remove(&doc, mode);
            assert!(flags.iter().flatten().all(|gone| !gone), "{mode:?}");
            assert_eq!(warning, None, "{mode:?}");
        }
        assert_eq!(removed(&doc), [(2, "Example Street"), (3, "Example Street"), (4, "Example Street")]);
    }

    #[test]
    fn the_margins_keep_the_first_appearance_too_also_in_a_page_range() {
        let doc = pages(7, 10, |n| vec![line(n, "Book title", 800.0), line(n, &n.to_string(), 30.0)]);
        let (margins, warning) = remove(&doc, RepeatedText::Margins);
        assert!(margins.iter().all(|f| f == &[false, true, true]));
        assert_eq!(warning, None);
        assert!(remove(&doc, RepeatedText::Keep).0.iter().flatten().all(|gone| !gone));
        assert_eq!(
            removed(&doc),
            [(8, "Book title"), (8, "8"), (9, "Book title"), (9, "9"), (10, "Book title"), (10, "10")]
        );
    }

    #[test]
    fn numbers_that_follow_the_page_are_accepted_past_page_nine() {
        // the document's own numbering can start at another page
        let doc = pages(8, 12, |n| vec![line(n, &format!("Ref 2024 PAGE: {} / 41", n - 2), 120.0)]);
        assert_eq!(removed(&doc).len(), 4);
    }

    #[test]
    fn amounts_and_dates_that_change_are_never_repeated_text() {
        let amounts = [120, 85, 300, 47, 912];
        let doc = pages(1, 5, |n| {
            let amount = amounts[n as usize - 1];
            vec![line(n, &format!("Total: {amount} EUR"), 300.0), line(n, &format!("Date: {amount}/2024"), 200.0)]
        });
        assert_eq!(removed(&doc), []);
    }

    #[test]
    fn a_long_code_must_be_the_same_on_every_page() {
        let code = "12345678901234567890123";
        let doc = pages(1, 4, |n| {
            vec![line(n, &format!("Code {code}"), 300.0), line(n, &format!("Code {code}{n}"), 200.0)]
        });
        assert_eq!(removed(&doc).iter().map(|(_, t)| *t).collect::<Vec<_>>(), vec![format!("Code {code}"); 3]);
    }

    #[test]
    fn a_line_whose_number_breaks_the_rule_stays() {
        let doc = pages(1, 6, |n| vec![line(n, &format!("Sheet {}", if n == 4 { 99 } else { n }), 300.0)]);
        let gone: Vec<u32> = removed(&doc).iter().map(|(page, _)| *page).collect();
        assert_eq!(gone, [2, 3, 5, 6]);
    }

    #[test]
    fn outside_the_margins_it_takes_most_pages_and_at_least_three() {
        let on = |last: u32, total: u32| pages(1, total, move |n| if n <= last { vec![line(n, "Stamp", 300.0)] } else { vec![] });
        assert_eq!(removed(&on(7, 10)), []);
        assert_eq!(removed(&on(8, 10)).len(), 7);
        assert_eq!(removed(&on(2, 2)), []);
    }

    #[test]
    fn each_height_and_each_text_is_its_own_group() {
        let doc = pages(1, 6, |n| vec![line(n, "Stamp", if n % 2 == 0 { 300.0 } else { 200.0 })]);
        assert_eq!(removed(&doc), []);
        let doc = pages(1, 4, |n| vec![line(n, "Stamp", 300.0), line(n, "Stamp", 200.0)]);
        assert_eq!(removed(&doc).len(), 6, "once at each height");
    }

    #[test]
    fn a_chain_of_lines_each_within_the_tolerance_is_not_one_group() {
        let doc = pages(1, 10, |n| vec![line(n, "Answer:", 200.0 + 4.0 * n as f32)]);
        assert_eq!(removed(&doc), []);
    }

    #[test]
    fn a_stamp_that_drifts_within_the_tolerance_is_one_group() {
        let doc = pages(1, 5, |n| vec![line(n, "Stamp", 299.0 + n as f32)]);
        assert_eq!(removed(&doc).len(), 4);
    }

    #[test]
    fn a_lone_line_just_outside_the_window_does_not_split_the_rest() {
        // the stamp is at 300 to 304 pt on 9 pages; the line of page 10 is at 299 pt, 5 pt from the top
        let height = |n: u32| if n == 10 { 299.0 } else { 300.0 + (n % 5) as f32 };
        let doc = pages(1, 10, |n| vec![line(n, "Stamp", height(n))]);
        let gone: Vec<u32> = removed(&doc).iter().map(|(page, _)| *page).collect();
        assert_eq!(gone, [2, 3, 4, 5, 6, 7, 8, 9], "the first one stays, and so does the outlier");
    }

    #[test]
    fn two_clusters_of_the_same_text_are_two_groups() {
        let doc = pages(1, 6, |n| {
            vec![line(n, "Stamp", 300.0 + n as f32 / 4.0), line(n, "Stamp", 200.0 + n as f32 / 4.0)]
        });
        assert_eq!(removed(&doc).len(), 10, "all but the first of each cluster");
    }

    #[test]
    fn numbers_without_letters_outside_the_margins_stay() {
        let doc = pages(1, 4, |n| vec![line(n, "2024", 300.0)]);
        assert_eq!(removed(&doc), []);
    }

    #[test]
    fn big_text_and_code_stay() {
        let doc = pages(1, 4, |n| {
            vec![
                cells_line(n, &[("Exercise", 50.0)], 400.0, 14.0, false),
                cells_line(n, &[("return x", 50.0)], 300.0, 10.0, true),
            ]
        });
        assert_eq!(removed(&doc), []);
    }

    #[test]
    fn the_given_titles_stay() {
        let doc = pages(1, 4, |n| vec![line(n, "Summary", 600.0), line(n, "Stamp", 300.0)]);
        let topmost = |lines: &[&Line]| {
            (0..lines.len()).max_by(|a, b| lines[*a].baseline.total_cmp(&lines[*b].baseline)).into_iter().collect()
        };
        let (flags, _) =
            lines_to_remove(&doc, RepeatedText::FirstOnly, MarginBands::BottomOnly, |_| PITCH, topmost);
        assert_eq!(flags[0], [false, false, false]);
        assert!(flags[1..].iter().all(|f| f == &[false, false, true]));
    }

    /// A header row and two rows more; `row` gives the text of those.
    fn table(n: u32, row: impl Fn(u32) -> String) -> Vec<Line> {
        let cells = |a: &str, b: &str, y: f32| cells_line(n, &[(a, 50.0), (b, 250.0)], y, 10.0, false);
        vec![cells("Name", "Result", 400.0), cells(&row(1), "good", 388.0), cells(&row(2), "good", 376.0)]
    }

    #[test]
    fn the_header_of_a_table_that_goes_on_stays_on_every_page() {
        let word = |n: u32, i: u32| char::from_u32('a' as u32 + n * 3 + i).unwrap().to_string().repeat(6);
        let doc = pages(1, 4, |n| table(n, |i| word(n, i)));
        assert_eq!(removed(&doc), []);
    }

    #[test]
    fn a_footer_laid_out_as_a_table_is_removed_when_all_of_it_repeats() {
        let doc = pages(1, 4, |n| table(n, |i| if i == 1 { "Office".into() } else { "Phone".into() }));
        assert_eq!(removed(&doc).len(), 9);
    }

    #[test]
    fn a_group_left_on_too_few_pages_by_a_table_is_not_removed() {
        // the header is also a plain line on pages 1 to 3, and part of a table on 4 and 5
        let doc = pages(1, 5, |n| {
            let mut lines = table(n, |i| char::from_u32('a' as u32 + n * 3 + i).unwrap().to_string().repeat(6));
            if n <= 3 {
                lines.truncate(1);
            }
            lines
        });
        assert_eq!(removed(&doc), []);
    }

    /// Words that differ on every page and row, so that no data row repeats.
    fn word(n: u32, i: u32) -> String {
        char::from_u32('a' as u32 + n * 3 + i).unwrap().to_string().repeat(6)
    }

    /// A line of cells for the tests below.
    fn row(n: u32, cells: &[(&str, f32)], y: f32) -> Line {
        cells_line(n, cells, y, 10.0, false)
    }

    /// A table with a header at `top` and `data` rows every 12 pt that differ on each page.
    fn table_from(n: u32, top: f32, data: u32) -> Vec<Line> {
        let mut lines = vec![row(n, &[("Name", 50.0), ("Result", 250.0)], top)];
        lines.extend((1..=data).map(|i| row(n, &[(&word(n, i), 50.0), ("good", 250.0)], top - 12.0 * i as f32)));
        lines
    }

    fn long_table(n: u32, data: u32) -> Vec<Line> {
        table_from(n, 400.0, data)
    }

    fn headers_left_out(doc: &[PageLines]) -> Vec<u32> {
        removed(doc).iter().filter(|(_, text)| text.contains("Name")).map(|(page, _)| *page).collect()
    }

    #[test]
    fn a_stamp_right_below_a_table_does_not_cost_its_header() {
        // the stamp joins the run of rows, so the run is not a clean table: it stays whole
        let stamp = |n: u32, y: f32| row(n, &[(&"stamp".repeat(10), 50.0), ("office", 400.0)], y);
        let doc = pages(1, 4, |n| {
            let mut lines = long_table(n, 3);
            lines.push(stamp(n, 352.0));
            lines
        });
        assert_eq!(removed(&doc), []);
        // a stamp further away is not part of the table
        let doc = pages(1, 4, |n| {
            let mut lines = long_table(n, 3);
            lines.push(stamp(n, 250.0));
            lines
        });
        assert!(headers_left_out(&doc).is_empty());
    }

    #[test]
    fn a_footer_in_columns_that_all_repeats_and_is_alone_is_removed() {
        let doc = pages(1, 4, |n| {
            (0..3).map(|i| row(n, &[("Office", 50.0), ("Phone", 250.0)], 300.0 - 12.0 * i as f32)).collect()
        });
        assert_eq!(removed(&doc).len(), 9);
    }

    #[test]
    fn a_header_of_several_lines_stays_on_every_page() {
        // the first row is far enough to start a run of its own, or close enough to join the
        // header line with two cells once the one-cell line is out of the search
        for first_row in [400.0, 406.0] {
            let doc = pages(1, 4, |n| {
                let mut lines =
                    vec![row(n, &[("Name", 50.0), ("Total", 250.0)], 430.0), row(n, &[("hours", 255.0)], 418.0)];
                lines.extend((0..3).map(|i| {
                    row(n, &[(&word(n, i), 50.0), (&format!("{n}{i},00"), 250.0)], first_row - 12.0 * i as f32)
                }));
                lines
            });
            assert_eq!(removed(&doc), [], "first row at {first_row}");
        }
    }

    #[test]
    fn a_run_of_only_two_rows_gives_no_protection() {
        // known limit: a table needs a header and two rows, so a header over one row is not one
        let doc = pages(1, 4, |n| long_table(n, 1));
        assert_eq!(headers_left_out(&doc), [2, 3, 4]);
    }

    #[test]
    fn a_table_header_in_the_margin_stays_too() {
        // y=760 is in the top band of a page 842 pt high, so the header is also a margin group
        let doc = pages(1, 4, |n| table_from(n, 760.0, 3));
        assert_eq!(removed(&doc), []);
    }

    #[test]
    fn a_margin_group_left_on_too_few_pages_by_a_table_removes_nothing() {
        // five pages need the header on three: it is a table on pages 3 to 5, so only two are left
        let doc = pages(1, 5, |n| table_from(n, 760.0, if n <= 2 { 0 } else { 3 }));
        assert_eq!(removed(&doc), []);
    }

    #[test]
    fn one_cell_margin_text_is_still_kept_once_beside_a_table_in_the_margin() {
        let doc = pages(1, 4, |n| {
            let mut lines = table_from(n, 760.0, 3);
            lines.push(line(n, "Book title", 800.0));
            lines.push(line(n, &n.to_string(), 30.0));
            lines
        });
        assert_eq!(
            removed(&doc),
            [(2, "Book title"), (2, "2"), (3, "Book title"), (3, "3"), (4, "Book title"), (4, "4")]
        );
    }

    #[test]
    fn a_footer_in_columns_in_the_margin_that_all_repeats_is_removed() {
        let doc = pages(1, 4, |n| {
            (0..3).map(|i| row(n, &[("Office", 50.0), ("Phone", 250.0)], 60.0 - 12.0 * i as f32)).collect()
        });
        assert_eq!(removed(&doc).len(), 9);
    }

    /// A running header with a page number, in the top margin.
    fn running_header(n: u32, y: f32) -> Line {
        row(n, &[("Example Author", 50.0), (&n.to_string(), 450.0)], y)
    }

    #[test]
    fn a_running_header_with_a_page_number_is_not_a_table_row() {
        // the table header is the same on every page, and it is right below the running header
        let doc = pages(1, 4, |n| {
            let mut lines = table_from(n, 760.0, 3);
            lines.insert(0, running_header(n, 772.0));
            lines
        });
        let gone = removed(&doc);
        assert_eq!(gone.iter().map(|(page, _)| *page).collect::<Vec<_>>(), [2, 3, 4]);
        assert!(gone.iter().all(|(_, text)| text.starts_with("Example Author")), "{gone:?}");
    }

    #[test]
    fn a_margin_row_with_an_amount_that_does_not_follow_the_page_is_protected() {
        let amounts = [120, 85, 300, 47];
        let doc = pages(1, 4, |n| {
            let mut lines = table_from(n, 760.0, 2);
            lines[0] = row(n, &[(&word(n, 0), 50.0), ("Result", 250.0)], 760.0);
            let amount = amounts[n as usize - 1].to_string();
            lines.push(row(n, &[("Total", 50.0), (&amount, 250.0)], 736.0));
            lines
        });
        assert_eq!(removed(&doc), []);
    }

    #[test]
    fn a_constant_number_in_a_table_header_does_not_make_it_page_furniture() {
        let doc = pages(1, 4, |n| {
            let mut lines = table_from(n, 760.0, 3);
            lines[0] = row(n, &[("Name", 50.0), ("Result 2026", 250.0)], 760.0);
            lines
        });
        assert_eq!(removed(&doc), []);
    }

    #[test]
    fn a_document_without_lines_has_nothing_to_remove() {
        assert_eq!(remove(&[], RepeatedText::FirstOnly), (vec![], None));
        let mut empty = pages(1, 3, |_| vec![]);
        empty.iter_mut().for_each(|p| p.lines.clear());
        assert_eq!(removed(&empty), []);
    }
}
