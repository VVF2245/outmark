//! The reader stages run over the synthetic PDFs in `fixtures/pdf/`
//! (written in Typst by us; see the README there).
//!
//! If a test here fails after upgrading Typst, regenerate the fixtures first:
//! `cargo run -p outmark-engines --example gen_fixtures`.

use std::path::PathBuf;

use outmark_core::ConversionWarning;

use super::clean::{MarginBands, repeated_margin_lines};
use super::lines::{Line, PageLines, group_lines};
use super::pdfium::{PdfSource, PdfiumLocation};
use super::{extract_pages, test_support};
use crate::pdf::compile_typst;

fn fixtures_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/pdf")
}

fn lines_of(location: &PdfiumLocation, source: PdfSource<'_>) -> Vec<PageLines> {
    extract_pages(location, source, 1, 0)
        .expect("fixture readable")
        .into_iter()
        .map(group_lines)
        .collect()
}

/// Reads a committed fixture into lines; `None` when PDFium is not available (skipped).
fn read(name: &str) -> Option<Vec<PageLines>> {
    let location = test_support::pdfium()?;
    let path = fixtures_dir().join(name);
    Some(lines_of(&location, PdfSource::Path(&path)))
}

fn texts(page: &PageLines) -> Vec<&str> {
    page.lines.iter().map(|l| l.text.as_str()).collect()
}

/// Sizes are rounded to 0.1 pt by the reader, so compare with a small tolerance.
#[track_caller]
fn assert_size(actual: f32, expected: f32) {
    assert!((actual - expected).abs() < 0.06, "size {actual}, expected {expected}");
}

#[test]
fn committed_pdfs_match_their_typst_sources() {
    let Some(location) = test_support::pdfium() else { return };
    for name in ["slides", "notes", "twocol", "table", "clauses", "images", "diagram", "repeated", "multiline-header", "toc", "emphasis", "math"] {
        let source = std::fs::read_to_string(fixtures_dir().join(format!("{name}.typ"))).unwrap();
        let fresh = compile_typst(&source, super::images::fixture_assets()).expect("fixture source compiles");
        let committed = lines_of(&location, PdfSource::Path(&fixtures_dir().join(format!("{name}.pdf"))));
        let regenerated = lines_of(&location, PdfSource::Bytes(&fresh));
        // Compare what the reader sees (not the bytes, which may differ across Typst versions).
        let as_text = |pages: &[PageLines]| -> Vec<Vec<String>> {
            pages.iter().map(|p| p.lines.iter().map(|l| l.text.clone()).collect()).collect()
        };
        assert_eq!(
            as_text(&committed),
            as_text(&regenerated),
            "{name}.pdf is stale: run `cargo run -p outmark-engines --example gen_fixtures`"
        );
    }
}

#[test]
fn slides_are_landscape_with_the_title_on_top_and_a_repeated_footer() {
    let Some(pages) = read("slides.pdf") else { return };
    assert_eq!(pages.len(), 8);
    assert!(pages.iter().all(|p| p.width > p.height), "16:9 slides are landscape");

    assert_eq!(pages[0].lines[0].text, "Introducción a las bases de datos");
    assert_size(pages[0].lines[0].size, 28.0);

    let second = &pages[1];
    assert_eq!(second.lines[0].text, "¿Qué es una base de datos?");
    // title and bullets are close in size (20 vs 18 pt): position, not size, tells them apart
    assert_size(second.lines[0].size, 20.0);
    assert!(second.lines[1..5].iter().all(|l| (l.size - 18.0).abs() < 0.06));
    assert!(second.lines.iter().all(|l| l.baseline <= second.lines[0].baseline));
    // bullets have a marker glyph (whichever the Typst version draws) and nested ones are indented
    assert!(second.lines[1].text.ends_with(" Colección organizada de datos"));
    assert!(!second.lines[1].text.starts_with(char::is_alphanumeric), "{}", second.lines[1].text);
    assert!(second.lines[3].left > second.lines[1].left, "nested bullet is indented");

    // slide mode: footers only. The footer goes on every slide; nothing else does.
    let flags = repeated_margin_lines(&pages, MarginBands::BottomOnly);
    for (page, page_flags) in pages.iter().zip(&flags) {
        let footer = page.lines.len() - 1;
        assert!(page.lines[footer].text.starts_with("Bases de datos · Curso 2026"));
        assert!(page_flags[footer], "footer on page {} must be flagged", page.number);
        assert_eq!(page_flags.iter().filter(|f| **f).count(), 1, "only the footer is flagged");
    }
}

#[test]
fn bullets_that_wrap_in_a_real_pdf_have_a_hanging_indent_and_are_joined() {
    use crate::pdf_reader::slides::{SlideOptions, slides_to_document};
    use outmark_core::{BlockKind, Inline};

    let Some(pages) = read("slides.pdf") else { return };
    let slide = &pages[2];
    // the long bullet takes three lines and its nested bullet three more: the PDF really wraps
    assert_eq!(slide.lines.len(), 11, "{:?}", texts(slide));
    let wrapped = &slide.lines[5];
    assert!(wrapped.left > slide.lines[4].left, "wrapped lines are indented under the text");

    let (document, _) = slides_to_document(&pages, SlideOptions::default());
    let BlockKind::List { items, .. } = &document.blocks.iter().filter(|b| b.page == Some(3)).nth(1).unwrap().kind
    else {
        panic!("slide 3 has a list")
    };
    assert_eq!(items.len(), 4, "wrapped lines did not create extra items");
    let BlockKind::Paragraph(text) = &items[3].blocks[0].kind else { panic!() };
    let Inline::Text(text) = &text[0] else { panic!() };
    assert!(text.starts_with("Una relación") && text.ends_with("dentro de la misma tabla"), "{text}");
    assert_eq!(items[3].blocks.len(), 2, "the nested bullet hangs from the long one");
}

#[test]
fn a_title_repeated_on_several_slides_is_kept() {
    let Some(pages) = read("slides.pdf") else { return };
    let repeated: Vec<&PageLines> =
        pages.iter().filter(|p| p.lines[0].text == "Ejemplo").collect();
    assert_eq!(repeated.len(), 3);

    // with either band setting: the title is bigger than the body, so it is never furniture
    for bands in [MarginBands::BottomOnly, MarginBands::TopAndBottom] {
        let flags = repeated_margin_lines(&pages, bands);
        for page in &repeated {
            assert!(!flags[page.number as usize - 1][0], "{bands:?}: the title was removed");
        }
    }
}

#[test]
fn notes_have_three_heading_levels_code_and_page_furniture() {
    let Some(pages) = read("notes.pdf") else { return };
    assert!(pages.len() >= 3);

    let first = &pages[0];
    let size_of = |text: &str| first.lines.iter().find(|l| l.text == text).map(|l| l.size).unwrap();
    assert_size(size_of("Fundamentos"), 25.0);
    assert_size(size_of("Variables y tipos"), 17.0);
    assert_size(size_of("Tipos básicos"), 14.5);

    // body text is the most frequent size by number of glyphs
    let glyphs_at = |is_body: bool| -> usize {
        pages
            .iter()
            .flat_map(|p| &p.lines)
            .filter(|l| ((l.size - 12.0).abs() < 0.06) == is_body)
            .map(|l| l.glyphs.len())
            .sum()
    };
    assert!(glyphs_at(true) > glyphs_at(false));

    let code: Vec<&str> = first.lines.iter().filter(|l| l.mono).map(|l| l.text.as_str()).collect();
    assert_eq!(code, ["edad = 20", "nombre = \"Ana\"", "print(nombre, edad)"]);

    // the running header and the page numbers are found; the body is not touched
    let flags = repeated_margin_lines(&pages, MarginBands::TopAndBottom);
    for (page, page_flags) in pages.iter().zip(&flags) {
        for (line, flagged) in page.lines.iter().zip(page_flags) {
            let furniture = line.text.starts_with("Apuntes de programación")
                || line.text.chars().all(|c| c.is_ascii_digit());
            assert_eq!(*flagged, furniture, "page {} line {:?}", page.number, line.text);
        }
    }
}

#[test]
fn a_stamp_above_the_bottom_margin_is_kept_only_the_first_time() {
    use crate::markdown_writer::to_markdown;
    use crate::pdf_reader::notes::{NoteOptions, notes_to_document};
    use crate::pdf_reader::repeated::RepeatedText;

    let Some(pages) = read("repeated.pdf") else { return };
    assert_eq!(pages.len(), 10);
    let stamp = ["Calle Inventada", "registro 2024 / 317", "PÁGINA:", "VERIFICACIÓN"];
    for page in &pages {
        for text in stamp {
            let line = page.lines.iter().find(|l| l.text.contains(text)).expect("every page has the stamp");
            let fraction = (line.baseline - page.bottom) / page.height;
            assert!((0.125..0.19).contains(&fraction), "page {}: {text} at {fraction}", page.number);
        }
    }

    let convert = |repeated| {
        let (document, warnings) = notes_to_document(&pages, NoteOptions { repeated });
        let removed: Vec<String> =
            warnings.into_iter().filter(|w| w.code == "repeatedTextRemoved").map(|w| w.detail).collect();
        (to_markdown(&document, "repeated_images").text, removed)
    };
    for (mode, times, warning) in [
        (RepeatedText::Margins, 10, vec![]),
        (RepeatedText::FirstOnly, 1, vec!["36".to_string()]),
        (RepeatedText::Keep, 10, vec![]),
    ] {
        let (text, removed) = convert(mode);
        for repeated in stamp {
            assert_eq!(text.matches(repeated).count(), times, "{mode:?}: {repeated}\n{text}");
        }
        assert_eq!(removed, warning, "{mode:?}");
        // the content stays: each page has its own text, and its amount at the same place
        assert_eq!(text.matches("Este apartado describe").count(), 10, "{mode:?}");
        assert_eq!(text.matches("Total del presupuesto").count(), 10, "{mode:?}");
    }
    assert!(convert(RepeatedText::FirstOnly).0.contains("PÁGINA: 1 / 10"));
}

#[test]
fn a_slide_title_as_big_as_the_body_stays_when_only_the_first_appearance_is_kept() {
    use crate::pdf_reader::repeated::RepeatedText;
    use crate::pdf_reader::slides::{SlideOptions, slides_to_document};
    use outmark_core::{BlockKind, Inline};

    let source = r#"
#set page(width: 720pt, height: 405pt, margin: 40pt)
#set text(size: 18pt)
#for tema in ("rojo", "verde", "azul", "blanco") {
  place(top + left)[Resumen]
  place(top + left, dy: 100pt)[El color de esta diapositiva es el #tema]
  place(top + left, dy: 200pt)[Curso de ejemplo]
  pagebreak(weak: true)
}
"#;
    let Some(location) = test_support::pdfium() else { return };
    let pdf = compile_typst(source, Default::default()).expect("source compiles");
    let pages = lines_of(&location, PdfSource::Bytes(&pdf));
    assert_eq!(pages.len(), 4);

    let (document, warnings) = slides_to_document(&pages, SlideOptions { repeated: RepeatedText::FirstOnly });
    let titles = document.blocks.iter().filter(|b| {
        matches!(&b.kind, BlockKind::Heading { content, .. } if content == &[Inline::Text("Resumen".to_string())])
    });
    assert_eq!(titles.count(), 4);
    let found: Vec<(&str, &str)> = warnings.iter().map(|w| (w.code.as_str(), w.detail.as_str())).collect();
    assert_eq!(found, [("repeatedTextRemoved", "3")]);
}

/// Compiles `source` in memory and reads it with PDFium; `None` when PDFium is not available (skipped).
fn compile_and_read(source: &str) -> Option<Vec<PageLines>> {
    let location = test_support::pdfium()?;
    let pdf = compile_typst(source, Default::default()).expect("source compiles");
    Some(lines_of(&location, PdfSource::Bytes(&pdf)))
}

fn notes_convert(
    pages: &[PageLines],
    repeated: crate::pdf_reader::repeated::RepeatedText,
) -> (String, Vec<ConversionWarning>) {
    use crate::markdown_writer::to_markdown;
    use crate::pdf_reader::notes::{NoteOptions, notes_to_document};

    let (document, warnings) = notes_to_document(pages, NoteOptions { repeated });
    (to_markdown(&document, "repeated_content").text, warnings)
}

fn notes_markdown(pages: &[PageLines], repeated: crate::pdf_reader::repeated::RepeatedText) -> String {
    notes_convert(pages, repeated).0
}

/// Portrait pages whose lines are all outside the top and bottom 12 %, where the margin rules never reach.
#[track_caller]
fn assert_portrait_and_outside_the_margins(pages: &[PageLines]) {
    for page in pages {
        assert!(page.width < page.height, "page {} is not portrait", page.number);
        for line in &page.lines {
            let fraction = (line.baseline - page.bottom) / page.height;
            assert!((0.13..0.87).contains(&fraction), "page {}: {:?} at {fraction}", page.number, line.text);
        }
    }
}

/// The index of the first line that starts with `start`.
fn position_of(page: &PageLines, start: &str) -> usize {
    page.lines.iter().position(|l| l.text.starts_with(start)).unwrap_or_else(|| panic!("page {} lacks {start}", page.number))
}

/// The first row of every table in the Markdown that has this header row, followed by its column styles.
fn first_rows_under(markdown: &str, header: &str) -> Vec<String> {
    let lines: Vec<&str> = markdown.lines().collect();
    let found = lines.windows(3).filter(|w| w[0] == header && w[1].starts_with("| :---"));
    found.map(|w| w[2].to_string()).collect()
}

/// Every key is in the first row of a table that has the real header: one table on each page.
#[track_caller]
fn assert_a_table_with_the_header_for_each(markdown: &str, header: &str, keys: &[&str]) {
    let first_rows = first_rows_under(markdown, header);
    for key in keys {
        let found = first_rows.iter().any(|row| row.starts_with(&format!("| {key} ")));
        assert!(found, "no table with the header {header:?} starts with {key}: {first_rows:?}\n{markdown}");
    }
}

#[test]
fn lines_that_drift_a_few_points_on_every_page_are_not_one_repeated_text() {
    use crate::pdf_reader::repeated::RepeatedText;

    // "Respuesta:" moves 3.5 pt from one page to the next: each page is within the 4 pt of its
    // neighbours, but the first and the last are 17.5 pt apart, so it is never the same stamp
    let source = r#"
#set page(paper: "a4", margin: (x: 50pt, y: 110pt))
#set text(size: 11pt, lang: "es")
#let temas = (
  "La biblioteca del barrio abre los lunes y atiende a los vecinos que piden libros de cocina.",
  "El taller de cerámica empezó con ocho alumnos y un horno prestado por la escuela.",
  "La asociación de pescadores reparte el pescado sobrante entre las familias del puerto.",
  "El huerto comunitario se riega al amanecer, antes de que el sol caliente la tierra.",
  "La banda municipal ensaya los jueves en el salón de actos del ayuntamiento viejo.",
  "El mercado de los sábados se instala en la plaza mayor desde hace más de cuarenta años.",
)
#let respuestas = (
  "Los vecinos aprobaron el horario de la biblioteca.",
  "La escuela devolvió el horno al terminar el curso.",
  "El puerto recibió una ayuda para renovar las cajas.",
  "Hubo una cosecha abundante de tomates y pimientos.",
  "El ayuntamiento prestó las sillas para el concierto.",
  "La plaza se llenó de puestos de queso y de miel.",
)
#for (i, tema) in temas.enumerate() {
  place(top + left, block(width: 300pt, tema))
  place(top + left, dy: 200pt + 3.5pt * i)[Respuesta:]
  place(top + left, dy: 300pt, respuestas.at(i))
  pagebreak(weak: true)
}
"#;
    let Some(pages) = compile_and_read(source) else { return };
    assert_eq!(pages.len(), 6);
    assert_portrait_and_outside_the_margins(&pages);

    // setup: every page has "Respuesta:", 3.5 pt away from the one before, 17.5 pt in the whole run
    let heights: Vec<f32> = pages
        .iter()
        .map(|page| {
            let line = page.lines.iter().find(|l| l.text == "Respuesta:").expect("every page has the line");
            line.baseline - page.bottom
        })
        .collect();
    for pair in heights.windows(2) {
        assert!(((pair[0] - pair[1]).abs() - 3.5).abs() < 0.2, "not 3.5 pt apart: {heights:?}");
    }
    let highest = heights.iter().copied().fold(f32::MIN, f32::max);
    let span = highest - heights.iter().copied().fold(f32::MAX, f32::min);
    assert!((span - 17.5).abs() < 1.0, "span {span}: {heights:?}");

    let keys = ["biblioteca del barrio", "taller de cerámica", "pescadores", "huerto comunitario", "banda municipal",
        "mercado de los sábados", "horario de la biblioteca", "devolvió el horno", "renovar las cajas",
        "tomates y pimientos", "sillas para el concierto", "puestos de queso"];
    for mode in [RepeatedText::Margins, RepeatedText::FirstOnly] {
        let text = notes_markdown(&pages, mode);
        assert_eq!(text.matches("Respuesta:").count(), 6, "{mode:?}\n{text}");
        for key in keys {
            assert_eq!(text.matches(key).count(), 1, "{mode:?}: {key}\n{text}");
        }
    }
}

#[test]
fn the_header_of_a_table_stays_when_a_stamp_is_glued_below_it() {
    use crate::pdf_reader::repeated::RepeatedText;
    use crate::pdf_reader::tables;

    // the table goes on over every page; right below its last row there is a stamp of two cells
    // that do not line up with the columns: together they are not a table, and nothing else
    // repeats in this document
    let source = r#"
#set page(paper: "a4", margin: (x: 50pt, y: 110pt))
#set text(size: 11pt, lang: "es")
#set block(spacing: 0pt)
#let notas = (
  "Compras de la semana para reparar el tejado de la casa de labranza.",
  "Pedido de la segunda obra: el patio de atrás y la cocina nueva.",
  "Materiales para la carpintería de la escalera del granero.",
  "Lista de la pintura de la fachada y de las contraventanas.",
  "Fontanería del baño de arriba y del lavadero del sótano.",
  "Instalación eléctrica del cobertizo donde se guarda el tractor.",
)
#let filas = (
  ("Cemento", "12", "340", "Arena", "7", "95", "Grava", "9", "120"),
  ("Ladrillo", "300", "210", "Yeso", "15", "60", "Cal", "8", "44"),
  ("Madera", "20", "480", "Clavos", "4", "18", "Tornillos", "6", "27"),
  ("Pintura", "10", "250", "Barniz", "3", "72", "Pincel", "5", "31"),
  ("Tubería", "25", "190", "Codo", "14", "56", "Válvula", "2", "83"),
  ("Cable", "40", "135", "Enchufe", "11", "64", "Interruptor", "9", "52"),
)
#for (i, nota) in notas.enumerate() {
  place(top + left, block(width: 300pt, nota))
  place(top + left, dy: 120pt, {
    table(columns: (110pt, 110pt, 110pt), stroke: none, inset: (x: 0pt, y: 3pt),
      [Concepto], [Cantidad], [Importe], ..filas.at(i))
    block(inset: (y: 3pt), grid(columns: (320pt, 100pt),
      [Oficina del registro mercantil de la sala norte, edificio de la plaza], [Folio de control]))
  })
  pagebreak(weak: true)
}
"#;
    let Some(pages) = compile_and_read(source) else { return };
    assert_eq!(pages.len(), 6);
    assert_portrait_and_outside_the_margins(&pages);

    // setup: by distance the stamp is one more row of the table, and its first cell reaches over
    // all the columns, so they would become one column
    let mut header_heights = Vec::new();
    for page in &pages {
        let (header_at, stamp_at) = (position_of(page, "Concepto"), position_of(page, "Oficina"));
        let (header, first_row) = (&page.lines[header_at], &page.lines[header_at + 1]);
        let (last_row, stamp) = (&page.lines[stamp_at - 1], &page.lines[stamp_at]);
        let (header_cells, last_cells, stamp_cells) =
            (tables::cells(header), tables::cells(last_row), tables::cells(stamp));
        assert_eq!((header_cells.len(), last_cells.len(), stamp_cells.len()), (3, 3, 2), "page {}", page.number);
        let (row_step, gap) = (header.baseline - first_row.baseline, last_row.baseline - stamp.baseline);
        assert!(gap > 0.0 && gap <= row_step + 0.5, "page {}: gap {gap}, row step {row_step}", page.number);
        assert!(
            stamp_cells[0].left <= header_cells[0].left && stamp_cells[0].right >= header_cells[2].left,
            "page {}: {header_cells:?} {stamp_cells:?}",
            page.number
        );
        header_heights.push(header.baseline - page.bottom);
    }
    assert!(header_heights.windows(2).all(|pair| (pair[0] - pair[1]).abs() < 0.5), "{header_heights:?}");

    let candidates = |warnings: &[ConversionWarning]| -> Vec<Option<u32>> {
        warnings.iter().filter(|w| w.code == "tableCandidate").map(|w| w.page).collect()
    };
    let every_page: Vec<Option<u32>> = (1..=6).map(Some).collect();
    let header = "Concepto Cantidad Importe";
    let stamp = "Oficina del registro mercantil";
    let keys = ["Cemento", "Ladrillo", "Madera", "Pintura", "Tubería", "Cable"];

    // control: the default mode leaves everything, and the stamp is what stops the table, so the
    // rows stay as text and every page reports a table candidate
    let (margins, margins_warnings) = notes_convert(&pages, RepeatedText::Margins);
    assert!(!margins.contains("| :---"), "{margins}");
    assert_eq!(candidates(&margins_warnings), every_page);
    assert_eq!((margins.matches(header).count(), margins.matches(stamp).count()), (6, 6), "{margins}");
    for key in keys {
        assert!(margins.contains(&format!("{header} {key} ")), "Margins: {key}\n{margins}");
    }

    // keeping the first appearance must not do worse: the header and the stamp stay on every page,
    // before that page's data, and the result is the same as with `Margins`
    let (first_only, first_only_warnings) = notes_convert(&pages, RepeatedText::FirstOnly);
    assert_eq!(first_only.matches(header).count(), 6, "the header is not on every page\n{first_only}");
    for key in keys {
        assert!(first_only.contains(&format!("{header} {key} ")), "FirstOnly: {key}\n{first_only}");
    }
    assert_eq!(first_only.matches(stamp).count(), 6, "{first_only}");
    assert!(!first_only.contains("| :---"), "{first_only}");
    assert_eq!(candidates(&first_only_warnings), every_page);
    assert!(first_only_warnings.iter().all(|w| w.code != "repeatedTextRemoved"), "{first_only_warnings:?}");
    assert_eq!(first_only, margins);
}

#[test]
fn the_header_of_a_table_stays_when_a_dense_stamp_shortens_the_line_pitch() {
    use crate::pdf_reader::repeated::RepeatedText;
    use crate::pdf_reader::tables;

    // four short lines 8 pt apart, almost as big as the body, are most of the gaps between lines
    // when they are on every page: the pitch shrinks and the rows of a table with wide spaces no
    // longer look joined. With the stamp on page 1 only, the pitch is that of the paragraphs.
    let template = r#"
#set page(paper: "a4", margin: (x: 50pt, y: 110pt))
#set text(size: 9pt, lang: "es")
#set block(spacing: 0pt)
#let notas = (
  "El comedor del colegio cambió el menú de los viernes: ahora hay lentejas con verduras y fruta de temporada.",
  "La cooperativa de aceite abrió el molino tres semanas antes porque la aceituna maduró pronto este año.",
  "El club de ajedrez organiza torneos para niños en la sala pequeña del centro cultural cada primer domingo.",
  "La panadería de la esquina cerrará por vacaciones la segunda quincena, pero seguirá el reparto a domicilio.",
  "El coro de la parroquia busca voces graves y prepara un concierto para las fiestas del barrio de abajo.",
  "La clínica veterinaria ofrece una jornada de vacunación gratuita para los perros y gatos de las vecinas.",
)
#let filas = (
  ("Norte", "120", "4.300", "Sur", "95", "3.100", "Este", "80", "2.750"),
  ("Centro", "210", "7.800", "Puerto", "60", "2.020", "Oeste", "75", "2.900"),
  ("Alameda", "130", "4.650", "Ribera", "55", "1.980", "Cuesta", "90", "3.240"),
  ("Molino", "70", "2.510", "Fuente", "145", "5.230", "Cerro", "110", "3.960"),
  ("Vega", "85", "3.070", "Colina", "160", "5.800", "Pinar", "65", "2.340"),
  ("Huerta", "100", "3.600", "Ladera", "50", "1.800", "Prado", "125", "4.480"),
)
#for (i, nota) in notas.enumerate() {
  place(top + left, block(width: 150pt, nota))
  place(top + left, dy: 90pt, table(columns: (110pt, 110pt, 110pt), stroke: none, inset: (x: 0pt, y: 7pt),
    [Barrio], [Familias], [Gasto], ..filas.at(i)))
  if STAMP_ON_EVERY_PAGE or i == 0 {
    place(top + left, dy: 330pt, text(size: 8.8pt)[Sociedad Cultural Tres Valles])
    place(top + left, dy: 338pt, text(size: 8.8pt)[Registro de asociaciones de Soria])
    place(top + left, dy: 346pt, text(size: 8.8pt)[Copia sin valor legal])
    place(top + left, dy: 354pt, text(size: 8.8pt)[Documento de uso interno])
  }
  pagebreak(weak: true)
}
"#;
    let Some(location) = test_support::pdfium() else { return };
    let read_with = |on_every_page: bool| {
        let source = template.replace("STAMP_ON_EVERY_PAGE", &on_every_page.to_string());
        let pdf = compile_typst(&source, Default::default()).expect("source compiles");
        lines_of(&location, PdfSource::Bytes(&pdf))
    };
    let pages = read_with(true);
    assert_eq!(pages.len(), 6);
    assert_portrait_and_outside_the_margins(&pages);

    let stamp = ["Sociedad Cultural", "Registro de asociaciones", "Copia sin valor", "Documento de uso"];
    for page in &pages {
        // setup: the stamp is 4 lines of one cell, 8 pt apart, with a size next to the body's
        let note = &page.lines[0];
        let lines: Vec<&Line> = stamp.iter().map(|start| &page.lines[position_of(page, start)]).collect();
        for pair in lines.windows(2) {
            assert!(((pair[0].baseline - pair[1].baseline) - 8.0).abs() < 0.5, "page {}", page.number);
        }
        for l in &lines {
            let ok = tables::cells(l).len() == 1 && (l.size - note.size).abs() < 0.5;
            assert!(ok, "page {}: {} cells, size {} and {}", page.number, tables::cells(l).len(), l.size, note.size);
        }

        // setup: the table rows are too far apart to count in the pitch (more than 2.2 body
        // sizes), but they are joined for the usual pitch of the paragraph, not for the stamp's;
        // and the stamp is far from the table
        let at = position_of(page, "Barrio");
        let rows = &page.lines[at..at + 4];
        assert!(rows.iter().all(|l| tables::cells(l).len() == 3), "page {}", page.number);
        let line_gap = note.baseline - page.lines[1].baseline;
        for pair in rows.windows(2) {
            let step = pair[0].baseline - pair[1].baseline;
            assert!(step > 2.2 * note.size && step < 2.2 * line_gap, "page {}: step {step}, gap {line_gap}", page.number);
            assert!(step > 2.2 * 8.0, "page {}: step {step} is joined even for the dense stamp", page.number);
        }
        assert!(rows[3].baseline - lines[0].baseline > 40.0, "page {}: the stamp is next to the table", page.number);
    }

    let header = "| Barrio | Familias | Gasto |";
    let keys = ["Norte", "Centro", "Alameda", "Molino", "Vega", "Huerta"];

    // control: with the stamp on page 1 only, the pitch is the paragraphs' one, which is what the
    // final reading has once the copies are gone: every page then has its table with the real header
    let control = notes_markdown(&read_with(false), RepeatedText::Margins);
    assert_a_table_with_the_header_for_each(&control, header, &keys);

    for (mode, stamp_times) in [(RepeatedText::Margins, 6), (RepeatedText::FirstOnly, 1)] {
        let text = notes_markdown(&pages, mode);
        for key in keys {
            assert_eq!(text.matches(key).count(), 1, "{mode:?}: {key}\n{text}");
        }
        for line in stamp {
            assert_eq!(text.matches(line).count(), stamp_times, "{mode:?}: {line}\n{text}");
        }
        if mode == RepeatedText::FirstOnly {
            assert_a_table_with_the_header_for_each(&text, header, &keys);
        }
    }
}

#[test]
fn the_header_of_a_table_in_the_top_margin_stays_when_only_the_first_appearance_is_kept() {
    use crate::pdf_reader::repeated::RepeatedText;
    use crate::pdf_reader::tables;

    // the table starts at the very top of every page, so its header is inside the top 12 %
    let source = r#"
#set page(paper: "a4", margin: (x: 50pt, top: 30pt, bottom: 50pt), footer: align(center)[Curso de cocina regional])
#set text(size: 11pt, lang: "es")
#set block(spacing: 0pt)
#let notas = (
  "El menú del lunes lleva una sopa de ajo y un guiso de patatas con costillas.",
  "El martes se prepara el bacalao con tomate que pidieron los alumnos de la tarde.",
  "El miércoles toca repostería: bizcochos de naranja y galletas de mantequilla.",
  "El jueves se aprende a cortar las verduras para un buen sofrito.",
  "El viernes los alumnos cocinan juntos una paella para toda la escuela.",
  "El sábado hay una cata de quesos de la sierra con pan recién hecho.",
)
#let filas = (
  ("Lentejas", "12", "3,40", "Garbanzos", "8", "2,90", "Judías", "6", "3,10", "Arroz", "20", "1,80"),
  ("Bacalao", "5", "9,50", "Merluza", "7", "8,20", "Gambas", "4", "12,00", "Calamares", "6", "7,60"),
  ("Harina", "15", "0,90", "Azúcar", "10", "1,10", "Mantequilla", "9", "2,70", "Naranjas", "30", "1,40"),
  ("Cebollas", "25", "1,20", "Pimientos", "14", "2,30", "Zanahorias", "18", "1,00", "Ajos", "11", "3,60"),
  ("Pimentón", "3", "4,20", "Azafrán", "1", "15,00", "Caldo", "13", "1,60", "Pollo", "9", "5,80"),
  ("Manchego", "6", "11,30", "Cabrales", "3", "14,50", "Tetilla", "5", "9,90", "Pan", "22", "1,10"),
)
#for (i, nota) in notas.enumerate() {
  place(top + left, table(columns: (110pt, 110pt, 110pt), stroke: none, inset: (x: 0pt, y: 3pt),
    [Producto], [Unidades], [Precio], ..filas.at(i)))
  place(top + left, dy: 300pt, block(width: 300pt, nota))
  pagebreak(weak: true)
}
"#;
    let Some(pages) = compile_and_read(source) else { return };
    assert_eq!(pages.len(), 6);

    // setup: the header is in the top band, the rows below make one table with it, and the
    // footer is a single cell in the bottom band, far from the table
    for page in &pages {
        assert!(page.width < page.height, "page {} is not portrait", page.number);
        let at = position_of(page, "Producto");
        let rows = &page.lines[at..at + 5];
        assert!(rows.iter().all(|l| tables::cells(l).len() >= 2), "page {}", page.number);
        let header_fraction = (rows[0].baseline - page.bottom) / page.height;
        assert!(header_fraction > 0.88, "page {}: the header is at {header_fraction}", page.number);
        for pair in rows.windows(2) {
            let step = pair[0].baseline - pair[1].baseline;
            assert!(step > 0.0 && step < 2.0 * rows[0].size, "page {}: step {step}", page.number);
        }
        let footer = &page.lines[position_of(page, "Curso de cocina")];
        assert_eq!(tables::cells(footer).len(), 1, "page {}", page.number);
        assert!((footer.baseline - page.bottom) / page.height < 0.12, "page {}: footer not in the bottom band", page.number);
        assert!(rows[4].baseline - footer.baseline > 300.0, "page {}: the footer is close to the table", page.number);
    }

    let header = "| Producto | Unidades | Precio |";
    let keys = ["Lentejas", "Bacalao", "Harina", "Cebollas", "Pimentón", "Manchego"];
    let data = ["Garbanzos", "Merluza", "Azúcar", "Pimientos", "Azafrán", "Cabrales"];
    // `Margins` takes the header and the footer off every page: this is the default behaviour
    // and it does not change; only the data stays
    let margins = notes_markdown(&pages, RepeatedText::Margins);
    assert_eq!(margins.matches("Unidades").count(), 0, "{margins}");
    assert_eq!(margins.matches("Curso de cocina").count(), 0, "{margins}");
    for key in keys.iter().chain(&data) {
        assert_eq!(margins.matches(key).count(), 1, "Margins: {key}\n{margins}");
    }

    let first_only = notes_markdown(&pages, RepeatedText::FirstOnly);
    assert_eq!(first_only.matches("Curso de cocina").count(), 1, "{first_only}");
    for key in keys.iter().chain(&data) {
        assert_eq!(first_only.matches(key).count(), 1, "FirstOnly: {key}\n{first_only}");
    }
    assert_a_table_with_the_header_for_each(&first_only, header, &keys);
}

#[test]
fn two_columns_come_out_left_column_first() {
    let Some(pages) = read("twocol.pdf") else { return };
    assert!(pages.len() >= 2, "the text fills more than one page");
    assert_eq!(pages[0].lines[0].text, "Un artículo de ejemplo en dos columnas");

    for (index, page) in pages.iter().enumerate() {
        let body: Vec<_> = page.lines.iter().filter(|l| (l.size - 10.0).abs() < 0.06).collect();
        let middle = page.width / 2.0;
        let first_right = body.iter().position(|l| l.left > middle);
        let last_left = body.iter().rposition(|l| l.left < middle);
        if index + 1 < pages.len() {
            // a page that is not the last one is full: both columns must be there
            assert!(first_right.is_some() && last_left.is_some(), "page {} lacks a column", page.number);
        }
        if let (Some(right), Some(left)) = (first_right, last_left) {
            assert!(left < right, "page {}: a left-column line comes after a right-column one", page.number);
        }
    }
}

#[test]
fn table_cells_on_one_baseline_become_one_spaced_line() {
    let Some(pages) = read("table.pdf") else { return };
    let page = &pages[0];
    let texts = texts(page);
    assert!(texts.contains(&"Muestra Ensayo 1 Ensayo 2 Ensayo 3"), "{texts:?}");
    assert!(texts.contains(&"Alfa 0,69 0,51 0,53"), "{texts:?}");
    assert!(texts.contains(&"Delta 7,01 6,98 7,03"), "{texts:?}");
    // the table is indented relative to the paragraphs: it is centered
    let row = page.lines.iter().find(|l| l.text.starts_with("Alfa")).unwrap();
    let paragraph = page.lines.iter().find(|l| l.text.starts_with("La siguiente")).unwrap();
    assert!(row.left > paragraph.left);
}

#[test]
fn slides_convert_to_the_golden_markdown() {
    use crate::markdown_writer::to_markdown;
    use crate::pdf_reader::slides::{SlideOptions, slides_to_document};

    let Some(pages) = read("slides.pdf") else { return };
    let (document, warnings) = slides_to_document(&pages, SlideOptions::default());
    assert!(warnings.is_empty(), "{warnings:?}");
    let actual = to_markdown(&document, "slides_images").text;

    // To accept an intended change: UPDATE_GOLDEN=1 cargo test -p outmark-engines slides_convert
    let golden = fixtures_dir().join("slides.expected.md");
    if std::env::var("UPDATE_GOLDEN").is_ok_and(|v| !v.is_empty() && v != "0") {
        std::fs::write(&golden, &actual).unwrap();
    }
    let expected = std::fs::read_to_string(&golden).expect("golden missing: run with UPDATE_GOLDEN=1");
    assert_eq!(expected.replace("\r\n", "\n"), actual);
}

/// Compares `actual` with `fixtures/pdf/<name>`; `UPDATE_GOLDEN=1` rewrites the golden.
#[track_caller]
fn assert_golden(name: &str, actual: &str) {
    let golden = fixtures_dir().join(name);
    if std::env::var("UPDATE_GOLDEN").is_ok_and(|v| !v.is_empty() && v != "0") {
        std::fs::write(&golden, actual).unwrap();
    }
    let expected = std::fs::read_to_string(&golden).expect("golden missing: run with UPDATE_GOLDEN=1");
    assert_eq!(expected.replace("\r\n", "\n"), actual);
}

#[test]
fn notes_convert_to_the_golden_markdown() {
    use crate::markdown_writer::to_markdown;
    use crate::pdf_reader::notes::{NoteOptions, notes_to_document};
    use outmark_core::BlockKind;

    let Some(pages) = read("notes.pdf") else { return };
    let (document, warnings) = notes_to_document(&pages, NoteOptions::default());
    assert!(warnings.is_empty(), "{warnings:?}");

    // the running header and the page numbers are gone, and the structure is found
    let levels: Vec<u8> = document
        .blocks
        .iter()
        .filter_map(|b| match &b.kind {
            BlockKind::Heading { level, .. } => Some(*level),
            _ => None,
        })
        .collect();
    assert!(levels.contains(&1) && levels.contains(&2) && levels.contains(&3), "{levels:?}");
    assert!(document.blocks.iter().any(|b| matches!(b.kind, BlockKind::List { .. })));
    assert!(document.blocks.iter().any(|b| matches!(b.kind, BlockKind::CodeBlock { .. })));

    assert_golden("notes.expected.md", &to_markdown(&document, "notes_images").text);
}

#[test]
fn two_columns_are_read_one_after_the_other() {
    use crate::markdown_writer::to_markdown;
    use crate::pdf_reader::notes::{NoteOptions, notes_to_document};

    let Some(pages) = read("twocol.pdf") else { return };
    let (document, _) = notes_to_document(&pages, NoteOptions::default());
    let text = to_markdown(&document, "twocol_images").text;

    // every paragraph of the source is the same sentence: if lines of both columns were
    // mixed, a paragraph would not start with it
    let starts = "Este texto de prueba ocupa dos columnas";
    let paragraphs: Vec<&str> = text.split("\n\n").map(str::trim).filter(|p| !p.is_empty() && !p.starts_with('#')).collect();
    let odd: Vec<&&str> = paragraphs.iter().filter(|p| !p.starts_with(starts)).collect();
    assert!(odd.is_empty(), "{odd:?}");
    assert_golden("twocol.expected.md", &text);
}

#[test]
fn a_table_is_read_as_a_markdown_table() {
    use crate::markdown_writer::to_markdown;
    use crate::pdf_reader::notes::{NoteOptions, notes_to_document};

    let Some(pages) = read("table.pdf") else { return };
    // the header row and the numeric columns are found, and nothing needs a warning
    let (document, warnings) = notes_to_document(&pages, NoteOptions::default());
    assert!(warnings.is_empty(), "{warnings:?}");
    let text = to_markdown(&document, "table_images").text;
    for cell in ["Muestra", "Ensayo 3", "Gamma", "7,01"] {
        assert!(text.contains(cell), "{cell} missing: {text}");
    }
    assert_golden("table.expected.md", &text);
}

#[test]
fn a_header_of_several_lines_is_joined_and_reported() {
    use crate::markdown_writer::to_markdown;
    use crate::pdf_reader::notes::{NoteOptions, notes_to_document};

    let Some(pages) = read("multiline-header.pdf") else { return };
    // the header cells are read column by column: they would be loose paragraphs otherwise
    let lines: Vec<&str> = pages[0].lines.iter().map(|l| l.text.as_str()).collect();
    let factor = lines.iter().position(|l| l.starts_with("Factor")).expect("a header line");
    assert_eq!(lines[factor - 1], "previstas", "{lines:?}");

    let (document, warnings) = notes_to_document(&pages, NoteOptions::default());
    let codes: Vec<(&str, Option<u32>)> = warnings.iter().map(|w| (w.code.as_str(), w.page)).collect();
    assert_eq!(codes, [("tableHeaderJoined", Some(1))]);
    let text = to_markdown(&document, "multiline_header_images").text;
    assert!(text.contains("| Puesto | Horas previstas | Factor | Horas base previstas totales |"), "{text}");
    assert!(text.contains("| COORDINACIÓN DEL EQUIPO | 120,00 | 1,50 | 180,00 |"), "{text}");
    assert_golden("multiline-header.expected.md", &text);
}

#[test]
fn numbered_clauses_with_an_indented_first_line_stay_whole() {
    use crate::markdown_writer::to_markdown;
    use crate::pdf_reader::notes::{NoteOptions, notes_to_document};

    let Some(pages) = read("clauses.pdf") else { return };
    let (document, _) = notes_to_document(&pages, NoteOptions::default());
    let text = to_markdown(&document, "clauses_images").text;

    // each clause is one list item: its wrapped lines are not cut off as paragraphs
    assert!(text.contains("1. El número total de créditos establecido en los planes de estudios"), "{text}");
    assert!(text.contains("2. El número de créditos de cada titulación será distribuido"), "{text}");
    assert!(!text.contains("\n\nplanes de estudios"), "{text}");
    // the ordinal letter and what follows it stay in the sentence
    assert!(text.contains("149.1.30.a de la Constitución española"), "{text}");
    assert_golden("clauses.expected.md", &text);
}

#[test]
fn a_photo_is_extracted_and_the_repeated_logo_is_dropped() {
    use super::images::{extract_media, filter_images};

    let Some(location) = test_support::pdfium() else { return };
    let path = fixtures_dir().join("images.pdf");
    let mut media = extract_media(&location, PdfSource::Path(&path), 1, 0, &|_, _| true).unwrap();
    assert!(media.pages.len() >= 3, "{} pages", media.pages.len());
    assert_eq!(media.failed, 0);
    // before the filter: the logo is on every page, the photo only on the first
    assert!(media.pages.iter().all(|p| !p.images.is_empty()));

    let dropped = filter_images(&mut media.pages);
    assert_eq!(dropped, media.pages.len(), "one logo per page");
    let kept: Vec<_> = media.pages.iter().flat_map(|p| &p.images).collect();
    assert_eq!(kept.len(), 1);
    // the PNG decodes to the size of the source picture
    let decoded = image::load_from_memory(&kept[0].png).expect("a valid PNG");
    // PDFium may round the height by a pixel
    assert_eq!(decoded.width(), 400);
    assert!(decoded.height().abs_diff(300) <= 1, "height {}", decoded.height());
}

#[test]
fn a_diagram_drawn_with_shapes_is_counted_and_rendered() {
    use super::images::{GRAPHIC_PAGE_SHAPES, RENDER_WIDTH_PX, extract_media, render_pages};

    let Some(location) = test_support::pdfium() else { return };
    let path = fixtures_dir().join("diagram.pdf");
    let media = extract_media(&location, PdfSource::Path(&path), 1, 0, &|_, _| true).unwrap();
    assert!(media.pages[0].images.is_empty());
    assert!(media.pages[0].graphics >= GRAPHIC_PAGE_SHAPES, "{} shapes", media.pages[0].graphics);

    let renders = render_pages(&location, PdfSource::Path(&path), &[1], RENDER_WIDTH_PX).unwrap();
    let decoded = image::load_from_memory(&renders[0].1).expect("a valid PNG");
    assert_eq!(decoded.width(), RENDER_WIDTH_PX);
}

#[test]
fn a_table_of_contents_is_read_as_a_nested_list() {
    use crate::markdown_writer::to_markdown;
    use crate::pdf_reader::notes::{NoteOptions, notes_to_document};

    let Some(pages) = read("toc.pdf") else { return };
    let (document, warnings) = notes_to_document(&pages, NoteOptions::default());
    assert!(warnings.is_empty(), "{warnings:?}");
    let text = to_markdown(&document, "toc_images").text;
    // nested by section number, with the page kept and the wrapped title in one entry
    assert!(text.contains("- 3 Tareas 4\n  - 3.1 Preparación del huerto 4\n"), "{text}");
    assert!(text.contains("en el jardín comunitario 6"), "{text}");
    assert!(text.contains("# 1 Objeto del documento\n"), "{text}");
    assert_golden("toc.expected.md", &text);
}

#[test]
fn bold_and_italic_are_kept_in_paragraphs_and_list_items() {
    use crate::markdown_writer::to_markdown;
    use crate::pdf_reader::notes::{NoteOptions, notes_to_document};

    let Some(pages) = read("emphasis.pdf") else { return };
    let (document, warnings) = notes_to_document(&pages, NoteOptions::default());
    assert!(warnings.is_empty(), "{warnings:?}");
    let text = to_markdown(&document, "emphasis_images").text;
    // the heading is already bold: it is not marked again
    assert!(text.starts_with("# Normas del taller\n"), "{text}");
    assert!(text.contains("leer **todas las normas** con calma"), "{text}");
    assert!(text.contains("se usan *siempre* con gafas"), "{text}");
    assert!(text.contains("***solo para adultos***"), "{text}");
    assert!(text.contains("- **Nota:** el taller cierra"), "{text}");
    assert!(text.contains("la caja *de madera*, no"), "{text}");
    assert!(text.contains("**Este párrafo entero va en negrita.**"), "{text}");
    assert_golden("emphasis.expected.md", &text);
}

#[test]
fn bold_and_italic_are_kept_in_slide_bullets() {
    use crate::markdown_writer::to_markdown;
    use crate::pdf_reader::slides::{SlideOptions, slides_to_document};

    let Some(pages) = read("emphasis.pdf") else { return };
    let (document, _) = slides_to_document(&pages, SlideOptions::default());
    let text = to_markdown(&document, "emphasis_images").text;
    assert!(text.contains("- **Nota:** el taller cierra"), "{text}");
    assert!(text.contains("leer **todas las normas** con calma"), "{text}");
}

#[test]
fn formulas_keep_their_letters() {
    use crate::markdown_writer::to_markdown;
    use crate::pdf_reader::notes::{NoteOptions, notes_to_document};

    let Some(pages) = read("math.pdf") else { return };
    let (document, _) = notes_to_document(&pages, NoteOptions::default());
    let text = to_markdown(&document, "math_images").text;
    // math letters beyond U+FFFF used to vanish (`= ⋅ ℎ`); they come out as plain letters
    assert!(text.contains("A = b ⋅ h"), "{text}");
    assert!(text.contains("L = 2πr"), "{text}");
    // the double-struck R keeps its meaning
    assert!(text.contains('ℝ'), "{text}");
    // a short page: its pitch comes from the one wrapped paragraph, so the paragraphs and the
    // display formula stay apart
    assert!(text.contains("L = 2πr.\n\nPara todo número"), "{text}");
    assert!(text.contains("\n\nE = mc\n\nUn párrafo normal"), "{text}");
    assert_golden("math.expected.md", &text);
}
