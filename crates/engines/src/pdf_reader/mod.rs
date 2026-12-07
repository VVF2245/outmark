//! PDF reader built on PDFium (dynamic library, loaded at run time).
//!
//! Pipeline (see the design notes, section 5.4): glyphs -> lines -> blocks -> classification.
//! This module holds the first stage: opening a document and extracting positioned glyphs.

pub mod clean;
pub mod glyphs;
pub mod images;
pub mod lines;
pub mod notes;
pub mod pdfium;
pub mod repeated;
pub mod slides;
pub mod style;
pub mod tables;
#[doc(hidden)]
pub mod testing;
mod emphasis;
mod toc;

pub use glyphs::{Glyph, PageGlyphs, extract_pages, extract_pages_with};
pub use lines::{Line, PageLines, group_lines};
pub use pdfium::{PdfSource, PdfiumLocation, page_count, with_document};

#[cfg(test)]
mod fixture_tests;
#[cfg(test)]
mod module_graph_tests;
#[cfg(test)]
pub(crate) mod test_support;
