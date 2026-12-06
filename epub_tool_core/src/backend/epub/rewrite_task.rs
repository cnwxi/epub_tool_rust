//! One typed task for the three structural EPUB rewrite modes.

use super::{
    rewrite_engine::{rewrite, supports_rewrite, RewriteMode, RewriteOutcome},
    workspace::EpubWorkspace,
};
use crate::{
    backend::{EpubTask, TaskOutcome, TaskUpdate},
    task::{TaskOptions, TaskType},
    EngineConfig,
};
use std::path::Path;

pub(crate) struct RewriteTask {
    mode: RewriteMode,
}

impl RewriteTask {
    pub(crate) const fn reformat() -> Self {
        Self {
            mode: RewriteMode::Reformat,
        }
    }

    pub(crate) const fn encrypt() -> Self {
        Self {
            mode: RewriteMode::Encrypt,
        }
    }

    pub(crate) const fn decrypt() -> Self {
        Self {
            mode: RewriteMode::Decrypt,
        }
    }

    fn type_for_mode(&self) -> TaskType {
        match self.mode {
            RewriteMode::Reformat => TaskType::ReformatEpub,
            RewriteMode::Encrypt => TaskType::EncryptEpub,
            RewriteMode::Decrypt => TaskType::DecryptEpub,
        }
    }
}

impl EpubTask for RewriteTask {
    fn task_type(&self) -> TaskType {
        self.type_for_mode()
    }

    fn supports_options(&self, options: &TaskOptions) -> bool {
        matches!(options, TaskOptions::Empty)
    }

    fn supports_input(&self, input: &Path, _options: &TaskOptions) -> bool {
        EpubWorkspace::load(input, None, |_| {})
            .and_then(|workspace| supports_rewrite(&workspace, self.mode))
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
        match rewrite(workspace, self.mode, &mut |message| {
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
