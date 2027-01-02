//! Internal task interface and dispatch.
use super::{TaskOptions, TaskType};
#[cfg(feature = "font")]
use crate::font::{DecryptFontTask, EncryptFontTask};
use crate::{
    chinese_convert::ChineseConvertTask, comic, edit_metadata::EditMetadataTask, epub,
    image::ImageTask, rewrite::RewriteMode, typeset, EngineConfig,
};
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TaskUpdate {
    pub(crate) message: String,
    pub(crate) file_progress: Option<f64>,
}

impl TaskUpdate {
    pub(crate) fn message(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            file_progress: None,
        }
    }

    pub(crate) fn progress(message: impl Into<String>, file_progress: f64) -> Self {
        Self {
            message: message.into(),
            file_progress: Some(file_progress),
        }
    }
}

pub(crate) trait EpubTask: Send + Sync {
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

pub(crate) enum TaskOutcome {
    Success,
    Skip,
}

pub(super) fn task_for(task_type: TaskType) -> Option<&'static dyn EpubTask> {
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
