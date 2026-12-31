use std::sync::Arc;
use tauri::AppHandle;

#[cfg(any(target_os = "android", test))]
#[path = "staging.rs"]
pub(super) mod staging;

pub trait PlatformFiles: Send + Sync {
    fn resolve_input_sources(
        &self,
        paths: &[String],
        include_txt: bool,
    ) -> Result<Vec<String>, String>;
    fn collect_epub_files(
        &self,
        _directory: &str,
        _include_txt: bool,
    ) -> Result<Vec<String>, String> {
        Err("当前平台不支持目录扫描".into())
    }
    fn validate_output_directory(&self, _directory: &str) -> Result<(), String> {
        Err("当前平台不支持输出目录".into())
    }
    fn open_path(&self, _path: &str) -> Result<(), String> {
        Err("当前平台不支持打开路径".into())
    }
    fn write_text(&self, destination: &str, contents: &str) -> Result<(), String>;
    #[cfg(target_os = "android")]
    fn stage_source(&self, source: &str, extension: &str) -> Result<String, String>;
    #[cfg(target_os = "android")]
    fn prepare_output(&self, directory: Option<&str>) -> Result<AndroidOutput, String>;
    #[cfg(target_os = "android")]
    fn release_output_directory(&self, directory: &str) -> Result<(), String>;
}
#[cfg(target_os = "android")]
#[path = "android_files.rs"]
mod platform;
#[cfg(target_os = "android")]
pub use platform::AndroidOutput;
#[cfg(not(target_os = "android"))]
#[path = "desktop_files.rs"]
mod platform;

pub fn create(app: AppHandle) -> Arc<dyn PlatformFiles> {
    platform::create(app)
}
