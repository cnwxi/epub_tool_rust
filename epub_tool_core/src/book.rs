//! Shared book data and routing for metadata and full-book imports.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Chapter {
    pub title: String,
    pub text: String,
    pub volume: String,
    #[serde(default)]
    pub toc_parent: bool,
}
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct MetadataEntry {
    pub key: String,
    pub value: String,
    pub attributes: String,
    pub locked: bool,
    pub removed: bool,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Book {
    pub title: String,
    pub author: String,
    pub description: String,
    pub publisher: String,
    pub isbn: String,
    pub date: String,
    pub tags: String,
    pub chapters: Vec<Chapter>,
    #[serde(default)]
    pub front_matter: String,
    #[serde(default)]
    pub back_matter: String,
    #[serde(default)]
    pub languages: Vec<String>,
    #[serde(default)]
    pub metadata_entries: Vec<MetadataEntry>,
    #[serde(default)]
    pub metadata_xml: String,
    #[serde(default)]
    pub duokan_enabled: bool,
    #[serde(default)]
    pub duokan_book_id: String,
    #[serde(default)]
    pub opf_xml: String,
    #[serde(default)]
    pub original_opf_xml: String,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ReadBookRequest {
    pub path: String,
    pub pattern: String,
    pub book: Option<Book>,
    pub find: String,
    pub replacement: String,
    pub regex: bool,
    pub action: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ComicPage {
    pub path: String,
    /// Empty for loose images, otherwise the exact name in the source ZIP.
    pub member: String,
    pub chapter: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ComicBook {
    pub pages: Vec<ComicPage>,
    pub title: String,
    pub author: String,
    pub language: String,
    pub publisher: String,
    pub description: String,
    pub rtl: bool,
    pub spread: bool,
    pub split_wide: bool,
    /// Zero keeps original bytes when possible. Values 1..=100 request JPEG.
    pub jpeg_quality: u32,
    /// Zero keeps the source width. The limit applies after splitting.
    pub max_width: u32,
}

/// Route metadata requests directly to the OPF reader, without importing the spine.
pub fn read_book(req: ReadBookRequest) -> Result<Book, String> {
    use crate::{epub::metadata, typeset};
    use std::path::Path;
    match req.action.as_str() {
        "metadata" => metadata::read_source(Path::new(&req.path)),
        "parse_opf" => {
            let book = req.book.ok_or("缺少 OPF 编辑内容")?;
            let mut parsed = metadata::parse_opf(book.opf_xml)?;
            parsed.original_opf_xml = book.original_opf_xml;
            Ok(parsed)
        }
        "preview_opf" => {
            let book = req.book.ok_or("缺少 OPF 编辑内容")?;
            metadata::parse_opf(metadata::preview(&book, &book.opf_xml)?)
        }
        _ => typeset::import_book(req),
    }
}
