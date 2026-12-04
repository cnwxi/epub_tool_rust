use sha2::{Digest, Sha256};
use std::{
    env,
    fs::{self, File},
    io::{self, BufReader, Read},
    path::{Path, PathBuf},
    process::{Command, ExitCode},
};
use zip::ZipArchive;

#[allow(dead_code)]
mod ort_android {
    include!("../../src-tauri/build-support/ort_android.rs");
}

const ORT_VERSION: &str = "1.24.3";
// 依赖归档只从项目自己的 GitHub prerelease 读取；构建链路不访问上游 CDN。
// 资产更新时用 `gh release upload` 发布，并保持固定 SHA-256 校验。
const MACOS_URLS: &[&str] = &[
    "https://github.com/cnwxi/epub_tool_rust/releases/download/deps-onnxruntime-c-1.24.3/pod-archive-onnxruntime-c-1.24.3.zip",
];
const MACOS_SHA256: &str = "b7eedc45932bac758ffd057cac0feb3f682269e47750b159e4c865145cbf0a8e";
const DEFAULT_OCR_MODEL: &str = "PP-OCRv6_small_rec";
// 生成的 Android Gradle 工程默认只声明 google()/mavenCentral()；
// GitHub Actions 的共享出口 IP 访问 Maven Central 时常被 429。
// 优先走 Google 的 Maven Central 镜像与阿里云镜像。
const GRADLE_MIRROR_URLS: &[&str] = &[
    "https://maven.aliyun.com/repository/google",
    "https://maven-central.storage-download.googleapis.com/maven2/",
    "https://maven.aliyun.com/repository/public",
    "https://maven.aliyun.com/repository/gradle-plugin",
];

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
        "prepare-android-ort" => {
            prepare_android_ort_command(&arguments[1..])?;
            ensure_android_gradle_mirrors()
        }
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
    if !informational {
        // 先初始化 `gen/android`（若缺失），随后准备 ONNX Runtime 时即可
        // 同步 `jniLibs`；`tauri android init` 本身不会编译 Rust。
        ensure_android_project_icon()?;
        ensure_android_gradle_mirrors()?;
        // Tauri 会在 Gradle 内部按目标 ABI 调用 Cargo；先把四个 ABI 的
        // ONNX Runtime 运行库准备好，构建脚本再按 TARGET 选择并链接。
        let abis = ort_android::android_abi_list().collect::<Vec<_>>();
        prepare_android_ort(&abis)?;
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

fn prepare_android_ort_command(arguments: &[String]) -> Result<(), String> {
    let mut abis = Vec::new();
    if arguments.is_empty() {
        abis.extend(ort_android::android_abi_list());
    } else {
        for value in arguments {
            let abi = ort_android::android_abi_for_tauri_target(value)
                .or_else(|| ort_android::android_abi_for_rust_target(value))
                .ok_or_else(|| {
                    format!("未知的 Android ABI: {value}（可用 aarch64、armv7、x86_64、i686）")
                })?;
            abis.push(abi);
        }
    }
    for path in prepare_android_ort(&abis)? {
        println!("Android ONNX Runtime: {}", path.display());
    }
    Ok(())
}

/// 下载并校验官方 ONNX Runtime Android AAR，再按 ABI 提取
/// `jni/<abi>/libonnxruntime.so`。缓存位于已忽略的
/// `src-tauri/.android-runtime/`，离线时可用
/// `EPUB_TOOL_ORT_ANDROID_ARCHIVE` 指向同一个归档。
fn prepare_android_ort(abis: &[&'static str]) -> Result<Vec<PathBuf>, String> {
    // 与 `.desktop-runtime/` 一致，缓存放在 src-tauri 下；build.rs 也以
    // `CARGO_MANIFEST_DIR`（src-tauri）为基准解析同一路径。
    let root = repo_root()?.join("src-tauri");
    let archive = root.join(ort_android::android_ort_archive_relative_path());
    if !archive.is_file() {
        println!(
            "下载 Android ONNX Runtime {} AAR ...",
            ort_android::ORT_ANDROID_VERSION
        );
    }
    let archive = verified_archive(
        "EPUB_TOOL_ORT_ANDROID_ARCHIVE",
        ort_android::ORT_ANDROID_URLS,
        ort_android::ORT_ANDROID_SHA256,
        &archive,
    )
    .map_err(|error| {
        format!(
            "{error}\n请确认 GitHub 预发布 {} 已创建并上传 {}。",
            ort_android::ORT_ANDROID_RELEASE_TAG,
            ort_android::ORT_ANDROID_ASSET_NAME
        )
    })?;
    let mut libraries = Vec::with_capacity(abis.len());
    for abi in abis {
        let destination = root.join(ort_android::android_ort_lib_relative_path(abi));
        extract_android_ort_lib(&archive, abi, &destination)?;
        // 工程已存在时同步 jniLibs；不存在时由 `tauri android init` 之后的
        // `src-tauri/build.rs` 在 Cargo 构建阶段补齐。
        ort_android::sync_android_jni_lib(&root, &destination, abi)
            .map_err(|error| format!("同步 Android jniLibs 失败: {error}"))?;
        libraries.push(destination);
    }
    Ok(libraries)
}

fn extract_android_ort_lib(archive: &Path, abi: &str, destination: &Path) -> Result<(), String> {
    if destination.is_file()
        && fs::metadata(destination)
            .map(|value| value.len() > 0)
            .unwrap_or(false)
    {
        return Ok(());
    }
    let entry_name = format!("jni/{abi}/libonnxruntime.so");
    let file = File::open(archive).map_err(|error| {
        format!(
            "打开 Android ONNX Runtime AAR 失败 {}: {error}",
            archive.display()
        )
    })?;
    let mut zip = ZipArchive::new(file).map_err(|error| {
        format!(
            "读取 Android ONNX Runtime AAR 失败 {}: {error}",
            archive.display()
        )
    })?;
    let mut entry = zip.by_name(&entry_name).map_err(|_| {
        format!(
            "Android ONNX Runtime AAR 缺少 {entry_name}: {}",
            archive.display()
        )
    })?;
    let parent = destination
        .parent()
        .ok_or_else(|| format!("解压路径无父目录: {}", destination.display()))?;
    fs::create_dir_all(parent)
        .map_err(|error| format!("创建目录失败 {}: {error}", parent.display()))?;
    let temporary = destination.with_extension("so.download");
    {
        let mut output = File::create(&temporary)
            .map_err(|error| format!("创建文件失败 {}: {error}", temporary.display()))?;
        io::copy(&mut entry, &mut output)
            .map_err(|error| format!("解压 {entry_name} 失败: {error}"))?;
    }
    fs::rename(&temporary, destination).map_err(|error| {
        format!(
            "保存 Android ONNX Runtime 原生库失败 {}: {error}",
            destination.display()
        )
    })?;
    if fs::metadata(destination)
        .map(|value| value.len() == 0)
        .unwrap_or(true)
    {
        let _ = fs::remove_file(destination);
        return Err(format!(
            "解压出的 Android ONNX Runtime 原生库为空: {}",
            destination.display()
        ));
    }
    Ok(())
}

fn usage() -> String {
    "Usage:\n  cargo run --locked --manifest-path xtask/Cargo.toml -- prepare-android-ort [abi...]\n  cargo run --locked --manifest-path xtask/Cargo.toml -- verify-ocr-model [model-name]\n  cargo run --locked --manifest-path xtask/Cargo.toml -- desktop-dev [Tauri dev options]\n  cargo run --locked --manifest-path xtask/Cargo.toml -- desktop-build [Tauri build options]\n  cargo run --locked --manifest-path xtask/Cargo.toml -- mobile-dev android [device] [options]\n  cargo run --locked --manifest-path xtask/Cargo.toml -- mobile-build android [target] [options]".to_string()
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
        "ONNX Runtime 的所有下载源均不可用:\n{}",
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
    download_verified(urls, expected_sha256, cache_path)
        .map_err(|error| format!("{error}\n也可使用 {environment_name} 指定经校验的本地归档。"))?;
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

    // Tauri's generic icon generator keeps the source tile background inside the
    // adaptive foreground, which produces an inset double-rounded square on
    // launchers. Android uses a dedicated transparent foreground instead.
    let source = root.join("src-tauri/android-icons/res");
    if !source.is_dir() {
        return Err(format!(
            "缺少 Android launcher 图标资源: {}",
            source.display()
        ));
    }
    let destination = project_dir.join("app/src/main/res");
    copy_directory_contents(&source, &destination)
        .map_err(|error| format!("同步 Android launcher 图标失败: {error}"))?;

    for file in [
        "mipmap-xxxhdpi/ic_launcher.png",
        "mipmap-xxxhdpi/ic_launcher_foreground.png",
        "mipmap-anydpi-v26/ic_launcher.xml",
        "values/ic_launcher_background.xml",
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

fn ensure_android_gradle_mirrors() -> Result<(), String> {
    ensure_android_gradle_mirrors_at(&repo_root()?.join("src-tauri/gen/android"))
}

fn ensure_android_gradle_mirrors_at(project: &Path) -> Result<(), String> {
    if !project.join("app/build.gradle.kts").is_file() {
        return Ok(());
    }
    let build_src = project.join("buildSrc");
    if build_src.is_dir() {
        // buildSrc 是独立构建，必须有自己的 pluginManagement 才能让
        // Kotlin DSL 插件及其依赖优先从镜像解析。
        let settings = build_src.join("settings.gradle.kts");
        if !settings.is_file() {
            fs::write(&settings, build_src_settings()).map_err(|error| {
                format!("写入 Gradle 镜像配置失败 {}: {error}", settings.display())
            })?;
        }
        rewrite_gradle_mirrors(&build_src.join("build.gradle.kts"))?;
    }
    rewrite_gradle_mirrors(&project.join("build.gradle.kts"))?;
    Ok(())
}

fn build_src_settings() -> String {
    let mirrors = gradle_mirror_lines("        ");
    format!(
        "pluginManagement {{\n    repositories {{\n{mirrors}        gradlePluginPortal()\n        google()\n        mavenCentral()\n    }}\n}}\n"
    )
}

fn rewrite_gradle_mirrors(path: &Path) -> Result<(), String> {
    if !path.is_file() {
        return Ok(());
    }
    let source = fs::read_to_string(path)
        .map_err(|error| format!("读取 Gradle 配置失败 {}: {error}", path.display()))?;
    let updated = insert_gradle_mirrors(&source);
    if updated != source {
        fs::write(path, updated)
            .map_err(|error| format!("写入 Gradle 镜像配置失败 {}: {error}", path.display()))?;
    }
    Ok(())
}

fn gradle_mirror_lines(indent: &str) -> String {
    GRADLE_MIRROR_URLS
        .iter()
        .map(|url| format!("{indent}maven {{ url = uri(\"{url}\") }}\n"))
        .collect()
}

fn insert_gradle_mirrors(source: &str) -> String {
    if source.contains("maven.aliyun.com") {
        return source.to_string();
    }
    let mut result = String::with_capacity(source.len() + 512);
    let mut in_repositories = false;
    let mut inserted = false;
    for line in source.split_inclusive('\n') {
        let body = line.strip_suffix('\n').unwrap_or(line);
        let trimmed = body.trim();
        if trimmed == "repositories {" {
            in_repositories = true;
            inserted = false;
        } else if in_repositories && trimmed == "}" {
            in_repositories = false;
        }
        if in_repositories && trimmed == "google()" && !inserted {
            let indent = &body[..body.len() - body.trim_start().len()];
            result.push_str(&gradle_mirror_lines(indent));
            inserted = true;
        }
        result.push_str(line);
    }
    result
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
    use super::{
        build_src_settings, ensure_android_gradle_mirrors_at, extract_android_ort_lib,
        insert_gradle_mirrors, mobile_tauri_arguments,
        ort_android::{
            android_abi_for_rust_target, android_abi_for_tauri_target, sync_android_jni_lib,
        },
    };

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

    #[test]
    fn android_ort_abis_cover_every_release_target() {
        for (tauri, rust, abi) in [
            ("aarch64", "aarch64-linux-android", "arm64-v8a"),
            ("armv7", "armv7-linux-androideabi", "armeabi-v7a"),
            ("x86_64", "x86_64-linux-android", "x86_64"),
            ("i686", "i686-linux-android", "x86"),
        ] {
            assert_eq!(android_abi_for_tauri_target(tauri), Some(abi));
            assert_eq!(android_abi_for_rust_target(rust), Some(abi));
        }
        assert_eq!(android_abi_for_tauri_target("riscv64"), None);
        assert_eq!(android_abi_for_rust_target("riscv64-linux-android"), None);
    }

    #[test]
    fn extracts_android_ort_library_from_aar() {
        use std::io::Write;

        let root =
            std::env::temp_dir().join(format!("epub-tool-ort-extract-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let archive = root.join("test.aar");
        {
            let file = std::fs::File::create(&archive).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            let options = zip::write::SimpleFileOptions::default();
            zip.start_file("jni/x86_64/libonnxruntime.so", options)
                .unwrap();
            zip.write_all(b"fake-onnxruntime").unwrap();
            zip.finish().unwrap();
        }
        let destination = root.join("lib/x86_64/libonnxruntime.so");
        extract_android_ort_lib(&archive, "x86_64", &destination).unwrap();
        assert_eq!(std::fs::read(&destination).unwrap(), b"fake-onnxruntime");
        assert!(extract_android_ort_lib(
            &archive,
            "arm64-v8a",
            &root.join("lib/arm64-v8a/libonnxruntime.so")
        )
        .is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn syncs_android_ort_library_only_after_android_project_exists() {
        let root =
            std::env::temp_dir().join(format!("epub-tool-ort-jnilibs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let library = root.join("cache/libonnxruntime.so");
        std::fs::create_dir_all(library.parent().unwrap()).unwrap();
        std::fs::write(&library, b"fake-so").unwrap();

        assert!(!sync_android_jni_lib(&root, &library, "x86_64").unwrap());
        std::fs::create_dir_all(root.join("gen/android/app/src/main")).unwrap();
        assert!(sync_android_jni_lib(&root, &library, "x86_64").unwrap());
        assert_eq!(
            std::fs::read(root.join("gen/android/app/src/main/jniLibs/x86_64/libonnxruntime.so"))
                .unwrap(),
            b"fake-so"
        );
        assert!(sync_android_jni_lib(&root, &library, "x86_64").unwrap());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn inserts_gradle_mirrors_before_google_repositories() {
        let source = "buildscript {\n    repositories {\n        google()\n        mavenCentral()\n    }\n}\n\nallprojects {\n    repositories {\n        google()\n        mavenCentral()\n    }\n}\n";
        let updated = insert_gradle_mirrors(source);
        assert!(
            updated.contains("maven { url = uri(\"https://maven.aliyun.com/repository/google\") }")
        );
        assert!(updated.contains("\n        google()"));
        assert_eq!(insert_gradle_mirrors(&updated), updated);
        assert_eq!(
            insert_gradle_mirrors("include ':app'\n"),
            "include ':app'\n"
        );
    }

    #[test]
    fn patches_generated_android_gradle_project_with_mirrors() {
        let root =
            std::env::temp_dir().join(format!("epub-tool-gradle-mirrors-{}", std::process::id()));
        let project = root.join("gen/android");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(project.join("app")).unwrap();
        std::fs::create_dir_all(project.join("buildSrc")).unwrap();
        std::fs::write(project.join("app/build.gradle.kts"), "// app\n").unwrap();
        std::fs::write(
            project.join("build.gradle.kts"),
            "buildscript {\n    repositories {\n        google()\n        mavenCentral()\n    }\n}\n",
        )
        .unwrap();
        std::fs::write(
            project.join("buildSrc/build.gradle.kts"),
            "repositories {\n    google()\n    mavenCentral()\n}\n",
        )
        .unwrap();

        ensure_android_gradle_mirrors_at(&project).unwrap();
        let root_build = std::fs::read_to_string(project.join("build.gradle.kts")).unwrap();
        let build_src = std::fs::read_to_string(project.join("buildSrc/build.gradle.kts")).unwrap();
        let settings =
            std::fs::read_to_string(project.join("buildSrc/settings.gradle.kts")).unwrap();
        assert!(root_build.contains("maven.aliyun.com/repository/google"));
        assert!(build_src.contains("maven.aliyun.com/repository/google"));
        assert!(settings.starts_with("pluginManagement {\n"));
        assert!(settings.contains("gradlePluginPortal()"));
        assert!(settings.contains("maven-central.storage-download.googleapis.com"));

        ensure_android_gradle_mirrors_at(&project).unwrap();
        assert_eq!(
            std::fs::read_to_string(project.join("build.gradle.kts")).unwrap(),
            root_build
        );
        assert_eq!(
            std::fs::read_to_string(project.join("buildSrc/build.gradle.kts")).unwrap(),
            build_src
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn build_src_settings_prioritizes_mirrored_plugin_repositories() {
        let settings = build_src_settings();
        assert!(settings.starts_with("pluginManagement {\n"));
        assert!(settings.contains("        gradlePluginPortal()\n"));
        assert!(settings.contains("https://maven.aliyun.com/repository/gradle-plugin"));
        assert!(settings.contains("https://maven-central.storage-download.googleapis.com/maven2/"));
    }
}
