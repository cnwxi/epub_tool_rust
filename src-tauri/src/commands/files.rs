#[cfg(any(target_os = "android", test))]
use std::sync::Mutex;
use std::{fs, path::PathBuf};

use serde::Serialize;
use tauri::{AppHandle, State};

use crate::runtime::{resolve_log_path, RuntimeServices};

const COVER_PREVIEW_MAX_BYTES: u64 = 20 * 1024 * 1024;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImagePreviewResponse {
    bytes: Vec<u8>,
    mime_type: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EpubCoverPreviewResponse {
    preview: Option<ImagePreviewResponse>,
    too_large: bool,
}

#[tauri::command]
pub async fn open_path(services: State<'_, RuntimeServices>, path: String) -> Result<(), String> {
    let files = services.files();
    tauri::async_runtime::spawn_blocking(move || files.open_path(&path))
        .await
        .map_err(|error| format!("打开路径失败: {error}"))?
}

#[tauri::command]
pub async fn get_log_path(app: AppHandle) -> Result<String, String> {
    Ok(resolve_log_path(&app)?.to_string_lossy().to_string())
}

#[tauri::command]
pub async fn read_image_preview(path: String) -> Result<ImagePreviewResponse, String> {
    let image_path = PathBuf::from(path);
    let metadata =
        fs::metadata(&image_path).map_err(|error| format!("读取封面文件信息失败: {error}"))?;
    if !metadata.is_file() {
        return Err("选择的封面路径不是文件。".to_string());
    }
    if metadata.len() > COVER_PREVIEW_MAX_BYTES {
        return Err("封面文件超过 20 MB，无法生成预览。".to_string());
    }
    let bytes = fs::read(&image_path).map_err(|error| format!("读取封面文件失败: {error}"))?;
    let mime_type = detect_preview_image_mime(&bytes)
        .ok_or_else(|| "封面预览仅支持有效的 JPG、PNG、GIF 或 WebP 图片。".to_string())?;
    Ok(ImagePreviewResponse {
        bytes,
        mime_type: mime_type.to_string(),
    })
}

#[tauri::command]
pub async fn read_epub_cover_preview(path: String) -> Result<EpubCoverPreviewResponse, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let cover = epub_tool_core::read_epub_cover(
            PathBuf::from(path).as_path(),
            COVER_PREVIEW_MAX_BYTES,
        )?;
        let (bytes, too_large) = match cover {
            epub_tool_core::CoverPreview::Missing => {
                return Ok(EpubCoverPreviewResponse {
                    preview: None,
                    too_large: false,
                })
            }
            epub_tool_core::CoverPreview::TooLarge => (None, true),
            epub_tool_core::CoverPreview::Image(bytes) => (Some(bytes), false),
        };
        let Some(bytes) = bytes else {
            return Ok(EpubCoverPreviewResponse {
                preview: None,
                too_large,
            });
        };
        let mime_type = detect_preview_image_mime(&bytes)
            .ok_or_else(|| "EPUB 封面预览仅支持有效的 JPG、PNG、GIF 或 WebP 图片。".to_string())?;
        Ok(EpubCoverPreviewResponse {
            preview: Some(ImagePreviewResponse {
                bytes,
                mime_type: mime_type.to_string(),
            }),
            too_large: false,
        })
    })
    .await
    .map_err(|error| format!("读取 EPUB 封面失败: {error}"))?
}

#[tauri::command]
pub async fn collect_epub_files(
    services: State<'_, RuntimeServices>,
    directory_path: String,
    include_txt: Option<bool>,
) -> Result<Vec<String>, String> {
    let files = services.files();
    tauri::async_runtime::spawn_blocking(move || {
        files.collect_epub_files(&directory_path, include_txt.unwrap_or_default())
    })
    .await
    .map_err(|error| format!("扫描 EPUB 目录失败: {error}"))?
}

#[tauri::command]
pub async fn validate_output_directory(
    services: State<'_, RuntimeServices>,
    directory_path: String,
) -> Result<(), String> {
    let files = services.files();
    tauri::async_runtime::spawn_blocking(move || files.validate_output_directory(&directory_path))
        .await
        .map_err(|error| format!("验证输出目录失败: {error}"))?
}

#[tauri::command]
pub async fn resolve_input_sources(
    services: State<'_, RuntimeServices>,
    input_paths: Vec<String>,
    include_txt: Option<bool>,
) -> Result<Vec<String>, String> {
    let files = services.files();
    tauri::async_runtime::spawn_blocking(move || {
        files.resolve_input_sources(&input_paths, include_txt.unwrap_or_default())
    })
    .await
    .map_err(|error| format!("解析输入来源失败: {error}"))?
}

fn detect_preview_image_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.len() >= 10 && (bytes.starts_with(b"GIF89a") || bytes.starts_with(b"GIF87a")) {
        return Some("image/gif");
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some("image/jpeg");
    }
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some("image/png");
    }
    if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some("image/webp");
    }
    None
}

#[cfg(target_os = "android")]
#[derive(Serialize)]
pub struct OutputDirectory {
    uri: String,
    name: String,
}

#[cfg(target_os = "android")]
#[tauri::command]
pub async fn pick_output_directory(app: AppHandle) -> Result<Option<OutputDirectory>, String> {
    use tauri_plugin_android_fs::{AndroidFsExt, UriPermission};

    let api = app.android_fs_async();
    let Some(uri) = api
        .picker()
        .pick_dir(None, false)
        .await
        .map_err(|error| format!("选择输出目录失败：{error}"))?
    else {
        return Ok(None);
    };
    let name = api
        .get_name(&uri)
        .await
        .map_err(|e| format!("读取目录名称失败：{e}"))?;
    api.picker()
        .persist_uri_permission(&uri)
        .await
        .map_err(|error| format!("无法保留输出目录的访问权限：{error}"))?;
    if !api
        .picker()
        .check_persisted_uri_permission(&uri, UriPermission::ReadAndWrite)
        .await
        .map_err(|error| format!("检查目录权限失败：{error}"))?
    {
        return Err("请授予输出目录的读写权限。".into());
    }
    let uri = uri.document_top_tree_uri.ok_or("请选择可写入的文件夹。")?;
    Ok(Some(OutputDirectory { uri, name }))
}

#[cfg(target_os = "android")]
#[tauri::command]
pub async fn release_output_directory(
    services: State<'_, RuntimeServices>,
    directory: String,
) -> Result<(), String> {
    let files = services.files();
    tauri::async_runtime::spawn_blocking(move || files.release_output_directory(&directory))
        .await
        .map_err(|error| format!("释放输出目录权限失败：{error}"))?
}

#[cfg(any(target_os = "android", test))]
pub struct OpenedSources(Mutex<Vec<String>>);

#[cfg(any(target_os = "android", test))]
impl OpenedSources {
    pub fn new() -> Self {
        Self(Mutex::new(Vec::new()))
    }
    pub fn extend(&self, values: impl IntoIterator<Item = String>) {
        if let Ok(mut stored) = self.0.lock() {
            stored.extend(values);
        }
    }
    fn take(&self) -> Result<Vec<String>, String> {
        self.0
            .lock()
            .map(|mut values| std::mem::take(&mut *values))
            .map_err(|_| "已打开文件列表锁已损坏".to_string())
    }
}

#[cfg(target_os = "android")]
#[tauri::command]
pub async fn stage_source_for_task(
    services: State<'_, RuntimeServices>,
    source_path: String,
    extension: String,
) -> Result<String, String> {
    let files = services.files();
    tauri::async_runtime::spawn_blocking(move || files.stage_source(&source_path, &extension))
        .await
        .map_err(|e| format!("暂存文件失败: {e}"))?
}

#[tauri::command]
pub async fn prune_cache(app: AppHandle, retained_paths: Vec<String>) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        crate::runtime::cache::prune(&app, &retained_paths)
    })
    .await
    .map_err(|error| format!("清理缓存失败: {error}"))?
}

#[tauri::command]
pub async fn export_log(
    app: AppHandle,
    services: State<'_, RuntimeServices>,
    destination_path: String,
) -> Result<(), String> {
    let source_path = resolve_log_path(&app)?;
    let files = services.files();
    tauri::async_runtime::spawn_blocking(move || {
        let contents = fs::read_to_string(&source_path).map_err(|error| {
            format!(
                "读取当前日志文件失败 {}: {error}",
                source_path.to_string_lossy()
            )
        })?;
        files.write_text(&destination_path, &contents)
    })
    .await
    .map_err(|e| format!("导出日志失败: {e}"))?
}

#[cfg(target_os = "android")]
#[tauri::command]
pub async fn take_opened_sources(state: State<'_, OpenedSources>) -> Result<Vec<String>, String> {
    state.take()
}

#[tauri::command]
pub async fn list_epub_images(
    app: AppHandle,
    path: String,
) -> Result<Vec<(String, String)>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        use tauri::Manager;
        let cache = app.path().app_cache_dir().map_err(|e| e.to_string())?;
        epub_tool_core::list_epub_images(PathBuf::from(path).as_path(), Some(&cache))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn preview_epub_image(
    path: String,
    key: String,
    large: bool,
) -> Result<tauri::ipc::Response, String> {
    tauri::async_runtime::spawn_blocking(move || {
        epub_tool_core::preview_epub_image(PathBuf::from(path).as_path(), &key, large)
    })
    .await
    .map_err(|e| e.to_string())?
    .map(tauri::ipc::Response::new)
}

#[cfg(test)]
mod tests {
    use super::{detect_preview_image_mime, OpenedSources};

    #[test]
    fn opened_sources_survive_late_listener_and_are_drained_once() {
        let sources = OpenedSources::new();
        sources.extend(["content://provider/first.epub".into()]);
        sources.extend(["content://provider/second.epub".into()]);
        assert_eq!(
            sources.take().unwrap(),
            [
                "content://provider/first.epub",
                "content://provider/second.epub"
            ]
        );
        assert!(sources.take().unwrap().is_empty());
        sources.extend(["content://provider/third.epub".into()]);
        assert_eq!(sources.take().unwrap(), ["content://provider/third.epub"]);
    }

    #[test]
    fn detects_supported_preview_formats() {
        assert_eq!(
            detect_preview_image_mime(&[0xFF, 0xD8, 0xFF]),
            Some("image/jpeg")
        );
        assert_eq!(
            detect_preview_image_mime(b"\x89PNG\r\n\x1a\n"),
            Some("image/png")
        );
        assert_eq!(
            detect_preview_image_mime(b"RIFF0000WEBP"),
            Some("image/webp")
        );
        assert_eq!(detect_preview_image_mime(b"GIF89a"), None);
        assert_eq!(
            detect_preview_image_mime(b"GIF89a\x01\0\x01\0"),
            Some("image/gif")
        );
    }
}
