//! Word writer: [`Document`] -> the bytes of a `.docx`, to be edited in Word, Google Docs or
//! LibreOffice.
//!
//! A `.docx` is a zip with XML parts (WordprocessingML). Headings, lists and quotes use Word's own
//! styles and numbering, so the navigation pane, the automatic table of contents and "restart
//! numbering" work on the result. The order of the elements inside `w:pPr`, `w:rPr` and `w:tblPr`
//! is fixed by the format: Word calls a file with another order corrupt.

use std::io::{Cursor, Write};

use outmark_core::{Asset, AssetId, Block, BlockKind, ConversionError, Document, Inline, ListItem, TableAlign};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

/// A4 with margins of 2.54 cm, in twentieths of a point (twips).
const PAGE_WIDTH: u32 = 11906;
const PAGE_HEIGHT: u32 = 16838;
const MARGIN: u32 = 1440;
const TEXT_WIDTH: u32 = PAGE_WIDTH - 2 * MARGIN;
/// An image is never taller than this, in points, so that it always fits on one page.
const MAX_IMAGE_HEIGHT_PT: f32 = 660.0;
/// Without a known size, an image is shown at 96 pixels per inch.
const PT_PER_PIXEL: f32 = 0.75;
const EMU_PER_PT: f32 = 12700.0;

/// Indent of each list level, and of a quote, in twips.
const INDENT: u32 = 360;
/// Word has nine list levels; deeper items stay on the last one.
const MAX_LIST_LEVEL: u32 = 8;
const BULLETS: [&str; 3] = ["•", "◦", "▪"];
/// `w:abstractNumId` of the two kinds of list, and the `w:numId` every bullet list shares.
const BULLET_LIST: u32 = 0;
const NUMBERED_LIST: u32 = 1;
const BULLET_NUM: u32 = 1;

/// Word opens no table with more columns.
const MAX_TABLE_COLUMNS: usize = 63;

/// Heading sizes, H1 to H6, in half points (the text is 22).
const HEADING_SIZES: [u32; 6] = [40, 32, 28, 24, 23, 22];

const XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;
const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const RELS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const CORE: &str = "http://schemas.openxmlformats.org/package/2006/metadata/core-properties";

/// Writes `doc` as a `.docx`.
pub fn to_docx(doc: &Document) -> Result<Vec<u8>, ConversionError> {
    let mut writer = Writer { doc, relations: Vec::new(), images: Vec::new(), numbered: Vec::new(), drawings: 0 };
    let body = writer.blocks(&doc.blocks, Place::default());
    writer.package(&body).map_err(|e| ConversionError::Internal { message: format!("docx: {e}") })
}

/// Where a block goes: inside a list item, a quote, or neither.
#[derive(Debug, Clone, Copy, Default)]
struct Place {
    /// Left indent, in twips.
    indent: u32,
    /// Level of a list that starts here.
    list_level: u32,
    quote: bool,
}

/// The formatting of a run.
#[derive(Debug, Clone, Copy, Default)]
struct Format {
    bold: bool,
    italic: bool,
    strike: bool,
    code: bool,
    link: bool,
    /// The text must stay on one line (headings): a hard line break is written as a space.
    flat: bool,
}

/// An image stored in the package.
struct Media {
    asset: AssetId,
    relation: String,
    width_px: u32,
    height_px: u32,
}

struct Relation {
    kind: &'static str,
    target: String,
    external: bool,
}

struct Writer<'a> {
    doc: &'a Document,
    /// The parts and links the document refers to; `rId<n>` is the n-th one, from 1.
    relations: Vec<Relation>,
    images: Vec<Media>,
    /// Level and first number of each numbered list. Each one has its own `w:num`, so its
    /// numbers do not follow those of the list before.
    numbered: Vec<(u32, u64)>,
    /// Drawings so far: each one needs its own id.
    drawings: u32,
}

/// Whether XML 1.0 can hold `c`. A PDF may give control characters, and one of them alone makes
/// Word reject the whole file.
fn is_xml_char(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\r' | ' '..='\u{FFFD}' | '\u{10000}'..)
}

/// Escapes text for an XML element or attribute.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars().filter(|c| is_xml_char(*c)) {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\n' | '\r' | '\t' => out.push(' '),
            _ => out.push(c),
        }
    }
    out
}

/// The link target, or `None` when it is not a web or mail address: a relative path or an anchor
/// has nowhere to go from a `.docx`, and Word rejects a file with a malformed target.
fn link_target(url: &str) -> Option<String> {
    let url = url.trim();
    let rest = ["https://", "http://", "mailto:"].iter().find_map(|scheme| {
        url.get(..scheme.len()).filter(|start| start.eq_ignore_ascii_case(scheme)).map(|_| &url[scheme.len()..])
    })?;
    if !rest.starts_with(|c: char| c.is_alphanumeric()) {
        return None;
    }
    let mut out = String::with_capacity(url.len());
    for (index, c) in url.char_indices() {
        let allowed = match c {
            '<' | '>' | '"' | '\\' | '^' | '`' | '{' | '|' | '}' => false,
            // a `%` that starts no code is a literal one
            '%' => url.as_bytes()[index + 1..].iter().take_while(|b| b.is_ascii_hexdigit()).take(2).count() == 2,
            _ => c.is_ascii_graphic(),
        };
        if allowed {
            out.push(c);
        } else {
            let mut bytes = [0; 4];
            for byte in c.encode_utf8(&mut bytes).bytes() {
                out.push_str(&format!("%{byte:02X}"));
            }
        }
    }
    Some(out)
}

/// The properties of a run, or nothing for plain text.
fn run_properties(format: Format) -> String {
    let mut out = String::new();
    if format.link {
        out.push_str(r#"<w:rStyle w:val="Hyperlink"/>"#);
    } else if format.code {
        out.push_str(r#"<w:rStyle w:val="CodeChar"/>"#);
    }
    if format.bold {
        out.push_str("<w:b/>");
    }
    if format.italic {
        out.push_str("<w:i/>");
    }
    if format.strike {
        out.push_str("<w:strike/>");
    }
    if out.is_empty() { out } else { format!("<w:rPr>{out}</w:rPr>") }
}

fn text_run(text: &str, format: Format) -> String {
    if text.is_empty() {
        return String::new();
    }
    format!(r#"<w:r>{}<w:t xml:space="preserve">{}</w:t></w:r>"#, run_properties(format), escape(text))
}

/// Code keeps its lines and its tabs.
fn code_runs(code: &str) -> String {
    let lines = code.lines().map(|line| {
        line.split('\t')
            .map(|part| format!(r#"<w:t xml:space="preserve">{}</w:t>"#, escape(part)))
            .collect::<Vec<_>>()
            .join("<w:tab/>")
    });
    format!("<w:r>{}</w:r>", lines.collect::<Vec<_>>().join("<w:br/>"))
}

fn paragraph(properties: &str, runs: &str) -> String {
    let properties = if properties.is_empty() { String::new() } else { format!("<w:pPr>{properties}</w:pPr>") };
    format!("<w:p>{properties}{runs}</w:p>")
}

/// The number of characters of a cell, to share out the width of the table.
fn length(inlines: &[Inline]) -> usize {
    inlines
        .iter()
        .map(|inline| match inline {
            Inline::Text(text) | Inline::Code(text) => text.chars().count(),
            Inline::Emphasis(inner) | Inline::Strong(inner) | Inline::Strikethrough(inner) => length(inner),
            Inline::Link { content, .. } => length(content),
            Inline::LineBreak => 1,
        })
        .sum()
}

fn pixel_size(asset: &Asset) -> Option<(u32, u32)> {
    // the only format the PDF reader gives, and one every program shows
    if asset.mime != "image/png" {
        return None;
    }
    let reader = image::ImageReader::with_format(Cursor::new(&asset.data), image::ImageFormat::Png);
    reader.into_dimensions().ok().filter(|(width, height)| *width > 0 && *height > 0)
}

impl Place {
    /// The properties of a paragraph here: its style (the quote's when it has none) and indent.
    fn properties(&self, style: Option<&str>) -> String {
        let style = style.or(self.quote.then_some("Quote"));
        let style = style.map(|s| format!(r#"<w:pStyle w:val="{s}"/>"#)).unwrap_or_default();
        format!("{style}{}", self.indentation())
    }

    fn indentation(&self) -> String {
        if self.indent == 0 { String::new() } else { format!(r#"<w:ind w:left="{}"/>"#, self.indent) }
    }
}

impl Writer<'_> {
    fn relation(&mut self, kind: &'static str, target: String, external: bool) -> String {
        self.relations.push(Relation { kind, target, external });
        format!("rId{}", self.relations.len())
    }

    fn blocks(&mut self, blocks: &[Block], place: Place) -> String {
        blocks.iter().map(|block| self.block(&block.kind, place)).collect()
    }

    fn block(&mut self, kind: &BlockKind, place: Place) -> String {
        match kind {
            BlockKind::Heading { level, content } => {
                let style = format!("Heading{}", (*level).clamp(1, 6));
                let runs = self.runs(content, Format { flat: true, ..Default::default() });
                paragraph(&place.properties(Some(&style)), &runs)
            }
            BlockKind::Paragraph(content) => {
                let runs = self.runs(content, Format::default());
                paragraph(&place.properties(None), &runs)
            }
            BlockKind::List { ordered, start, items } => self.list(*ordered, *start, items, place),
            BlockKind::CodeBlock { code, .. } => paragraph(&place.properties(Some("Code")), &code_runs(code)),
            BlockKind::Table { aligns, header, rows } => self.table(aligns, header, rows, place),
            BlockKind::Image { asset, alt, width_pt } => self.image(asset, alt, *width_pt, place),
            BlockKind::Quote(blocks) => {
                self.blocks(blocks, Place { indent: place.indent + INDENT, quote: true, ..place })
            }
            BlockKind::ThematicBreak => {
                let line = r#"<w:pBdr><w:bottom w:val="single" w:sz="6" w:space="1" w:color="BFBFBF"/></w:pBdr>"#;
                paragraph(&format!("{line}{}", place.indentation()), "")
            }
            BlockKind::PageBreak => paragraph("", r#"<w:r><w:br w:type="page"/></w:r>"#),
        }
    }

    fn runs(&mut self, inlines: &[Inline], format: Format) -> String {
        inlines.iter().map(|inline| self.run(inline, format)).collect()
    }

    fn run(&mut self, inline: &Inline, format: Format) -> String {
        match inline {
            Inline::Text(text) => text_run(text, format),
            Inline::Code(code) => text_run(code, Format { code: true, ..format }),
            Inline::Strong(inner) => self.runs(inner, Format { bold: true, ..format }),
            Inline::Emphasis(inner) => self.runs(inner, Format { italic: true, ..format }),
            Inline::Strikethrough(inner) => self.runs(inner, Format { strike: true, ..format }),
            // Word has no link inside a link
            Inline::Link { url, content } => match link_target(url).filter(|_| !format.link) {
                Some(target) => {
                    let id = self.relation("hyperlink", target, true);
                    let runs = self.runs(content, Format { link: true, ..format });
                    format!(r#"<w:hyperlink r:id="{id}">{runs}</w:hyperlink>"#)
                }
                None => self.runs(content, format),
            },
            Inline::LineBreak if format.flat => text_run(" ", format),
            Inline::LineBreak => "<w:r><w:br/></w:r>".to_string(),
        }
    }

    fn list(&mut self, ordered: bool, start: Option<u64>, items: &[ListItem], place: Place) -> String {
        let level = place.list_level.min(MAX_LIST_LEVEL);
        let num = if ordered {
            self.numbered.push((level, start.unwrap_or(1).min(i32::MAX as u64)));
            BULLET_NUM + self.numbered.len() as u32
        } else {
            BULLET_NUM
        };
        let inside = Place { indent: place.indent + INDENT, list_level: place.list_level + 1, ..place };
        let mut out = String::new();
        for item in items {
            let task = match item.checked {
                Some(true) => text_run("☑ ", Format::default()),
                Some(false) => text_run("☐ ", Format::default()),
                None => String::new(),
            };
            // the first paragraph has the marker; an item that starts with anything else gets an
            // empty one, and the rest of the item is indented below
            let (first, rest) = match item.blocks.split_first() {
                Some((Block { kind: BlockKind::Paragraph(content), .. }, rest)) => {
                    (self.runs(content, Format::default()), rest)
                }
                _ => (String::new(), item.blocks.as_slice()),
            };
            let style = if place.quote { "Quote" } else { "ListParagraph" };
            let properties = format!(
                r#"<w:pStyle w:val="{style}"/><w:numPr><w:ilvl w:val="{level}"/><w:numId w:val="{num}"/></w:numPr><w:ind w:left="{}" w:hanging="{INDENT}"/>"#,
                inside.indent
            );
            out.push_str(&paragraph(&properties, &format!("{task}{first}")));
            out.push_str(&self.blocks(rest, inside));
        }
        out
    }

    fn table(&mut self, aligns: &[TableAlign], header: &[Vec<Inline>], rows: &[Vec<Vec<Inline>>], place: Place) -> String {
        let columns = rows.iter().map(Vec::len).chain([aligns.len(), header.len()]).max().unwrap_or(0);
        let has_header = header.iter().any(|cell| length(cell) > 0);
        if columns == 0 || (rows.is_empty() && !has_header) {
            return String::new();
        }
        if columns > MAX_TABLE_COLUMNS {
            let lines = has_header.then_some((header, true)).into_iter();
            let lines = lines.chain(rows.iter().map(|row| (row.as_slice(), false)));
            return lines.map(|(cells, bold)| self.row_as_text(cells, bold, place)).collect();
        }
        // each column gets a share of the width by its longest cell; a long text can wrap, so it
        // does not leave the short columns without room
        let share = |i: usize| {
            let cells = rows.iter().map(Vec::as_slice).chain([header]).filter_map(|row| row.get(i));
            cells.map(|cell| length(cell)).max().unwrap_or(0).clamp(6, 40) as u32
        };
        let shares: Vec<u32> = (0..columns).map(share).collect();
        let (width, total) = (TEXT_WIDTH.saturating_sub(place.indent).max(TEXT_WIDTH / 4), shares.iter().sum::<u32>());
        let widths: Vec<u32> = shares.iter().map(|share| width * share / total).collect();

        let mut out = r#"<w:tbl><w:tblPr><w:tblStyle w:val="TableGrid"/><w:tblW w:w="0" w:type="auto"/>"#.to_string();
        if place.indent > 0 {
            out.push_str(&format!(r#"<w:tblInd w:w="{}" w:type="dxa"/>"#, place.indent));
        }
        out.push_str(r#"<w:tblLook w:val="0420"/></w:tblPr><w:tblGrid>"#);
        out.extend(widths.iter().map(|w| format!(r#"<w:gridCol w:w="{w}"/>"#)));
        out.push_str("</w:tblGrid>");
        if has_header {
            out.push_str(&self.row(header, aligns, &widths, true));
        }
        for row in rows {
            out.push_str(&self.row(row, aligns, &widths, false));
        }
        out.push_str("</w:tbl>");
        // two tables in a row would become one, and the text below would touch the border
        out.push_str(&paragraph(r#"<w:spacing w:after="0"/>"#, ""));
        out
    }

    /// A row of a table that Word could not open: a paragraph with a tab between the cells.
    fn row_as_text(&mut self, cells: &[Vec<Inline>], bold: bool, place: Place) -> String {
        let cells: Vec<String> =
            cells.iter().map(|cell| self.runs(cell, Format { bold, ..Default::default() })).collect();
        paragraph(&place.properties(None), &cells.join("<w:r><w:tab/></w:r>"))
    }

    fn row(&mut self, cells: &[Vec<Inline>], aligns: &[TableAlign], widths: &[u32], header: bool) -> String {
        // the header is repeated on every page the table takes
        let mut out = if header { "<w:tr><w:trPr><w:tblHeader/></w:trPr>" } else { "<w:tr>" }.to_string();
        for (i, width) in widths.iter().enumerate() {
            let align = match aligns.get(i) {
                Some(TableAlign::Center) => r#"<w:jc w:val="center"/>"#,
                Some(TableAlign::Right) => r#"<w:jc w:val="right"/>"#,
                _ => "",
            };
            let runs = match cells.get(i) {
                Some(cell) => self.runs(cell, Format { bold: header, ..Default::default() }),
                None => String::new(),
            };
            let content = paragraph(&format!(r#"<w:spacing w:after="0"/>{align}"#), &runs);
            out.push_str(&format!(r#"<w:tc><w:tcPr><w:tcW w:w="{width}" w:type="dxa"/></w:tcPr>{content}</w:tc>"#));
        }
        out.push_str("</w:tr>");
        out
    }

    /// The image at the size it had in the source, made smaller if it does not fit. One that
    /// cannot be shown leaves its alternative text.
    fn image(&mut self, id: &AssetId, alt: &str, width_pt: Option<f32>, place: Place) -> String {
        let Some(index) = self.media(id) else {
            return if alt.is_empty() { String::new() } else { paragraph(&place.properties(None), &text_run(alt, Format::default())) };
        };
        let media = &self.images[index];
        let (width_px, height_px) = (media.width_px as f32, media.height_px as f32);
        let wanted = width_pt.filter(|w| w.is_finite() && *w > 0.0).unwrap_or(width_px * PT_PER_PIXEL);
        let room = TEXT_WIDTH.saturating_sub(place.indent).max(TEXT_WIDTH / 4) as f32 / 20.0;
        let width = wanted.min(room).min(MAX_IMAGE_HEIGHT_PT * width_px / height_px);
        let emu = |points: f32| (points * EMU_PER_PT).round().max(1.0) as u64;
        let (cx, cy) = (emu(width), emu(width * height_px / width_px));
        self.drawings += 1;
        let (id, relation, alt) = (self.drawings, &media.relation, escape(alt));
        let drawing = format!(
            r#"<w:r><w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="{cx}" cy="{cy}"/><wp:docPr id="{id}" name="Image {id}" descr="{alt}"/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:nvPicPr><pic:cNvPr id="{id}" name="Image {id}"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="{relation}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>"#
        );
        paragraph(&place.properties(None), &drawing)
    }

    /// Position in `images` of an asset, added the first time it is used.
    fn media(&mut self, id: &AssetId) -> Option<usize> {
        if let Some(known) = self.images.iter().position(|m| &m.asset == id) {
            return Some(known);
        }
        let (width_px, height_px) = pixel_size(self.doc.asset(id)?)?;
        let relation = self.relation("image", format!("media/image{}.png", self.images.len() + 1), false);
        self.images.push(Media { asset: id.clone(), relation, width_px, height_px });
        Some(self.images.len() - 1)
    }

    fn package(mut self, body: &str) -> Result<Vec<u8>, std::io::Error> {
        for part in ["styles", "numbering", "settings"] {
            self.relation(part, format!("{part}.xml"), false);
        }
        let document = format!(
            r#"{XML}<w:document xmlns:w="{W}" xmlns:r="{R}" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture"><w:body>{body}<w:sectPr><w:pgSz w:w="{PAGE_WIDTH}" w:h="{PAGE_HEIGHT}"/><w:pgMar w:top="{MARGIN}" w:right="{MARGIN}" w:bottom="{MARGIN}" w:left="{MARGIN}" w:header="708" w:footer="708" w:gutter="0"/></w:sectPr></w:body></w:document>"#
        );
        let core = self.core_properties();
        let core_relation = match core {
            Some(_) => format!(r#"<Relationship Id="rId2" Type="{RELS}/metadata/core-properties" Target="docProps/core.xml"/>"#),
            None => String::new(),
        };
        let mut parts = vec![
            ("[Content_Types].xml", content_types(core.is_some())),
            ("_rels/.rels", format!(r#"{XML}<Relationships xmlns="{RELS}"><Relationship Id="rId1" Type="{R}/officeDocument" Target="word/document.xml"/>{core_relation}</Relationships>"#)),
            ("word/document.xml", document),
            ("word/_rels/document.xml.rels", self.relationships()),
            ("word/styles.xml", styles(self.doc.metadata.language.as_deref())),
            ("word/numbering.xml", self.numbering()),
            ("word/settings.xml", settings()),
        ];
        parts.extend(core.map(|xml| ("docProps/core.xml", xml)));

        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        let text = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        for (name, content) in parts {
            zip.start_file(name, text)?;
            zip.write_all(content.as_bytes())?;
        }
        // a PNG is already compressed
        let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        for (i, media) in self.images.iter().enumerate() {
            if let Some(asset) = self.doc.asset(&media.asset) {
                zip.start_file(format!("word/media/image{}.png", i + 1), stored)?;
                zip.write_all(&asset.data)?;
            }
        }
        Ok(zip.finish()?.into_inner())
    }

    /// The title, author and language of the document, or `None` when it has none of them.
    fn core_properties(&self) -> Option<String> {
        let metadata = &self.doc.metadata;
        let fields = [("title", &metadata.title), ("creator", &metadata.author), ("language", &metadata.language)];
        let fields: String = fields
            .into_iter()
            .filter_map(|(tag, value)| Some((tag, value.as_deref().filter(|v| !v.trim().is_empty())?)))
            .map(|(tag, value)| format!("<dc:{tag}>{}</dc:{tag}>", escape(value)))
            .collect();
        (!fields.is_empty()).then(|| {
            format!(r#"{XML}<cp:coreProperties xmlns:cp="{CORE}" xmlns:dc="http://purl.org/dc/elements/1.1/">{fields}</cp:coreProperties>"#)
        })
    }

    fn relationships(&self) -> String {
        let list: String = self
            .relations
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let mode = if r.external { r#" TargetMode="External""# } else { "" };
                format!(r#"<Relationship Id="rId{}" Type="{R}/{}" Target="{}"{mode}/>"#, i + 1, r.kind, escape(&r.target))
            })
            .collect();
        format!(r#"{XML}<Relationships xmlns="{RELS}">{list}</Relationships>"#)
    }

    fn numbering(&self) -> String {
        let levels = |format: &str, text: &dyn Fn(u32) -> String| -> String {
            (0..=MAX_LIST_LEVEL)
                .map(|level| {
                    format!(
                        r#"<w:lvl w:ilvl="{level}"><w:start w:val="1"/><w:numFmt w:val="{format}"/><w:lvlText w:val="{}"/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="{}" w:hanging="{INDENT}"/></w:pPr></w:lvl>"#,
                        text(level),
                        INDENT * (level + 1)
                    )
                })
                .collect()
        };
        let bullets = levels("bullet", &|level| BULLETS[level as usize % BULLETS.len()].to_string());
        let numbers = levels("decimal", &|level| format!("%{}.", level + 1));
        let lists: String = self
            .numbered
            .iter()
            .enumerate()
            .map(|(i, (level, start))| {
                format!(
                    r#"<w:num w:numId="{}"><w:abstractNumId w:val="{NUMBERED_LIST}"/><w:lvlOverride w:ilvl="{level}"><w:startOverride w:val="{start}"/></w:lvlOverride></w:num>"#,
                    BULLET_NUM as usize + 1 + i
                )
            })
            .collect();
        format!(
            r#"{XML}<w:numbering xmlns:w="{W}"><w:abstractNum w:abstractNumId="{BULLET_LIST}"><w:multiLevelType w:val="hybridMultilevel"/>{bullets}</w:abstractNum><w:abstractNum w:abstractNumId="{NUMBERED_LIST}"><w:multiLevelType w:val="hybridMultilevel"/>{numbers}</w:abstractNum><w:num w:numId="{BULLET_NUM}"><w:abstractNumId w:val="{BULLET_LIST}"/></w:num>{lists}</w:numbering>"#
        )
    }
}

/// `core`: the package has `docProps/core.xml`.
fn content_types(core: bool) -> String {
    let main = "application/vnd.openxmlformats-officedocument.wordprocessingml";
    let parts: String = [("document", "document.main"), ("styles", "styles"), ("numbering", "numbering"), ("settings", "settings")]
        .iter()
        .map(|(part, kind)| format!(r#"<Override PartName="/word/{part}.xml" ContentType="{main}.{kind}+xml"/>"#))
        .collect();
    let core = if core {
        r#"<Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/>"#
    } else {
        ""
    };
    format!(
        r#"{XML}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/>{parts}{core}</Types>"#
    )
}

/// Without this version, Word opens the file in "compatibility mode", as one from Word 2007.
fn settings() -> String {
    format!(
        r#"{XML}<w:settings xmlns:w="{W}"><w:compat><w:compatSetting w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="15"/></w:compat></w:settings>"#
    )
}

/// The styles. `heading 1`, `Quote`, `List Paragraph`... are the names Word knows: it shows them
/// in the language of the user. `language` is the one Word checks the spelling in.
fn styles(language: Option<&str>) -> String {
    let language = language.map(str::trim).filter(|l| !l.is_empty());
    let language = language.map(|l| format!(r#"<w:lang w:val="{}"/>"#, escape(l))).unwrap_or_default();
    let headings: String = HEADING_SIZES
        .iter()
        .enumerate()
        .map(|(i, size)| {
            let level = i + 1;
            format!(
                r#"<w:style w:type="paragraph" w:styleId="Heading{level}"><w:name w:val="heading {level}"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:keepLines/><w:spacing w:before="240" w:after="80"/><w:outlineLvl w:val="{i}"/></w:pPr><w:rPr><w:b/><w:sz w:val="{size}"/><w:szCs w:val="{size}"/></w:rPr></w:style>"#
            )
        })
        .collect();
    let borders: String = ["top", "left", "bottom", "right", "insideH", "insideV"]
        .iter()
        .map(|side| format!(r#"<w:{side} w:val="single" w:sz="4" w:space="0" w:color="A6A6A6"/>"#))
        .collect();
    let mono = r#"<w:rFonts w:ascii="Consolas" w:hAnsi="Consolas" w:cs="Consolas"/>"#;
    [
        format!(r#"{XML}<w:styles xmlns:w="{W}">"#),
        format!(r#"<w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri" w:eastAsia="Calibri" w:cs="Calibri"/><w:sz w:val="22"/><w:szCs w:val="22"/>{language}</w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="120" w:line="264" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults>"#),
        r#"<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/></w:style>"#.to_string(),
        r#"<w:style w:type="table" w:default="1" w:styleId="TableNormal"><w:name w:val="Normal Table"/><w:tblPr><w:tblInd w:w="0" w:type="dxa"/><w:tblCellMar><w:top w:w="0" w:type="dxa"/><w:left w:w="108" w:type="dxa"/><w:bottom w:w="0" w:type="dxa"/><w:right w:w="108" w:type="dxa"/></w:tblCellMar></w:tblPr></w:style>"#.to_string(),
        headings,
        r#"<w:style w:type="paragraph" w:styleId="ListParagraph"><w:name w:val="List Paragraph"/><w:basedOn w:val="Normal"/><w:qFormat/><w:pPr><w:spacing w:after="60"/></w:pPr></w:style>"#.to_string(),
        r#"<w:style w:type="paragraph" w:styleId="Quote"><w:name w:val="Quote"/><w:basedOn w:val="Normal"/><w:qFormat/><w:pPr><w:pBdr><w:left w:val="single" w:sz="18" w:space="8" w:color="BFBFBF"/></w:pBdr></w:pPr><w:rPr><w:color w:val="595959"/></w:rPr></w:style>"#.to_string(),
        format!(r#"<w:style w:type="paragraph" w:customStyle="1" w:styleId="Code"><w:name w:val="Code"/><w:basedOn w:val="Normal"/><w:qFormat/><w:pPr><w:shd w:val="clear" w:color="auto" w:fill="F2F2F2"/><w:spacing w:line="240" w:lineRule="auto"/></w:pPr><w:rPr>{mono}<w:noProof/><w:sz w:val="19"/><w:szCs w:val="19"/></w:rPr></w:style>"#),
        format!(r#"<w:style w:type="character" w:customStyle="1" w:styleId="CodeChar"><w:name w:val="Code Char"/><w:qFormat/><w:rPr>{mono}<w:noProof/><w:sz w:val="19"/><w:szCs w:val="19"/></w:rPr></w:style>"#),
        r#"<w:style w:type="character" w:styleId="Hyperlink"><w:name w:val="Hyperlink"/><w:rPr><w:color w:val="0563C1"/><w:u w:val="single"/></w:rPr></w:style>"#.to_string(),
        format!(r#"<w:style w:type="table" w:styleId="TableGrid"><w:name w:val="Table Grid"/><w:basedOn w:val="TableNormal"/><w:tblPr><w:tblBorders>{borders}</w:tblBorders></w:tblPr></w:style>"#),
        "</w:styles>".to_string(),
    ]
    .concat()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    fn doc(blocks: Vec<BlockKind>) -> Document {
        Document { blocks: blocks.into_iter().map(Block::new).collect(), ..Default::default() }
    }

    fn text(s: &str) -> Vec<Inline> {
        vec![Inline::Text(s.to_string())]
    }

    fn para(s: &str) -> Block {
        Block::new(BlockKind::Paragraph(text(s)))
    }

    fn list(ordered: bool, start: Option<u64>, items: Vec<Vec<Block>>) -> BlockKind {
        let items = items.into_iter().map(|blocks| ListItem { checked: None, blocks }).collect();
        BlockKind::List { ordered, start, items }
    }

    fn png(width: u32, height: u32) -> Vec<u8> {
        let mut out = Vec::new();
        image::DynamicImage::new_rgb8(width, height).write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
        out
    }

    fn asset(id: &str, mime: &str, data: Vec<u8>) -> Asset {
        Asset { id: AssetId(id.into()), mime: mime.into(), data }
    }

    fn image_block(id: &str, width_pt: Option<f32>) -> BlockKind {
        BlockKind::Image { asset: AssetId(id.into()), alt: "a \"figure\"".into(), width_pt }
    }

    /// The parts of the file, after checking that each XML one closes every tag it opens.
    fn parts(document: &Document) -> std::collections::BTreeMap<String, Vec<u8>> {
        let bytes = to_docx(document).unwrap();
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut out = std::collections::BTreeMap::new();
        for i in 0..zip.len() {
            let mut file = zip.by_index(i).unwrap();
            let name = file.name().unwrap().to_string();
            let mut data = Vec::new();
            file.read_to_end(&mut data).unwrap();
            if !name.ends_with(".png") {
                assert_balanced(&name, std::str::from_utf8(&data).unwrap());
            }
            out.insert(name, data);
        }
        out
    }

    fn assert_balanced(part: &str, xml: &str) {
        let mut open = Vec::new();
        for tag in xml.split('<').skip(1).map(|t| t.split_once('>').expect("a tag without its end").0) {
            let name = tag.trim_start_matches('/').split([' ', '/']).next().unwrap();
            if tag.starts_with('/') {
                assert_eq!(open.pop(), Some(name), "{part}");
            } else if !tag.ends_with('/') && !tag.starts_with('?') {
                open.push(name);
            }
        }
        assert!(open.is_empty(), "{part}: {open:?}");
    }

    fn part(document: &Document, name: &str) -> String {
        String::from_utf8(parts(document).remove(name).unwrap()).unwrap()
    }

    fn body(blocks: Vec<BlockKind>) -> String {
        let xml = part(&doc(blocks), "word/document.xml");
        let start = xml.find("<w:body>").unwrap() + "<w:body>".len();
        xml[start..xml.find("<w:sectPr>").unwrap()].to_string()
    }

    #[test]
    fn the_package_has_every_part_word_needs() {
        let parts = parts(&doc(vec![BlockKind::Paragraph(text("Hola"))]));
        let names: Vec<&str> = parts.keys().map(String::as_str).collect();
        let expected = [
            "[Content_Types].xml",
            "_rels/.rels",
            "word/_rels/document.xml.rels",
            "word/document.xml",
            "word/numbering.xml",
            "word/settings.xml",
            "word/styles.xml",
        ];
        assert_eq!(names, expected);
    }

    #[test]
    fn headings_use_the_styles_of_word() {
        let xml = body(vec![
            BlockKind::Heading { level: 2, content: vec![Inline::Text("Uno".into()), Inline::LineBreak, Inline::Text("dos".into())] },
            BlockKind::Heading { level: 9, content: text("Hondo") },
        ]);
        assert!(xml.contains(r#"<w:pStyle w:val="Heading2"/>"#), "{xml}");
        assert!(xml.contains(r#"<w:pStyle w:val="Heading6"/>"#), "{xml}");
        // one line, so the navigation pane shows it whole
        assert!(!xml.contains("<w:br/>"), "{xml}");
        let styles = part(&doc(vec![]), "word/styles.xml");
        assert!(styles.contains(r#"<w:name w:val="heading 6"/>"#));
    }

    #[test]
    fn nested_formatting_adds_up() {
        let xml = body(vec![BlockKind::Paragraph(vec![Inline::Strong(vec![
            Inline::Text("a ".into()),
            Inline::Emphasis(text("b")),
        ])])]);
        assert_eq!(
            xml,
            r#"<w:p><w:r><w:rPr><w:b/></w:rPr><w:t xml:space="preserve">a </w:t></w:r><w:r><w:rPr><w:b/><w:i/></w:rPr><w:t xml:space="preserve">b</w:t></w:r></w:p>"#
        );
    }

    #[test]
    fn text_is_escaped_and_characters_xml_cannot_hold_are_dropped() {
        let xml = body(vec![BlockKind::Paragraph(text("a<b & \u{2}\"c\"\u{FFFE} ñ 𝐴"))]);
        assert!(xml.contains("a&lt;b &amp; &quot;c&quot; ñ 𝐴</w:t>"), "{xml}");
    }

    #[test]
    fn each_numbered_list_starts_with_its_own_number() {
        let document = doc(vec![
            list(true, Some(3), vec![vec![para("tres")], vec![para("cuatro")]]),
            BlockKind::Paragraph(text("medio")),
            list(true, None, vec![vec![para("uno")]]),
        ]);
        let xml = part(&document, "word/document.xml");
        assert_eq!(xml.matches(r#"<w:numId w:val="2"/>"#).count(), 2);
        assert_eq!(xml.matches(r#"<w:numId w:val="3"/>"#).count(), 1);
        let numbering = part(&document, "word/numbering.xml");
        assert!(numbering.contains(r#"<w:num w:numId="2"><w:abstractNumId w:val="1"/><w:lvlOverride w:ilvl="0"><w:startOverride w:val="3"/>"#), "{numbering}");
        assert!(numbering.contains(r#"<w:num w:numId="3"><w:abstractNumId w:val="1"/><w:lvlOverride w:ilvl="0"><w:startOverride w:val="1"/>"#), "{numbering}");
    }

    #[test]
    fn a_nested_list_goes_one_level_down_and_the_rest_of_an_item_is_indented() {
        let inner = Block::new(list(false, None, vec![vec![para("dentro")]]));
        let xml = body(vec![list(false, None, vec![vec![para("fuera"), inner, para("sigue")]])]);
        assert!(xml.contains(r#"<w:ilvl w:val="1"/><w:numId w:val="1"/></w:numPr><w:ind w:left="720" w:hanging="360"/>"#), "{xml}");
        assert!(xml.contains(r#"<w:p><w:pPr><w:ind w:left="360"/></w:pPr><w:r><w:t xml:space="preserve">sigue"#), "{xml}");
    }

    #[test]
    fn a_list_deeper_than_word_allows_stays_on_the_last_level() {
        let mut block = para("fondo");
        for _ in 0..12 {
            block = Block::new(list(false, None, vec![vec![block]]));
        }
        let xml = body(vec![block.kind]);
        assert!(xml.contains(r#"<w:ilvl w:val="8"/>"#) && !xml.contains(r#"<w:ilvl w:val="9"/>"#), "{xml}");
    }

    #[test]
    fn a_task_list_shows_its_boxes() {
        let item = |checked, s: &str| ListItem { checked: Some(checked), blocks: vec![para(s)] };
        let xml = body(vec![BlockKind::List { ordered: false, start: None, items: vec![item(true, "a"), item(false, "b")] }]);
        assert!(xml.contains("☑ ") && xml.contains("☐ "), "{xml}");
    }

    #[test]
    fn code_keeps_its_lines_spaces_and_tabs() {
        let xml = body(vec![BlockKind::CodeBlock { lang: None, code: "if x:\n    y\tz".into() }]);
        assert!(xml.contains(r#"if x:</w:t><w:br/><w:t xml:space="preserve">    y</w:t><w:tab/>"#), "{xml}");
    }

    #[test]
    fn a_table_has_a_bold_repeated_header_alignment_and_every_cell() {
        let xml = body(vec![BlockKind::Table {
            aligns: vec![TableAlign::Left, TableAlign::Right],
            header: vec![text("Nombre"), text("Nota")],
            // a short row and one with a cell more than the header
            rows: vec![vec![text("Ana")], vec![text("Luis"), text("7"), text("extra")]],
        }]);
        assert_eq!(xml.matches("<w:tr>").count(), 3);
        assert_eq!(xml.matches("<w:tc>").count(), 9);
        assert_eq!(xml.matches("<w:tblHeader/>").count(), 1);
        assert!(xml.contains(r#"<w:b/></w:rPr><w:t xml:space="preserve">Nombre"#), "{xml}");
        assert!(xml.contains(r#"<w:jc w:val="right"/></w:pPr><w:r><w:t xml:space="preserve">7"#), "{xml}");
        assert!(xml.contains("extra"), "{xml}");
        // a table is followed by a paragraph, so two in a row do not become one
        assert!(xml.ends_with("</w:p>"), "{xml}");
    }

    #[test]
    fn a_table_word_could_not_open_is_never_written() {
        let table = |header: Vec<Vec<Inline>>, rows| BlockKind::Table { aligns: vec![], header, rows };
        assert_eq!(body(vec![table(vec![text(""), text("")], vec![])]), "");

        let row = |n: usize| (0..n).map(|i| text(&format!("c{i}"))).collect::<Vec<_>>();
        assert!(body(vec![table(row(63), vec![row(63)])]).contains("<w:tbl>"));
        // one column more: every cell stays, as text
        let xml = body(vec![table(row(64), vec![row(64)])]);
        assert!(!xml.contains("<w:tbl>"), "{xml}");
        assert_eq!((xml.matches("<w:p>").count(), xml.matches("c63</w:t>").count()), (2, 2));
        assert_eq!(xml.matches("<w:tab/>").count(), 2 * 63);
    }

    #[test]
    fn title_author_and_language_reach_the_file() {
        let mut document = doc(vec![]);
        document.metadata.title = Some("R&D".into());
        document.metadata.language = Some("es".into());
        let parts = parts(&document);
        let read = |name: &str| std::str::from_utf8(&parts[name]).unwrap();
        assert!(read("docProps/core.xml").contains("<dc:title>R&amp;D</dc:title><dc:language>es</dc:language>"));
        assert!(!read("docProps/core.xml").contains("dc:creator"));
        assert!(read("_rels/.rels").contains(r#"Target="docProps/core.xml""#));
        assert!(read("[Content_Types].xml").contains(r#"PartName="/docProps/core.xml""#));
        assert!(read("word/styles.xml").contains(r#"<w:lang w:val="es"/>"#));
    }

    /// The names of the direct children of every `element` in `xml`.
    fn children<'a>(xml: &'a str, element: &str) -> Vec<Vec<&'a str>> {
        let (mut found, mut current, mut depth) = (Vec::new(), None::<Vec<&str>>, 0);
        for tag in xml.split('<').skip(1).map(|t| t.split_once('>').unwrap().0) {
            let name = tag.trim_start_matches('/').split([' ', '/']).next().unwrap();
            if tag.starts_with('/') {
                depth -= 1;
                if depth == 0 {
                    found.extend(current.take());
                }
            } else if let Some(list) = &mut current {
                if depth == 1 {
                    list.push(name);
                }
                if !tag.ends_with('/') {
                    depth += 1;
                }
            } else if name == element && !tag.ends_with('/') {
                (current, depth) = (Some(Vec::new()), 1);
            }
        }
        found
    }

    #[test]
    fn properties_are_in_the_order_the_format_fixes() {
        // the part of each sequence of the standard (ISO 29500, wml.xsd) that the writer uses
        let orders = [
            ("w:pPr", "pStyle keepNext keepLines numPr pBdr shd spacing ind jc outlineLvl"),
            ("w:rPr", "rStyle rFonts b i strike noProof color sz szCs u lang"),
            ("w:tblPr", "tblStyle tblW tblInd tblBorders tblCellMar tblLook"),
        ];
        let everything = |bold: Vec<Inline>| {
            let formatted = vec![
                Inline::Strong(vec![Inline::Emphasis(vec![Inline::Strikethrough(vec![Inline::Code("x".into())])])]),
                Inline::Link { url: "https://e.com".into(), content: bold },
            ];
            vec![
                BlockKind::Heading { level: 1, content: formatted.clone() },
                BlockKind::Paragraph(formatted.clone()),
                BlockKind::CodeBlock { lang: None, code: "x".into() },
                BlockKind::Table { aligns: vec![TableAlign::Right], header: vec![formatted.clone()], rows: vec![vec![formatted]] },
                image_block("i", None),
                BlockKind::ThematicBreak,
                BlockKind::PageBreak,
            ]
        };
        let mut blocks = everything(vec![Inline::Strong(text("x"))]);
        let inside = || everything(text("y")).into_iter().map(Block::new).collect::<Vec<_>>();
        blocks.push(BlockKind::Quote(inside()));
        blocks.push(list(true, Some(2), vec![inside(), vec![Block::new(list(false, None, vec![inside()]))]]));
        let mut document = Document { assets: vec![asset("i", "image/png", png(10, 10))], ..doc(blocks) };
        document.metadata.language = Some("es".into());

        let parts = parts(&document);
        for (element, order) in orders {
            let order: Vec<&str> = order.split(' ').collect();
            let mut seen = std::collections::BTreeSet::new();
            for name in ["word/document.xml", "word/styles.xml", "word/numbering.xml"] {
                for list in children(std::str::from_utf8(&parts[name]).unwrap(), element) {
                    let at = |child: &&str| {
                        let child = child.trim_start_matches("w:");
                        order.iter().position(|o| *o == child).unwrap_or_else(|| panic!("{element}: {child} is not in the list"))
                    };
                    assert!(list.iter().map(at).is_sorted_by(|a, b| a < b), "{name} {element}: {list:?}");
                    seen.extend(list.iter().map(at));
                }
            }
            assert_eq!(seen.len(), order.len(), "{element}: the document does not use every property");
        }
    }

    #[test]
    fn an_image_keeps_the_size_it_had_and_never_leaves_the_page() {
        let extent = |blocks: Vec<BlockKind>, data: Vec<u8>| {
            let document = Document { assets: vec![asset("i", "image/png", data)], ..doc(blocks) };
            let xml = part(&document, "word/document.xml");
            let start = xml.find("<wp:extent ").unwrap();
            xml[start..start + xml[start..].find("/>").unwrap()].to_string()
        };
        // 100 pt wide, whatever its resolution
        assert_eq!(extent(vec![image_block("i", Some(100.0))], png(800, 400)), r#"<wp:extent cx="1270000" cy="635000""#);
        // without a size: 96 pixels per inch
        assert_eq!(extent(vec![image_block("i", None)], png(200, 100)), r#"<wp:extent cx="1905000" cy="952500""#);
        // wider than the text (451.3 pt) and taller than the page
        assert_eq!(extent(vec![image_block("i", Some(900.0))], png(200, 100)), r#"<wp:extent cx="5731510" cy="2865755""#);
        assert_eq!(extent(vec![image_block("i", Some(400.0))], png(100, 1000)), r#"<wp:extent cx="838200" cy="8382000""#);
    }

    #[test]
    fn an_image_used_twice_is_stored_once_with_two_drawing_ids() {
        let document = Document {
            assets: vec![asset("i", "image/png", png(10, 10))],
            ..doc(vec![image_block("i", None), image_block("i", None)])
        };
        let parts = parts(&document);
        assert_eq!(parts.keys().filter(|name| name.starts_with("word/media/")).count(), 1);
        assert_eq!(parts["word/media/image1.png"], document.assets[0].data);
        let xml = String::from_utf8(parts["word/document.xml"].clone()).unwrap();
        assert!(xml.contains(r#"<wp:docPr id="1""#) && xml.contains(r#"<wp:docPr id="2""#), "{xml}");
        assert!(xml.contains("a &quot;figure&quot;"), "{xml}");
    }

    #[test]
    fn an_image_that_cannot_be_shown_leaves_its_alternative_text() {
        let document = Document {
            assets: vec![asset("svg", "image/svg+xml", b"<svg/>".to_vec()), asset("bad", "image/png", b"no".to_vec())],
            ..doc(vec![image_block("svg", None), image_block("bad", None), image_block("missing", None)])
        };
        let xml = part(&document, "word/document.xml");
        assert_eq!(xml.matches("a &quot;figure&quot;").count(), 3);
        assert!(!xml.contains("<w:drawing>"), "{xml}");
    }

    #[test]
    fn only_web_and_mail_links_become_links() {
        let link = |url: &str| Inline::Link { url: url.into(), content: text("x") };
        let document = doc(vec![BlockKind::Paragraph(vec![
            link("https://e.com/a b?c=1&d=2"),
            link("otro.md"),
            link("#ancla"),
            link("https://"),
            link("javascript:alert(1)"),
            link("https://e.com/100%/%C3%B1"),
        ])]);
        assert_eq!(part(&document, "word/document.xml").matches("<w:hyperlink ").count(), 2);
        let relations = part(&document, "word/_rels/document.xml.rels");
        assert!(relations.contains(r#"Target="https://e.com/a%20b?c=1&amp;d=2" TargetMode="External""#), "{relations}");
        // only the `%` that starts no code is encoded
        assert!(relations.contains(r#"Target="https://e.com/100%25/%C3%B1""#), "{relations}");
    }

    #[test]
    fn quotes_and_breaks() {
        let xml = body(vec![BlockKind::Quote(vec![para("cita")]), BlockKind::ThematicBreak, BlockKind::PageBreak]);
        assert!(xml.contains(r#"<w:pStyle w:val="Quote"/><w:ind w:left="360"/>"#), "{xml}");
        assert!(xml.contains("<w:pBdr>") && xml.contains(r#"<w:br w:type="page"/>"#), "{xml}");
    }
}
