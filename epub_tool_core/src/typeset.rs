use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Chapter {
    pub title: String,
    pub text: String,
    pub volume: String,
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
}
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct BookEdit {
    pub path: String,
    pub book: Option<Book>,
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
    pub path: String,
    pub role: String,
    pub chapters: String,
    pub anchor: String,
    pub paragraph: u32,
    pub width: u32,
    pub align: String,
    pub every: u32,
}
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct TypesetOptions {
    pub pattern: String,
    pub edits: Vec<BookEdit>,
    pub rules: Vec<StyleRule>,
    pub fonts: Vec<Typeface>,
    pub images: Vec<Artwork>,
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
