//! Task contract and dispatch. Domain modules own their implementations.
mod chinese_convert;
pub(crate) mod comic;
mod edit_metadata;
pub(crate) mod epub;
#[cfg(feature = "font")]
pub(crate) mod font;
mod image;
mod rewrite;
mod runner;
pub(crate) mod typeset;
mod util;

use crate::{
    book::{Book, ReadBookRequest},
    EngineConfig, TaskOptions, TaskType,
};
use chinese_convert::ChineseConvertTask;
use edit_metadata::EditMetadataTask;
#[cfg(feature = "font")]
use font::{DecryptFontTask, EncryptFontTask};
use image::ImageTask;
use rewrite::RewriteMode;
pub(crate) use runner::{run, supports};
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub struct TaskUpdate {
    pub message: String,
    pub file_progress: Option<f64>,
}

impl TaskUpdate {
    pub fn message(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            file_progress: None,
        }
    }

    pub fn progress(message: impl Into<String>, file_progress: f64) -> Self {
        Self {
            message: message.into(),
            file_progress: Some(file_progress),
        }
    }
}

pub trait EpubTask: Send + Sync {
    fn task_type(&self) -> TaskType;
    fn supports_options(&self, options: &TaskOptions) -> bool;
    fn supports_input(&self, _input: &Path, _options: &TaskOptions) -> bool {
        true
    }
    fn output_suffix(&self, _options: &TaskOptions) -> Result<String, String> {
        Ok(format!("_{}.epub", self.task_type().as_str()))
    }
    fn process(
        &self,
        input: &Path,
        workspace: &mut epub::EpubWorkspace,
        options: &TaskOptions,
        config: &EngineConfig,
        update: &mut dyn FnMut(TaskUpdate),
    ) -> Result<TaskOutcome, String>;
}

pub enum TaskOutcome {
    Success,
    Skip,
}

/// Route metadata requests directly to the OPF reader, without importing the spine.
pub fn read_book(req: ReadBookRequest) -> Result<Book, String> {
    use epub::metadata;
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

fn task_for(task_type: TaskType) -> Option<&'static dyn EpubTask> {
    match task_type {
        TaskType::ReformatEpub => Some(&RewriteMode::Reformat),
        TaskType::DecryptEpub => Some(&RewriteMode::Decrypt),
        TaskType::EncryptEpub => Some(&RewriteMode::Encrypt),
        #[cfg(feature = "font")]
        TaskType::EncryptFont => Some(&EncryptFontTask),
        #[cfg(feature = "font")]
        TaskType::DecryptFont => Some(&DecryptFontTask),
        #[cfg(not(feature = "font"))]
        TaskType::EncryptFont | TaskType::DecryptFont => None,
        TaskType::ImageCompress => Some(&ImageTask::Compress),
        TaskType::ImageToWebp => Some(&ImageTask::ToWebp),
        TaskType::WebpToImg => Some(&ImageTask::WebpToImage),
        TaskType::CreateComicEpub => Some(&comic::ComicTask),
        TaskType::Typeset => Some(&typeset::TypesetTask),
        TaskType::EditMetadata => Some(&EditMetadataTask),
        TaskType::ChineseConvert => Some(&ChineseConvertTask),
    }
}
