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
pub struct BookEdit {
    #[serde(default)]
    pub remove_cover: bool,
    pub path: String,
    pub book: Option<Book>,
    #[serde(default)]
    pub images: Vec<Artwork>,
}
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct StyleRule {
    pub pattern: String,
    pub slot: String,
    pub color: String,
    pub size: f64,
    pub bold: bool,
    pub italic: bool,
    pub block: bool,
}
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Typeface {
    pub slot: String,
    pub path: String,
}
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Artwork {
    /// Nonempty for a selection from this book. Path then holds the archive member name.
    pub source_key: String,
    pub path: String,
    pub role: String,
    pub chapters: String,
    pub anchor: String,
    pub paragraph: u32,
    pub width: u32,
    pub align: String,
    pub every: u32,
    #[serde(default)]
    pub placement: String,
}
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct TypesetOptions {
    pub pattern: String,
    pub edits: Vec<BookEdit>,
    pub rules: Vec<StyleRule>,
    pub fonts: Vec<Typeface>,
    pub css: String,
    pub note_icon: String,
    pub note_css: String,
    pub edge: String,
    pub fade: u32,
    pub trim: bool,
    pub header_height: u32,
    pub header_margin: f64,
    pub cover_width: u32,
    pub toc_size: u32,
    pub opacity: u32,
    pub quality: u32,
    pub longest: u32,
    pub colors: u32,
    pub woff2: bool,
    pub target_kb: u32,
    pub toc_page_size: u32,
    pub toc_background_interval: u32,
    pub full_page_after: bool,
    pub inline_before: bool,
    pub header_rotation: u32,
    pub header_top: f64,
    pub header_left: f64,
    pub header_right: f64,
    pub drop_size: f64,
    pub drop_slot: String,
    pub drop_color: String,
    pub initial_raised: bool,
    pub initial_indent: f64,
    pub note_size: f64,
    pub note_slot: String,
    pub note_color: String,
    pub header_width: u32,
    pub toc_background_width: u32,
    pub full_width: u32,
    pub full_height: u32,
    pub inline_width: u32,
    pub crop_full: bool,
    pub crop_header: bool,
}
impl TypesetOptions {
    pub(crate) fn edit_for(&self, input: &std::path::Path) -> Option<&BookEdit> {
        let path = input.to_string_lossy();
        self.edits.iter().find(|edit| edit.path == path)
    }

    pub(crate) fn edited_book(&self, input: &std::path::Path) -> Option<&Book> {
        self.edit_for(input)?.book.as_ref()
    }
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

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ChapterPreviewRequest {
    pub source_path: String,
    pub index: u32,
    pub chapter: Chapter,
    pub language: String,
    pub options: TypesetOptions,
    pub artwork: Vec<Artwork>,
}

#[derive(Debug, PartialEq)]
pub struct ChapterPreview {
    pub language: String,
    pub html: String,
    pub css: String,
    pub assets: Vec<PreviewAsset>,
    pub omitted_assets: u32,
}

#[derive(Debug, PartialEq, Eq)]
pub struct PreviewAsset {
    pub name: String,
    pub data: Vec<u8>,
}
