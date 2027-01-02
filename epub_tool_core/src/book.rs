//! Shared book data used by import, editing, previews and export.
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
