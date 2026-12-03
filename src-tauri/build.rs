use std::path::PathBuf;

#[allow(dead_code)]
mod ort_android {
    include!("build-support/ort_android.rs");
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-env-changed=EPUB_TOOL_DEFAULT_OCR_MODEL_NAME");
    let protoc = protoc_bin_vendored::protoc_bin_path()?;
    // SAFETY: Cargo invokes this build script before compiling this crate, so
    // changing PROTOC cannot race with application code.
    unsafe { std::env::set_var("PROTOC", protoc) };

    println!("cargo:rerun-if-changed=../proto/epub_tool/v1/engine.proto");
    let descriptor_path = PathBuf::from(std::env::var("OUT_DIR")?).join("engine_descriptor.bin");
    let mut config = prost_build::Config::new();
    config.file_descriptor_set_path(&descriptor_path);
    config.compile_protos(&["../proto/epub_tool/v1/engine.proto"], &["../proto"])?;
    pbjson_build::Builder::new()
        .register_descriptors(&std::fs::read(descriptor_path)?)?
        .emit_fields()
        .build(&[".epub_tool.v1"])?;
    configure_android_onnxruntime()?;
    tauri_build::build();
    Ok(())
}

/// Android 使用微软官方 AAR 中的 `libonnxruntime.so`。`ort-sys` 的
/// `disable-linking` 由 `epub_tool_core` 的 Android 目标依赖打开，这里按
/// 当前 `TARGET` 补齐链接参数，并把运行库同步进 `jniLibs` 供 APK 打包。
fn configure_android_onnxruntime() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("android") {
        return Ok(());
    }
    let target = std::env::var("TARGET")?;
    let Some(abi) = ort_android::android_abi_for_rust_target(&target) else {
        println!("cargo::error=不支持的 Android 目标: {target}");
        return Ok(());
    };
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR")?);
    let library = manifest_dir.join(ort_android::android_ort_lib_relative_path(abi));
    if !library.is_file() {
        println!(
            "cargo::error=缺少 Android ONNX Runtime 原生库: {}",
            library.display()
        );
        println!(
            "cargo::error= | 先运行 `npm run tauri:android:prepare`（或 `cargo run --locked --manifest-path xtask/Cargo.toml -- prepare-android-ort`）"
        );
        println!(
            "cargo::error= | `npm run tauri:android:build` 与 `npm run tauri:android:dev` 会自动准备该文件"
        );
        return Ok(());
    }
    let lib_dir = library
        .parent()
        .ok_or("Android ONNX Runtime 原生库缺少父目录")?;
    println!("cargo:rustc-link-search=native={}", lib_dir.display());
    println!("cargo:rustc-link-lib=dylib=onnxruntime");
    println!("cargo:rerun-if-changed={}", library.display());

    if !ort_android::sync_android_jni_lib(&manifest_dir, &library, abi)? {
        // 尚未执行 `tauri android init` 时仍允许 `cargo build` 完成链接，
        // 但不会凭空创建 Android 工程目录。
        println!("cargo:warning=Android 原生工程尚未初始化，跳过 jniLibs 同步");
    }
    Ok(())
}
