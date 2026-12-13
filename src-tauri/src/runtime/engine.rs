use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

use super::RuntimeResources;
use epub_tool_core::{EngineConfig, EngineError, TaskEvent, TaskReporter, TaskResult, TaskSpec};
use serde::Serialize;

pub struct ExecutionRequest {
    pub task: TaskSpec,
    pub log_path: PathBuf,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineStatus {
    pub state: String,
    pub message: String,
    pub last_error: Option<String>,
}

impl Default for EngineStatus {
    fn default() -> Self {
        Self {
            state: "ready".to_string(),
            message: "进程内 Rust 处理引擎已就绪".to_string(),
            last_error: None,
        }
    }
}

pub trait EngineRuntime: Send + Sync {
    fn read_book(
        &self,
        request: epub_tool_core::typeset::ReadBookRequest,
    ) -> Result<epub_tool_core::typeset::Book, String>;
    fn execute(
        &self,
        request: ExecutionRequest,
        emit: &mut dyn FnMut(TaskEvent) -> Result<(), String>,
    ) -> Result<TaskResult, String>;

    fn status(&self) -> Result<EngineStatus, String>;
}

pub fn create(resources: RuntimeResources) -> Arc<dyn EngineRuntime> {
    Arc::new(InProcessRuntime::new(resources))
}

struct InProcessRuntime {
    execution: Mutex<()>,
    status: Mutex<EngineStatus>,
    resources: RuntimeResources,
}

impl InProcessRuntime {
    fn new(resources: RuntimeResources) -> Self {
        Self {
            execution: Mutex::new(()),
            status: Mutex::new(EngineStatus::default()),
            resources,
        }
    }

    fn config(&self, log_path: PathBuf) -> EngineConfig {
        let mut config = EngineConfig::new(log_path);
        if let Some(directory) = &self.resources.opencc_dir {
            config = config.with_opencc_dir(directory.clone());
        }
        if let Some(directory) = &self.resources.ocr_model_dir {
            config = config.with_ocr_model_dir(directory.clone());
        }
        if let Some(directory) = &self.resources.temp_dir {
            config = config.with_temp_dir(directory.clone());
        }
        config
    }

    fn update_status(&self, state: &str, message: &str, last_error: Option<String>) {
        if let Ok(mut status) = self.status.lock() {
            status.state = state.to_string();
            status.message = message.to_string();
            status.last_error = last_error;
        }
    }
}

impl EngineRuntime for InProcessRuntime {
    fn read_book(
        &self,
        request: epub_tool_core::typeset::ReadBookRequest,
    ) -> Result<epub_tool_core::typeset::Book, String> {
        let _execution = self
            .execution
            .lock()
            .map_err(|_| "进程内 Rust 引擎执行锁已损坏".to_string())?;
        epub_tool_core::read_book(request)
    }

    fn execute(
        &self,
        request: ExecutionRequest,
        emit: &mut dyn FnMut(TaskEvent) -> Result<(), String>,
    ) -> Result<TaskResult, String> {
        let _execution = self
            .execution
            .lock()
            .map_err(|_| "进程内 Rust 引擎执行锁已损坏".to_string())?;
        self.update_status("busy", "进程内 Rust 处理引擎正在执行请求", None);
        let config = self.config(request.log_path);
        let reporter = EventReporter { emit };
        let result =
            epub_tool_core::run(request.task, config, reporter).map_err(|error| error.to_string());
        self.update_status(
            "ready",
            "进程内 Rust 处理引擎已就绪",
            result.as_ref().err().cloned(),
        );
        result
    }

    fn status(&self) -> Result<EngineStatus, String> {
        self.status
            .lock()
            .map(|status| status.clone())
            .map_err(|_| "进程内 Rust 引擎状态锁已损坏".to_string())
    }
}

struct EventReporter<'a> {
    emit: &'a mut dyn FnMut(TaskEvent) -> Result<(), String>,
}

impl TaskReporter for EventReporter<'_> {
    fn report(&mut self, event: TaskEvent) -> Result<(), EngineError> {
        (self.emit)(event).map_err(EngineError::from)
    }
}

#[cfg(test)]
mod tests {
    use super::{create, EngineStatus};
    use crate::runtime::RuntimeResources;

    #[test]
    fn default_status_is_ready_in_process() {
        let status = EngineStatus::default();
        assert_eq!(status.state, "ready");
        assert!(status.message.contains("进程内"));
        assert!(status.last_error.is_none());
    }

    #[test]
    fn created_runtime_is_ready_without_starting_a_process() {
        let status = create(RuntimeResources {
            opencc_dir: None,
            ocr_model_dir: None,
            temp_dir: None,
        })
        .status()
        .unwrap();
        assert_eq!(status.state, "ready");
    }
}
