use sha2::{Digest, Sha256};
use std::{
    env,
    fs::{self, File},
    io::{self, BufReader, Read},
    path::{Path, PathBuf},
    process::{Command, ExitCode},
};
use zip::ZipArchive;

const ORT_VERSION: &str = "1.24.3";
const MACOS_URLS: &[&str] = &[
    "https://download.onnxruntime.ai/pod-archive-onnxruntime-c-1.24.3.zip",
    // Project-owned backup of the unmodified upstream archive; verify the same pinned hash.
    "https://github.com/cnwxi/epub_tool_rust/releases/download/deps-onnxruntime-c-1.24.3/pod-archive-onnxruntime-c-1.24.3.zip",
];
const MACOS_SHA256: &str = "b7eedc45932bac758ffd057cac0feb3f682269e47750b159e4c865145cbf0a8e";
const DEFAULT_OCR_MODEL: &str = "PP-OCRv6_small_rec";

fn main() -> ExitCode {
    match run(env::args().skip(1).collect()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn run(arguments: Vec<String>) -> Result<(), String> {
    let Some(command) = arguments.first().map(String::as_str) else {
        return Err(usage());
    };
    match command {
        "verify-ocr-model" => verify_ocr_model(arguments.get(1).map(String::as_str)),
        "desktop-dev" => desktop_dev(&arguments[1..]),
        "desktop-build" => desktop_build(&arguments[1..]),
        "mobile-dev" => mobile_command("dev", &arguments[1..]),
        "mobile-build" => mobile_command("build", &arguments[1..]),
        _ => Err(usage()),
    }
}

fn mobile_tauri_arguments(action: &str, arguments: &[String]) -> Result<Vec<String>, String> {
    let platform = arguments.first().map(String::as_str);
    if platform != Some("android") {
        return Err("必须指定 android 平台".to_string());
    }
    let mut result: Vec<String> = ["run", "tauri", "--", "android", action]
        .into_iter()
        .map(str::to_string)
        .collect();
    if action == "build"
        && arguments
            .get(1)
            .is_some_and(|value| !value.starts_with('-'))
    {
        result.push("--target".to_string());
    }
    // android dev accepts a positional device name; only build accepts --target.
    result.extend_from_slice(&arguments[1..]);
    Ok(result)
}

fn mobile_command(action: &str, arguments: &[String]) -> Result<(), String> {
    let tauri_arguments = mobile_tauri_arguments(action, arguments)?;
    let informational = arguments
        .iter()
        .any(|arg| matches!(arg.as_str(), "--help" | "-h" | "--version" | "-V"));
    if action == "build" && !informational {
        ensure_android_project_icon()?;
    }
    let status = npm_command()
        .current_dir(repo_root()?)
        .args(tauri_arguments)
        .status()
        .map_err(|error| format!("启动 Android Tauri {action} 失败: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("Android Tauri {action} 失败: {status}"))
    }
}

fn usage() -> String {
    "Usage:\n  cargo run --locked --manifest-path xtask/Cargo.toml -- verify-ocr-model [model-name]\n  cargo run --locked --manifest-path xtask/Cargo.toml -- desktop-dev [Tauri dev options]\n  cargo run --locked --manifest-path xtask/Cargo.toml -- desktop-build [Tauri build options]\n  cargo run --locked --manifest-path xtask/Cargo.toml -- mobile-dev android [device] [options]\n  cargo run --locked --manifest-path xtask/Cargo.toml -- mobile-build android [target] [options]".to_string()
}

fn repo_root() -> Result<PathBuf, String> {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| "无法定位仓库根目录".to_string())
}

fn verify_ocr_model(model_name: Option<&str>) -> Result<(), String> {
    let model_name = model_name
        .map(str::to_string)
        .or_else(|| env::var("EPUB_TOOL_OCR_MODEL_NAME").ok())
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_OCR_MODEL.to_string());
    if !matches!(
        model_name.as_str(),
        "PP-OCRv6_small_rec" | "PP-OCRv6_medium_rec" | "PP-OCRv6_small_rec_int8"
    ) {
        return Err(format!("不支持的 OCR 模型: {model_name}"));
    }
    let model_dir = repo_root()?
        .join("src-tauri/bundle-resources/ocr-models")
        .join(format!("{model_name}_onnx"));
    let mut command = Command::new("cargo");
    command.current_dir(repo_root()?).args([
        "run",
        "--locked",
        "--manifest-path",
        "src-tauri/Cargo.toml",
        "--bin",
        "verify-ocr-model",
        "--",
    ]);
    if cfg!(target_os = "macos") {
        command.env("ORT_LIB_PATH", prepare_macos_ort()?);
    }
    let status = command
        .arg(&model_dir)
        .status()
        .map_err(|error| format!("启动 Rust OCR 模型校验失败: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("Rust OCR 模型校验失败: {status}"))
    }
}

fn desktop_build(arguments: &[String]) -> Result<(), String> {
    let mut command = npm_command();
    command
        .current_dir(repo_root()?)
        .args(["run", "tauri", "--", "build"])
        .args(arguments);
    if cfg!(target_os = "macos") {
        command.env("ORT_LIB_PATH", prepare_macos_ort()?);
    }
    let status = command
        .status()
        .map_err(|error| format!("启动桌面 Tauri 构建失败: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("桌面 Tauri 构建失败: {status}"))
    }
}

fn desktop_dev(arguments: &[String]) -> Result<(), String> {
    let mut command = npm_command();
    command
        .current_dir(repo_root()?)
        .args(["run", "tauri", "--", "dev"])
        .args(arguments);
    if cfg!(target_os = "macos") {
        command.env("ORT_LIB_PATH", prepare_macos_ort()?);
    }
    let status = command
        .status()
        .map_err(|error| format!("启动桌面 Tauri 开发环境失败: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("桌面 Tauri 开发环境失败: {status}"))
    }
}

fn npm_command() -> Command {
    if cfg!(windows) {
        Command::new("npm.cmd")
    } else {
        Command::new("npm")
    }
}

fn prepare_macos_ort_framework() -> Result<PathBuf, String> {
    let root = repo_root()?;
    let cache = root.join("src-tauri/.desktop-runtime");
    let archive = cache
        .join("archives")
        .join(format!("onnxruntime-c-{ORT_VERSION}.zip"));
    let archive = verified_archive(
        "EPUB_TOOL_ORT_MACOS_ARCHIVE",
        MACOS_URLS,
        MACOS_SHA256,
        &archive,
    )?;
    let destination = cache.join(format!("onnxruntime-c-{ORT_VERSION}"));
    let framework = destination.join("onnxruntime.xcframework");
    for prefix in [
        "onnxruntime.xcframework/Info.plist",
        "onnxruntime.xcframework/macos-arm64_x86_64/",
    ] {
        extract_prefix(&archive, prefix, &destination)?;
    }
    let binary = framework
        .join("macos-arm64_x86_64")
        .join("onnxruntime.framework")
        .join("Versions")
        .join("A")
        .join("onnxruntime");
    if !binary.is_file() {
        return Err(format!(
            "macOS ONNX Runtime 切片不完整: {}",
            binary.display()
        ));
    }
    Ok(framework)
}

fn macos_onnx_runtime_library(framework: &Path) -> Result<PathBuf, String> {
    let library = framework
        .join("macos-arm64_x86_64")
        .join("onnxruntime.framework")
        .join("Versions")
        .join("A")
        .join("onnxruntime");
    if library.is_file() {
        Ok(library)
    } else {
        Err(format!(
            "macOS ONNX Runtime 切片不完整: {}",
            library.display()
        ))
    }
}

fn prepare_macos_ort() -> Result<PathBuf, String> {
    let framework = prepare_macos_ort_framework()?;
    let library = macos_onnx_runtime_library(&framework)?;
    let destination = framework
        .parent()
        .ok_or_else(|| {
            format!(
                "macOS ONNX Runtime 框架路径无父目录: {}",
                framework.display()
            )
        })?
        .join("macos-static");
    copy_if_changed(&library, &destination.join("libonnxruntime.a"))?;
    println!(
        "macOS ONNX Runtime prepared: ORT_LIB_PATH={}",
        destination.display()
    );
    Ok(destination)
}

fn download_verified(
    urls: &[&str],
    expected_sha256: &str,
    destination: &Path,
) -> Result<(), String> {
    if destination.is_file() && sha256(destination)? == expected_sha256 {
        return Ok(());
    }
    let parent = destination
        .parent()
        .ok_or_else(|| format!("归档路径无父目录: {}", destination.display()))?;
    fs::create_dir_all(parent)
        .map_err(|error| format!("创建归档目录失败 {}: {error}", parent.display()))?;
    let temporary = destination.with_extension(format!("download-{}", std::process::id()));
    let mut errors = Vec::new();
    for url in urls {
        match fetch_verified(url, expected_sha256, &temporary) {
            Ok(()) => {
                let saved = fs::rename(&temporary, destination).map_err(|error| {
                    format!(
                        "保存 ONNX Runtime 归档失败 {}: {error}",
                        destination.display()
                    )
                });
                if saved.is_err() {
                    let _ = fs::remove_file(&temporary);
                }
                return saved;
            }
            Err(error) => {
                let _ = fs::remove_file(&temporary);
                let message = format!("{url}: {error}");
                eprintln!("ONNX Runtime 下载源失败: {message}");
                errors.push(message);
            }
        }
    }
    Err(format!(
        "ONNX Runtime 的所有下载源均不可用。也可使用 EPUB_TOOL_ORT_MACOS_ARCHIVE 指定经校验的本地归档。\n{}",
        errors.join("\n")
    ))
}

fn fetch_verified(url: &str, expected_sha256: &str, temporary: &Path) -> Result<(), String> {
    let status = Command::new("curl")
        .args([
            "--disable",
            "--fail",
            "--location",
            "--silent",
            "--show-error",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--connect-timeout",
            "15",
            "--max-time",
            "180",
            "--retry",
            "2",
            "--retry-max-time",
            "180",
            "--output",
        ])
        .arg(temporary)
        .arg(url)
        .status()
        .map_err(|error| format!("启动 curl 失败: {error}"))?;
    if !status.success() {
        return Err(format!("curl 下载失败 ({status})"));
    }
    let actual = sha256(temporary)?;
    if actual != expected_sha256 {
        return Err(format!(
            "ONNX Runtime SHA-256 不匹配: {actual} != {expected_sha256}"
        ));
    }
    Ok(())
}

fn verified_archive(
    environment_name: &str,
    urls: &[&str],
    expected_sha256: &str,
    cache_path: &Path,
) -> Result<PathBuf, String> {
    if let Ok(value) = env::var(environment_name) {
        if !value.trim().is_empty() {
            let path = PathBuf::from(value);
            let actual = sha256(&path)?;
            if actual != expected_sha256 {
                return Err(format!(
                    "{environment_name} 指定归档的 SHA-256 不匹配: {actual} != {expected_sha256}"
                ));
            }
            return Ok(path);
        }
    }
    download_verified(urls, expected_sha256, cache_path)?;
    Ok(cache_path.to_path_buf())
}

fn sha256(path: &Path) -> Result<String, String> {
    let file =
        File::open(path).map_err(|error| format!("读取文件失败 {}: {error}", path.display()))?;
    let mut reader = BufReader::new(file);
    let mut digest = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let count = reader
            .read(&mut buffer)
            .map_err(|error| format!("计算 SHA-256 失败 {}: {error}", path.display()))?;
        if count == 0 {
            break;
        }
        digest.update(&buffer[..count]);
    }
    Ok(format!("{:x}", digest.finalize()))
}

fn extract_prefix(archive: &Path, prefix: &str, destination: &Path) -> Result<(), String> {
    let file = File::open(archive)
        .map_err(|error| format!("打开归档失败 {}: {error}", archive.display()))?;
    let mut zip = ZipArchive::new(file)
        .map_err(|error| format!("读取归档失败 {}: {error}", archive.display()))?;
    for index in 0..zip.len() {
        let mut entry = zip
            .by_index(index)
            .map_err(|error| format!("读取归档条目失败: {error}"))?;
        if !entry.name().starts_with(prefix) {
            continue;
        }
        let relative = entry
            .enclosed_name()
            .ok_or_else(|| format!("归档包含不安全路径: {}", entry.name()))?;
        let output = destination.join(relative);
        if entry.is_dir() {
            fs::create_dir_all(&output)
                .map_err(|error| format!("创建目录失败 {}: {error}", output.display()))?;
        } else {
            write_zip_entry(&mut entry, &output)?;
        }
    }
    Ok(())
}

fn write_zip_entry(entry: &mut zip::read::ZipFile<'_>, destination: &Path) -> Result<(), String> {
    let parent = destination
        .parent()
        .ok_or_else(|| format!("解压路径无父目录: {}", destination.display()))?;
    fs::create_dir_all(parent)
        .map_err(|error| format!("创建解压目录失败 {}: {error}", parent.display()))?;
    #[cfg(unix)]
    if entry.is_symlink() {
        use std::os::unix::fs::symlink;

        let mut target = String::new();
        entry
            .read_to_string(&mut target)
            .map_err(|error| format!("读取符号链接失败 {}: {error}", destination.display()))?;
        if destination.exists() || destination.is_symlink() {
            fs::remove_file(destination).map_err(|error| {
                format!("移除旧符号链接失败 {}: {error}", destination.display())
            })?;
        }
        symlink(target, destination)
            .map_err(|error| format!("创建符号链接失败 {}: {error}", destination.display()))?;
        return Ok(());
    }
    let mut output = File::create(destination)
        .map_err(|error| format!("创建解压文件失败 {}: {error}", destination.display()))?;
    io::copy(entry, &mut output)
        .map_err(|error| format!("解压文件失败 {}: {error}", destination.display()))?;
    #[cfg(unix)]
    if let Some(mode) = entry.unix_mode() {
        use std::os::unix::fs::PermissionsExt;

        fs::set_permissions(destination, fs::Permissions::from_mode(mode))
            .map_err(|error| format!("设置解压文件权限失败 {}: {error}", destination.display()))?;
    }
    Ok(())
}

fn copy_if_changed(source: &Path, destination: &Path) -> Result<(), String> {
    if destination.is_file()
        && fs::metadata(source).ok().map(|value| value.len())
            == fs::metadata(destination).ok().map(|value| value.len())
    {
        return Ok(());
    }
    let parent = destination
        .parent()
        .ok_or_else(|| format!("目标路径无父目录: {}", destination.display()))?;
    fs::create_dir_all(parent)
        .map_err(|error| format!("创建目标目录失败 {}: {error}", parent.display()))?;
    fs::copy(source, destination)
        .map_err(|error| format!("复制原生库失败 {}: {error}", destination.display()))?;
    Ok(())
}

fn ensure_android_project_icon() -> Result<(), String> {
    let root = repo_root()?;
    let project_dir = root.join("src-tauri/gen/android");
    if !project_dir.join("app/build.gradle.kts").is_file() {
        let status = npm_command()
            .current_dir(&root)
            .args([
                "run",
                "tauri",
                "--",
                "android",
                "init",
                "--ci",
                "--skip-targets-install",
            ])
            .status()
            .map_err(|error| format!("初始化 Android 原生工程失败: {error}"))?;
        if !status.success() {
            return Err(format!("初始化 Android 原生工程失败: {status}"));
        }
    }

    let icon_output = root.join("src-tauri/.icon-build");
    let icon_output_arg = icon_output.to_string_lossy().into_owned();
    let status = npm_command()
        .current_dir(&root)
        .args([
            "run",
            "tauri",
            "--",
            "icon",
            "assets/img/icon.png",
            "--output",
        ])
        .arg(&icon_output_arg)
        .status()
        .map_err(|error| format!("生成 Android launcher 图标失败: {error}"))?;
    if !status.success() {
        return Err(format!("生成 Android launcher 图标失败: {status}"));
    }

    let destination = project_dir.join("app/src/main/res");
    let source = icon_output.join("android");
    if source.is_dir() {
        copy_directory_contents(&source, &destination)
            .map_err(|error| format!("同步 Android launcher 图标失败: {error}"))?;
    }

    // Tauri writes directly to the generated Android project when it already exists.
    // When that happens there is no separate output/android directory to copy.
    for file in [
        "mipmap-xxxhdpi/ic_launcher.png",
        "mipmap-xxxhdpi/ic_launcher_foreground.png",
        "mipmap-anydpi-v26/ic_launcher.xml",
    ] {
        if !destination.join(file).is_file() {
            return Err(format!(
                "Android launcher 图标生成后缺少文件: {}",
                destination.join(file).display()
            ));
        }
    }
    Ok(())
}

fn copy_directory_contents(source: &Path, destination: &Path) -> std::io::Result<()> {
    fs::create_dir_all(destination)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let source_path = entry.path();
        let destination_path = destination.join(entry.file_name());
        if source_path.is_dir() {
            copy_directory_contents(&source_path, &destination_path)?;
        } else {
            fs::copy(source_path, destination_path)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::mobile_tauri_arguments;

    fn arguments(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn android_build_maps_positional_abi_after_subcommand() {
        let result = mobile_tauri_arguments(
            "build",
            &arguments(&["android", "aarch64", "--split-per-abi", "--apk", "--ci"]),
        )
        .unwrap();
        assert_eq!(
            result,
            arguments(&[
                "run",
                "tauri",
                "--",
                "android",
                "build",
                "--target",
                "aarch64",
                "--split-per-abi",
                "--apk",
                "--ci"
            ])
        );
    }

    #[test]
    fn android_dev_passes_device_name_without_build_target_flag() {
        let result =
            mobile_tauri_arguments("dev", &arguments(&["android", "Pixel 8", "--no-watch"]))
                .unwrap();
        assert_eq!(
            result,
            arguments(&[
                "run",
                "tauri",
                "--",
                "android",
                "dev",
                "Pixel 8",
                "--no-watch"
            ])
        );
    }

    #[test]
    fn android_options_remain_unchanged_without_positional_abi() {
        let result = mobile_tauri_arguments(
            "build",
            &arguments(&["android", "--target", "armv7", "i686", "--apk"]),
        )
        .unwrap();
        assert_eq!(
            result,
            arguments(&[
                "run", "tauri", "--", "android", "build", "--target", "armv7", "i686", "--apk"
            ])
        );
        assert!(mobile_tauri_arguments("build", &[]).is_err());
        assert!(mobile_tauri_arguments("build", &arguments(&["ios"])).is_err());
    }
}
