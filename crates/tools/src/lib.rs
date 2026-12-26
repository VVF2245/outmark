//! Use cases: the tools users run, plus the registry that lists them.
//!
//! The registry is filled at compile time (no dynamic plugin loader).

mod config;
mod file_info;
mod md_to_pdf;
mod paths;
mod pdf_document;
mod pdf_to_docx;
mod pdf_to_md;
mod registry;
mod saved_options;
#[cfg(test)]
mod test_util;

pub use config::ToolsConfig;
pub use file_info::file_info;
pub use md_to_pdf::MdToPdf;
pub use pdf_to_docx::PdfToDocx;
pub use pdf_to_md::PdfToMd;
pub use registry::Registry;
pub use saved_options::{default_values, fits, load_saved, normalize_number, values_to_save};
