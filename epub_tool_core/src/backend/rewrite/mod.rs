//! One typed task for the three structural EPUB rewrite modes.

mod engine;
mod manifest;
mod unmanifested;

use crate::{
    backend::{epub::EpubWorkspace, EpubTask, TaskOutcome, TaskUpdate},
    task::{TaskOptions, TaskType},
    EngineConfig,
};
use engine::{rewrite, supports_rewrite, RewriteOutcome};
use std::path::Path;

pub(super) use engine::RewriteMode;

impl EpubTask for RewriteMode {
    fn task_type(&self) -> TaskType {
        match self {
            Self::Reformat => TaskType::ReformatEpub,
            Self::Encrypt => TaskType::EncryptEpub,
            Self::Decrypt => TaskType::DecryptEpub,
        }
    }

    fn supports_options(&self, options: &TaskOptions) -> bool {
        matches!(options, TaskOptions::Empty)
    }

    fn supports_input(&self, input: &Path, _options: &TaskOptions) -> bool {
        EpubWorkspace::load(input, None, |_| {})
            .and_then(|workspace| supports_rewrite(&workspace, *self))
            .is_ok()
    }

    fn process(
        &self,
        _input: &Path,
        workspace: &mut EpubWorkspace,
        _options: &TaskOptions,
        _config: &EngineConfig,
        update: &mut dyn FnMut(TaskUpdate),
    ) -> Result<TaskOutcome, String> {
        match rewrite(workspace, *self, &mut |message| {
            update(TaskUpdate::message(message));
        })? {
            RewriteOutcome::Rewritten => Ok(TaskOutcome::Success),
            RewriteOutcome::Skipped(message) => {
                update(TaskUpdate::message(message));
                Ok(TaskOutcome::Skip)
            }
        }
    }
}
