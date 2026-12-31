use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::Arc,
};

use tauri::{AppHandle, Manager};
use tauri_plugin_android_fs::{AndroidFsExt, FsUri};

use super::{staging::stage_reader, PlatformFiles};

pub fn create(app: AppHandle) -> Arc<dyn PlatformFiles> {
    Arc::new(AndroidFiles { app })
}

struct AndroidFiles {
    app: AppHandle,
}

impl AndroidFiles {
    fn persisted_directory(&self, tree: &str) -> Result<Option<FsUri>, String> {
        Ok(self
            .app
            .android_fs()
            .picker()
            .get_all_persisted_uri_permissions()
            .map_err(|e| format!("读取目录授权失败：{e}"))?
            .into_iter()
            .find(|grant| {
                grant.is_dir()
                    && grant.can_read()
                    && grant.can_write()
                    && grant.uri().document_top_tree_uri.as_deref() == Some(tree)
            })
            .map(|grant| grant.into_uri()))
    }

    fn resolve_directory(&self, tree: &str) -> Result<FsUri, String> {
        let uri = self
            .persisted_directory(tree)?
            .ok_or("输出目录授权已失效。")?;
        if !self
            .app
            .android_fs()
            .get_metadata(&uri)
            .map_err(|e| format!("无法访问输出目录：{e}"))?
            .is_dir()
        {
            return Err("输出位置不是文件夹。".into());
        }
        Ok(uri)
    }

    fn staging_directory(&self) -> Result<PathBuf, String> {
        let directory = self
            .app
            .path()
            .app_cache_dir()
            .map_err(|error| format!("无法定位 Android 临时目录: {error}"))?
            .join("epub-tool-inputs");
        fs::create_dir_all(&directory).map_err(|error| {
            format!("创建 Android 临时目录失败 {}: {error}", directory.display())
        })?;
        Ok(directory)
    }
}

impl PlatformFiles for AndroidFiles {
    fn resolve_input_sources(
        &self,
        input_paths: &[String],
        include_txt: bool,
    ) -> Result<Vec<String>, String> {
        input_paths
            .iter()
            .map(|path| self.stage_source(path, if include_txt { "book" } else { "epub" }))
            .collect()
    }

    fn stage_source(&self, source_path: &str, extension: &str) -> Result<String, String> {
        use std::str::FromStr;
        use tauri_plugin_fs::{FilePath, FsExt, OpenOptions};

        let source =
            FilePath::from_str(source_path).map_err(|_| "无效的 Android 文件 URI。".to_string())?;
        let mut source_options = OpenOptions::new();
        source_options.read(true);
        let mut source = self
            .app
            .fs()
            .open(source, source_options)
            .map_err(|error| format!("读取所选文件失败: {error}"))?;
        let directory = self.staging_directory()?;
        let destination = stage_reader(&directory, source_path, extension, &mut source)?;
        Ok(destination.to_string_lossy().to_string())
    }

    fn write_text(&self, destination_path: &str, contents: &str) -> Result<(), String> {
        use std::str::FromStr;
        use tauri_plugin_fs::{FilePath, FsExt, OpenOptions};

        let destination = FilePath::from_str(destination_path)
            .map_err(|_| "无效的 Android 导出文件 URI。".to_string())?;
        let mut destination_options = OpenOptions::new();
        destination_options.write(true).truncate(true).create(true);
        let mut output = self
            .app
            .fs()
            .open(destination, destination_options)
            .map_err(|error| format!("创建导出文件失败: {error}"))?;
        output
            .write_all(contents.as_bytes())
            .map_err(|error| format!("写入日志失败: {error}"))?;
        output
            .flush()
            .map_err(|error| format!("刷新导出文件失败: {error}"))
    }

    fn validate_output_directory(&self, directory: &str) -> Result<(), String> {
        self.resolve_directory(directory).map(|_| ())
    }

    fn release_output_directory(&self, directory: &str) -> Result<(), String> {
        if let Some(uri) = self.persisted_directory(directory)? {
            self.app
                .android_fs()
                .picker()
                .release_persisted_uri_permission(&uri)
                .map_err(|e| format!("释放输出目录权限失败：{e}"))?;
        }
        Ok(())
    }

    fn prepare_output(&self, directory: &str) -> Result<AndroidOutput, String> {
        let uri = self.resolve_directory(directory)?;
        let staging = tempfile::tempdir_in(self.staging_directory()?)
            .map_err(|error| format!("无法创建临时输出目录：{error}"))?;
        Ok(AndroidOutput {
            app: self.app.clone(),
            uri,
            staging,
        })
    }
}

pub struct AndroidOutput {
    app: AppHandle,
    uri: FsUri,
    staging: tempfile::TempDir,
}

impl AndroidOutput {
    pub fn staging_path(&self) -> &Path {
        self.staging.path()
    }

    pub fn publish(&self, path: &Path) -> Result<String, String> {
        let result = self.write_output(path);
        // Discard each staged result, including failed writes, before processing the next book.
        let _ = fs::remove_file(path);
        result
    }

    fn write_output(&self, path: &Path) -> Result<String, String> {
        let api = self.app.android_fs();
        let name = path.file_name().ok_or("输出文件名无效")?;
        let mut source = fs::File::open(path).map_err(|e| format!("读取处理结果失败：{e}"))?;
        let (destination, saved_name) = api
            .create_new_file_and_return_relative_path(
                &self.uri,
                Path::new(name),
                Some("application/epub+zip"),
            )
            .map_err(|e| format!("无法在输出目录创建文件：{e}"))?;
        let result = (|| {
            let mut output = api
                .open_file_writable(&destination)
                .map_err(|e| e.to_string())?;
            std::io::copy(&mut source, &mut output).map_err(|e| e.to_string())?;
            output.flush().map_err(|e| e.to_string())
        })();
        if let Err(error) = result {
            let _ = api.remove_file(&destination);
            return Err(format!("写入输出目录失败：{error}"));
        }
        Ok(saved_name
            .file_name()
            .unwrap_or(name)
            .to_string_lossy()
            .into_owned())
    }
}
