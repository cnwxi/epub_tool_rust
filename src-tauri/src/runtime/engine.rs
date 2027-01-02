use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

use super::RuntimeResources;
use epub_tool_core::{EngineConfig, EngineError, TaskEvent, TaskReporter, TaskResult, TaskSpec};
use serde::Serialize;

#[cfg(target_os = "android")]
type PublishOutput = Box<dyn Fn(&std::path::Path) -> Result<String, String> + Send>;

pub struct ExecutionRequest {
    pub task: TaskSpec,
    pub log_path: PathBuf,
    #[cfg(target_os = "android")]
    pub publish_output: PublishOutput,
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
    fn list_epub_images(&self, path: PathBuf) -> Result<Vec<(String, String)>, String>;
    fn preview_epub_image(&self, path: PathBuf, key: &str, large: bool) -> Result<Vec<u8>, String>;
    fn comic_pages(&self, path: PathBuf) -> Result<Vec<epub_tool_core::ComicPage>, String>;
    fn comic_preview(&self, page: epub_tool_core::ComicPage) -> Result<Vec<u8>, String>;
    fn read_book(
        &self,
        request: epub_tool_core::typeset::ReadBookRequest,
    ) -> Result<epub_tool_core::typeset::Book, String>;
    fn preview_chapter(
        &self,
        request: epub_tool_core::typeset::ChapterPreviewRequest,
    ) -> Result<epub_tool_core::typeset::ChapterPreview, String>;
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

    fn lock_execution(&self) -> Result<std::sync::MutexGuard<'_, ()>, String> {
        self.execution
            .lock()
            .map_err(|_| "进程内 Rust 引擎执行锁已损坏".to_string())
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
    fn list_epub_images(&self, path: PathBuf) -> Result<Vec<(String, String)>, String> {
        let _execution = self.lock_execution()?;
        epub_tool_core::list_epub_images(&path, self.resources.temp_dir.as_deref())
    }

    fn preview_epub_image(&self, path: PathBuf, key: &str, large: bool) -> Result<Vec<u8>, String> {
        let _execution = self.lock_execution()?;
        epub_tool_core::preview_epub_image(&path, key, large)
    }

    fn comic_pages(&self, path: PathBuf) -> Result<Vec<epub_tool_core::ComicPage>, String> {
        epub_tool_core::comic_pages(&path)
    }
    fn comic_preview(&self, page: epub_tool_core::ComicPage) -> Result<Vec<u8>, String> {
        let _execution = self.lock_execution()?;
        epub_tool_core::comic_preview(&page)
    }
    fn read_book(
        &self,
        request: epub_tool_core::typeset::ReadBookRequest,
    ) -> Result<epub_tool_core::typeset::Book, String> {
        let _execution = self.lock_execution()?;
        epub_tool_core::read_book(request)
    }

    fn preview_chapter(
        &self,
        request: epub_tool_core::typeset::ChapterPreviewRequest,
    ) -> Result<epub_tool_core::typeset::ChapterPreview, String> {
        let _execution = self.lock_execution()?;
        epub_tool_core::preview_chapter(request, self.resources.temp_dir.as_deref())
    }

    fn execute(
        &self,
        request: ExecutionRequest,
        emit: &mut dyn FnMut(TaskEvent) -> Result<(), String>,
    ) -> Result<TaskResult, String> {
        let _execution = self.lock_execution()?;
        self.update_status("busy", "进程内 Rust 处理引擎正在执行请求", None);
        let config = self.config(request.log_path);
        let reporter = EventReporter {
            emit,
            #[cfg(target_os = "android")]
            publish_output: request.publish_output,
        };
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
    #[cfg(target_os = "android")]
    publish_output: PublishOutput,
    emit: &'a mut dyn FnMut(TaskEvent) -> Result<(), String>,
}

impl TaskReporter for EventReporter<'_> {
    #[cfg(target_os = "android")]
    fn publish_output(&mut self, path: &std::path::Path) -> Result<String, EngineError> {
        (self.publish_output)(path).map_err(EngineError::from)
    }

    fn report(&mut self, event: TaskEvent) -> Result<(), EngineError> {
        (self.emit)(event).map_err(EngineError::from)
    }
}

#[cfg(test)]
mod tests {
    use super::{create, EngineStatus};
    use crate::runtime::RuntimeResources;

    #[test]
    fn comic_staged_image_roundtrip_through_runtime() {
        use crate::{engine_adapter, engine_protocol::v2 as wire};
        use std::{
            fs,
            time::{SystemTime, UNIX_EPOCH},
        };
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("comic-{}-{nonce}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let original = include_bytes!("../../../assets/img/icon.png");
        let path = crate::runtime::files::staging::stage_reader(
            &root,
            "content://provider/1",
            "comic",
            &mut original.as_slice(),
        )
        .unwrap();
        let runtime = create(RuntimeResources {
            opencc_dir: None,
            ocr_model_dir: None,
            temp_dir: Some(root.clone()),
        });
        let pages = runtime.comic_pages(path.clone()).unwrap();
        assert!(!runtime.comic_preview(pages[0].clone()).unwrap().is_empty());
        let key = path.to_string_lossy().to_string();
        let request:wire::RunTaskRequest=serde_json::from_value(serde_json::json!({
            "taskId":"comic-runtime","taskType":"TASK_TYPE_CREATE_COMIC_EPUB","inputFiles":[key],
            "options":{"createComicEpub":{"books":{(key):{"pages":pages,"title":"测试","language":"zh-CN"}}}}
        })).unwrap();
        let result = runtime
            .execute(
                super::ExecutionRequest {
                    task: engine_adapter::task_spec(&request).unwrap(),
                    log_path: root.join("run.log"),
                    #[cfg(target_os = "android")]
                    publish_output: Box::new(|path| Ok(path.to_string_lossy().into_owned())),
                },
                &mut |_| Ok(()),
            )
            .unwrap();
        assert!(result.ok, "{:?}", result.errors);
        let output = path.with_file_name("1_create_comic_epub.epub");
        let epub_tool_core::CoverPreview::Image(cover) =
            epub_tool_core::read_epub_cover(&output, original.len() as u64).unwrap()
        else {
            panic!("missing comic cover")
        };
        assert_eq!(cover.as_slice(), original.as_slice());
        let images = runtime.list_epub_images(output.clone()).unwrap();
        assert_eq!(images.len(), 1);
        for large in [false, true] {
            let bytes = runtime
                .preview_epub_image(output.clone(), &images[0].0, large)
                .unwrap();
            assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn typeset_wire_roundtrip_through_runtime() {
        use crate::{engine_adapter, engine_protocol::v2 as wire};
        use std::{
            fs,
            time::{SystemTime, UNIX_EPOCH},
        };
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root =
            std::env::temp_dir().join(format!("epub-tool-runtime-{}-{nonce}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let path = crate::runtime::files::staging::stage_reader(
            &root,
            "content://provider/document/primary%3ABooks%2F测试.txt",
            "book",
            &mut "第一章 开始\n正文\n第二章 结束\n尾段".as_bytes(),
        )
        .unwrap();
        let input = path.to_string_lossy().to_string();
        let runtime = create(RuntimeResources {
            opencc_dir: None,
            ocr_model_dir: None,
            temp_dir: Some(root.clone()),
        });
        let read = |path: String| {
            runtime
                .read_book(
                    wire::ReadBookRequest {
                        path,
                        ..Default::default()
                    }
                    .into(),
                )
                .unwrap()
        };
        let mut book: wire::Book = read(input.clone()).into();
        // Model a restored draft after the system removed the previous import.
        fs::remove_dir_all(path.parent().unwrap()).unwrap();
        book.front_matter = "书前测试".into();
        book.back_matter = "附录测试".into();
        book.languages = vec!["zh-Hant".into(), "en".into()];
        book.chapters[0].volume = "上部 › 卷一".into();
        book.chapters[1].text = "修改后的尾段".into();
        let options = wire::TypesetOptions {
            edits: vec![wire::BookEdit {
                remove_cover: false,
                path: input.clone(),
                book: Some(book),
                images: vec![wire::Artwork {
                    role: "toc".into(),
                    path: "missing-background.png".into(),
                    ..Default::default()
                }],
            }],
            target_kb: 1,
            ..Default::default()
        };
        let request = wire::RunTaskRequest {
            task_id: "typeset-runtime".into(),
            task_type: wire::TaskType::Typeset as i32,
            input_files: vec![input],
            output_dir: None,
            options: Some(wire::TaskOptions {
                kind: Some(wire::task_options::Kind::Typeset(options)),
            }),
        };
        let mut events = vec![];
        let result = runtime
            .execute(
                super::ExecutionRequest {
                    task: engine_adapter::task_spec(&request).unwrap(),
                    log_path: root.join("run.log"),
                    #[cfg(target_os = "android")]
                    publish_output: Box::new(|path| Ok(path.to_string_lossy().into_owned())),
                },
                &mut |event| {
                    events.push(event.event);
                    Ok(())
                },
            )
            .unwrap();
        assert!(result.ok, "{:?}", result.errors);
        assert!(!path.exists());
        assert_eq!(
            std::path::Path::new(&result.outputs[0]),
            path.with_file_name("测试_typeset.epub")
        );
        assert_eq!(events.first().unwrap(), "task.started");
        assert_eq!(events.last().unwrap(), "task.finished");
        let imported: wire::Book = read(result.outputs[0].clone()).into();
        assert_eq!(imported.languages, ["zh-Hant", "en"]);
        assert_eq!(imported.front_matter, "书前测试");
        assert_eq!(imported.back_matter, "附录测试");
        assert_eq!(imported.chapters.len(), 2);
        assert_eq!(imported.chapters[0].volume, "上部 › 卷一");
        assert_eq!(imported.chapters[1].text, "修改后的尾段");
        assert!(fs::read_dir(&root).unwrap().all(|e| !e
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".epub-tool-workspace-")));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn default_status_is_ready_in_process() {
        let status = EngineStatus::default();
        assert_eq!(status.state, "ready");
        assert!(status.message.contains("进程内"));
        assert!(status.last_error.is_none());
    }

    #[test]
    fn renders_chapter_preview_from_versioned_wire_options() {
        use crate::engine_protocol::v2 as wire;
        let runtime = create(RuntimeResources {
            opencc_dir: None,
            ocr_model_dir: None,
            temp_dir: None,
        });
        let request = wire::ChapterPreviewRequest {
            chapter: Some(wire::Chapter {
                title: "预览".into(),
                text: "正文{{注:测试}}".into(),
                ..Default::default()
            }),
            language: "zh".into(),
            options: Some(wire::TypesetOptions {
                note_icon: "书".into(),
                ..Default::default()
            }),
            ..Default::default()
        };
        let result: wire::ChapterPreview = runtime
            .preview_chapter(request.try_into().unwrap())
            .unwrap()
            .into();
        assert!(result.html.contains("<h1>预览</h1>"));
        assert!(result.html.contains("href=\"#note1\""));
        assert_eq!(result.assets.len(), 1);
        assert_eq!(result.assets[0].name, "note.png");
        assert!(result.assets[0].data.starts_with(b"\x89PNG"));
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
