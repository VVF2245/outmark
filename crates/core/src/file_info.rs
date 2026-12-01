//! What the UI shows about a file before converting it.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Facts about an input file. A field is `None` when it cannot be known (the file is gone,
/// is not a readable PDF...): the UI then simply leaves it out.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FileInfo {
    /// Size in bytes.
    #[ts(type = "number | null")]
    pub size: Option<u64>,
    /// Number of pages, for PDF files only.
    pub pages: Option<u32>,
}
