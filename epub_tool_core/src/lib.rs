//! Platform-independent EPUB processing APIs.
//!
//! Callers provide all platform-owned paths through [`EngineConfig`] and
//! receive structured progress through [`TaskReporter`]. The crate deliberately
//! has no dependency on Tauri, Android, protobuf, or UI types.

mod backend;
mod encoding;
pub mod task;
pub mod typeset;
pub use backend::typeset::{list_epub_images, preview_chapter, preview_epub_image, read_book};

/// Result of checking an EPUB cover for preview.
pub enum CoverPreview {
    Missing,
    TooLarge,
    Image(Vec<u8>),
}

/// Reads the cover image bytes referenced by an EPUB package document if it is within the limit.
pub fn read_epub_cover(input: &Path, max_bytes: u64) -> Result<CoverPreview, String> {
    backend::image::read_epub_cover(input, max_bytes)
}

use std::{
    error::Error,
    fmt,
    path::{Path, PathBuf},
};

pub use backend::comic::{comic_pages, comic_preview, ComicBook, ComicPage};
pub use task::{
    ChineseConversionDirection, EditMetadataOptions, FileIssue, FontTaskOptions, ImageTaskOptions,
    OcrCharPolicy, TaskEvent, TaskOptions, TaskResult, TaskSpec, TaskSummary, TaskType,
};

#[cfg(feature = "font")]
pub use backend::font::decrypt_font::OcrModelVerification;

/// Per-request engine configuration supplied by the embedding application.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineConfig {
    log_path: PathBuf,
    opencc_dir: Option<PathBuf>,
    ocr_model_dir: Option<PathBuf>,
    temp_dir: Option<PathBuf>,
}

impl EngineConfig {
    pub fn new(log_path: impl Into<PathBuf>) -> Self {
        Self {
            log_path: log_path.into(),
            opencc_dir: None,
            ocr_model_dir: None,
            temp_dir: None,
        }
    }

    pub fn with_opencc_dir(mut self, directory: impl Into<PathBuf>) -> Self {
        self.opencc_dir = Some(directory.into());
        self
    }

    pub fn with_ocr_model_dir(mut self, directory: impl Into<PathBuf>) -> Self {
        self.ocr_model_dir = Some(directory.into());
        self
    }

    /// Temporary directory for lazily spilled workspace members. Falls back to
    /// the platform temporary directory when unset.
    pub fn with_temp_dir(mut self, directory: impl Into<PathBuf>) -> Self {
        self.temp_dir = Some(directory.into());
        self
    }

    pub fn log_path(&self) -> &Path {
        &self.log_path
    }

    pub fn opencc_dir(&self) -> Option<&Path> {
        self.opencc_dir.as_deref()
    }

    pub fn ocr_model_dir(&self) -> Option<&Path> {
        self.ocr_model_dir.as_deref()
    }

    pub fn temp_dir(&self) -> Option<&Path> {
        self.temp_dir.as_deref()
    }
}

/// Error returned by the platform-independent engine API.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineError {
    message: String,
}

impl EngineError {
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for EngineError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl Error for EngineError {}

impl From<String> for EngineError {
    fn from(message: String) -> Self {
        Self { message }
    }
}

impl From<&str> for EngineError {
    fn from(message: &str) -> Self {
        Self::from(message.to_string())
    }
}

/// Receives typed task events in execution order.
pub trait TaskReporter {
    fn report(&mut self, event: TaskEvent) -> Result<(), EngineError>;

    /// Finalize a generated file before reporting success. Return the displayed
    /// output path, or an error for this file only. Local files are already final.
    fn publish_output(&mut self, path: &Path) -> Result<String, EngineError> {
        Ok(path.to_string_lossy().into_owned())
    }
}

impl<F> TaskReporter for F
where
    F: FnMut(TaskEvent) -> Result<(), EngineError>,
{
    fn report(&mut self, event: TaskEvent) -> Result<(), EngineError> {
        self(event)
    }
}

/// Returns whether the compiled engine supports the task contract.
pub fn supports(spec: &TaskSpec) -> bool {
    backend::supports(spec)
}

/// Runs one typed EPUB task through the shared engine.
pub fn run(
    spec: TaskSpec,
    config: EngineConfig,
    mut reporter: impl TaskReporter,
) -> Result<TaskResult, EngineError> {
    backend::run(&spec, &config, &mut reporter)
}

#[cfg(feature = "font")]
pub fn list_font_targets(input: &Path) -> Result<Vec<String>, EngineError> {
    backend::font::font_targets::list_font_targets(input).map_err(EngineError::from)
}

#[cfg(feature = "font")]
pub fn verify_ocr_model_dir(model_dir: &Path) -> Result<OcrModelVerification, EngineError> {
    backend::font::decrypt_font::verify_ocr_model_dir(model_dir).map_err(EngineError::from)
}
