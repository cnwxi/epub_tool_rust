// Android ONNX Runtime 预编译库的来源、ABI 映射与缓存路径。
//
// 该文件由 `src-tauri/build.rs` 与 `xtask` 共同 `include!`，只能包含
// 纯常量与纯函数，不能依赖 xtask 或应用自身的 crate。
//
// 版本必须与 `epub_tool_core/Cargo.toml` 中 `ort` 的 API 级别保持一致：
// `ort 2.0.0-rc.12` 请求 `GetApi(24)`，因此这里固定使用 ORT 1.24.3。
// `ort-sys` 自带的 Android 预编译包只覆盖 `aarch64-linux-android`，
// 所以四个 ABI 统一改用微软官方 AAR 中的 `libonnxruntime.so`。

use std::{
    fs,
    path::{Path, PathBuf},
};

pub const ORT_ANDROID_VERSION: &str = "1.24.3";

pub const ORT_ANDROID_SHA256: &str =
    "67397e4a970e75617f765d2015ceaf911917e1d822276cfb5792744e8085cbce";

pub const ORT_ANDROID_RELEASE_TAG: &str = "deps-onnxruntime-android-1.24.3";
pub const ORT_ANDROID_ASSET_NAME: &str = "onnxruntime-android-1.24.3.aar";

// 依赖文件只从项目自己的 GitHub prerelease 下载，避免 Maven Central 对
// CI 共享出口 IP 的 429 限流。预发布 tag 与资产名必须和上面的常量一致。
pub const ORT_ANDROID_URLS: &[&str] = &[
    "https://github.com/cnwxi/epub_tool_rust/releases/download/deps-onnxruntime-android-1.24.3/onnxruntime-android-1.24.3.aar",
];

// (Rust target triple, Android ABI, Tauri CLI target)
pub const ORT_ANDROID_ABIS: &[(&str, &str, &str)] = &[
    ("aarch64-linux-android", "arm64-v8a", "aarch64"),
    ("armv7-linux-androideabi", "armeabi-v7a", "armv7"),
    ("x86_64-linux-android", "x86_64", "x86_64"),
    ("i686-linux-android", "x86", "i686"),
];

pub fn android_abi_for_rust_target(target: &str) -> Option<&'static str> {
    ORT_ANDROID_ABIS
        .iter()
        .find(|(rust_target, _, _)| *rust_target == target)
        .map(|(_, abi, _)| *abi)
}

pub fn android_abi_for_tauri_target(target: &str) -> Option<&'static str> {
    ORT_ANDROID_ABIS
        .iter()
        .find(|(_, _, tauri_target)| *tauri_target == target)
        .map(|(_, abi, _)| *abi)
}

pub fn android_abi_list() -> impl Iterator<Item = &'static str> {
    ORT_ANDROID_ABIS.iter().map(|(_, abi, _)| *abi)
}

pub fn android_ort_archive_relative_path() -> PathBuf {
    PathBuf::from(".android-runtime")
        .join("archives")
        .join(format!("onnxruntime-android-{ORT_ANDROID_VERSION}.aar"))
}

pub fn android_ort_lib_relative_path(abi: &str) -> PathBuf {
    PathBuf::from(".android-runtime")
        .join(format!("onnxruntime-android-{ORT_ANDROID_VERSION}"))
        .join(abi)
        .join("libonnxruntime.so")
}

pub fn android_jni_lib_relative_path(abi: &str) -> PathBuf {
    PathBuf::from("gen/android/app/src/main/jniLibs")
        .join(abi)
        .join("libonnxruntime.so")
}

/// 把当前 ABI 的 `libonnxruntime.so` 同步进已初始化的 Tauri Android 工程。
/// 返回 `false` 表示 `gen/android` 尚未生成，调用方可跳过而不是创建目录。
pub fn sync_android_jni_lib(
    manifest_dir: &Path,
    library: &Path,
    abi: &str,
) -> std::io::Result<bool> {
    let android_project = manifest_dir.join("gen/android/app/src/main");
    if !android_project.is_dir() {
        return Ok(false);
    }
    let destination = manifest_dir.join(android_jni_lib_relative_path(abi));
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent)?;
    }
    if fs::metadata(&destination).ok().map(|value| value.len())
        == fs::metadata(library).ok().map(|value| value.len())
    {
        return Ok(true);
    }
    fs::copy(library, &destination)?;
    Ok(true)
}
