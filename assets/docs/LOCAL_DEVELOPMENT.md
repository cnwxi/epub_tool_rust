# 本地开发

应用由 Vue 前端、Tauri 壳层、统一 Rust EPUB 核心和 Rust `xtask` 维护工具组成。日常开发、测试、构建与打包只需要 Node.js、Rust 及目标平台工具链。

核心源码位于本仓库的 `epub_tool_core/`，应用通过 Cargo `path` 依赖直接使用当前检出的源码。核心和应用的配套改动可在同一个分支验证和提交。

## 前置依赖

| 依赖 | 用途 | 验证命令 |
| --- | --- | --- |
| Node.js（版本见 `.nvmrc`） | 前端和 Tauri CLI | `node --version` |
| npm | 安装依赖和运行脚本 | `npm --version` |
| Rust stable / Cargo | 业务核心、Tauri、xtask | `rustc --version`、`cargo --version` |

### macOS

桌面构建至少需要 Apple Command Line Tools：

```bash
xcode-select --install
```


### Windows

使用原生 PowerShell 或 Windows Terminal：

1. 安装 Visual Studio Build Tools 的 **Desktop development with C++**。
2. 安装 WebView2 Runtime。
3. 通过 Rustup 安装 `stable-msvc`。

### Linux

Debian/Ubuntu 示例：

```bash
sudo apt update
sudo apt install libwebkit2gtk-4.1-dev build-essential curl wget file \
  libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev patchelf
```

其他发行版按 Tauri 2 对应平台前置依赖安装。

### Android

安装 JDK 17、Android SDK、NDK 和 Rustup。CI 使用 Android platform 36、build-tools 35.0.0、NDK 29.0.14206865。设置 `JAVA_HOME`、`ANDROID_HOME` 与 `NDK_HOME` 指向对应安装目录。

```bash
rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android i686-linux-android
```

## 安装依赖

```bash
npm ci
npm --prefix frontend ci
```

## 启动与调试

完整桌面开发环境：

```bash
npm run tauri:dev
```

启动顺序是：校验内置 ONNX OCR 模型、启动 Vite、启动 Tauri。桌面任务路径一致：

```text
Vue -> Tauri IPC -> spawn_blocking -> in-process EngineRuntime -> epub_tool_core
```

仅调试前端时：

```bash
npm run dev
```

此模式没有 Tauri Runtime，不能执行 EPUB 任务。

## 验证

```bash
# 格式
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo fmt --manifest-path epub_tool_core/Cargo.toml -- --check
cargo fmt --manifest-path xtask/Cargo.toml -- --check

# 单元和集成测试
cargo test --locked --manifest-path src-tauri/Cargo.toml
cargo test --locked --manifest-path epub_tool_core/Cargo.toml
cargo test --locked --manifest-path epub_tool_core/Cargo.toml --no-default-features
cargo test --locked --manifest-path xtask/Cargo.toml

# 静态检查
cargo clippy --locked --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo clippy --locked --manifest-path xtask/Cargo.toml --all-targets -- -D warnings

# wire contract 与前端
npm run protocol:check
npm run build

# 使用真实 Rust ONNX Runtime session 校验模型输入、输出和字典维度
npm run build:verify-ocr-model
```

`epub_tool_core/tests/core_regression.rs` 使用运行时生成的 EPUB 测试样本覆盖输出后缀、跳过行为、文件名加解密往返、未登记文件保留、简繁转换和任务事件/结果。

### 真实 EPUB 全任务回归

`epub_tool_core/tests/real_epub_task_matrix.rs` 固定执行一本真实 EPUB 的 EPUB 加密/解密与字体加密/OCR 解密，并校验：

- EPUB 解密后的成员数、XHTML 可见文本与非文本资产哈希多重集；
- 文件解密不产生 OCR 复核标记；
- 字体解密状态、耗时、剩余密文字符与复核标记数量。

```bash
EPUB_TOOL_REAL_EPUB="test/20230418《ePub指南——从入门到放弃》编著：赤霓（第2版）.epub" \
ORT_LIB_PATH="$PWD/src-tauri/.desktop-runtime/onnxruntime-c-1.24.3/macos-static" \
cargo test --release --locked --manifest-path epub_tool_core/Cargo.toml \
  --test real_epub_task_matrix -- --ignored --nocapture
```

默认使用仓库内置 int8 模型；可通过 `EPUB_TOOL_OCR_MODEL_DIR` 指向 float 模型。`EPUB_TOOL_REAL_SKIP_FONT=1` 只跑 EPUB 加密/解密，`EPUB_TOOL_REAL_KEEP_TEMP=1` 保留输出目录用于检查。

## 桌面构建

```bash
npm run build:bundle-assets
npm run tauri:build
```

`build:bundle-assets` 构建前端并验证 OCR 模型。安装包携带前端、进程内 Rust 核心、OCR 模型和 OpenCC 词典。

## Cargo 排查

清理本仓库 Rust 本地编译产物时，在仓库根目录运行：

```bash
cargo clean --manifest-path src-tauri/Cargo.toml
cargo clean --manifest-path epub_tool_core/Cargo.toml
cargo clean --manifest-path xtask/Cargo.toml
```

每条命令会清理对应项目的 `target/` 构建产物。下次构建需要重新编译，但 Cargo 已下载的 crate 缓存会保留。只需清理应用构建缓存时，运行第一条即可。

若 Tauri 提示找不到 Cargo，在同一终端确认：

```bash
cargo --version
```

使用 Rustup 时重新加载其环境，或重新打开终端/IDE。桌面打包失败时需确认对应平台的 Tauri 系统依赖已安装；宿主测试不能代替目标系统上的启动和任务回归。

## Android 开发与验证

所有命令在应用仓库根目录运行，不需要原 Android 仓库。

```bash
npm run tauri:android:init
npm run tauri:android:dev
# 指定设备时使用设备名；dev 没有 --target 参数
npm run tauri:android:dev -- "Pixel 8" --no-watch
npm run tauri:android:build -- aarch64 --split-per-abi --apk --ci
npm run build:mobile-assets
npm run build:verify-ocr-model:int8
# mobile-build / mobile-dev 会自动执行；单独准备四个 ABI 的 ONNX Runtime
npm run tauri:android:prepare
cargo tree --locked --manifest-path src-tauri/Cargo.toml --target aarch64-linux-android -e features
```

Android overlay 使用移动前端构建，并启用 core 的 `font` feature 与 int8 OCR 模型。依赖树应包含 `ort` 及字体依赖，并带有 `nnapi`/`xnnpack` feature；四个 ABI 的 ONNX Runtime 来自项目依赖预发布托管的官方 AAR（`src-tauri/.android-runtime/`），由 `src-tauri/build.rs` 按 `TARGET` 链接并写入 `jniLibs`，不再使用 `ort-sys` 的 Android 预编译下载。`xtask` 还会为生成的 Gradle 工程注入 Google Maven Central 与阿里云镜像，避免 CI 访问 Maven Central 时被 429 阻断 APK 组装。首次启动会把 int8 模型和 OpenCC 资源复制到应用数据目录。在 Android Studio 里直接构建前先运行 `npm run tauri:android:prepare`，否则构建脚本会提示缺少 `libonnxruntime.so`。真机验证文件选择/外部打开、批量处理、元数据编辑和可选封面替换、简繁转换、字体扫描/加密/OCR 解密、NNAPI/XNNPACK 与 CPU 回退、默认保存到 `Download/EpubTool`（含 Android 9 及以下的存储权限授予与拒绝）、按任务更换目录及重启后沿用、恢复默认、授权失效后重新选择、同名输出和写入失败后重试。确认目录扫描与路径打开入口不可用。

macOS 直接运行 Cargo 测试或 Clippy 时，先运行 `npm run build:verify-ocr-model` 准备静态库，再设置 `ORT_LIB_PATH="$PWD/src-tauri/.desktop-runtime/onnxruntime-c-1.24.3/macos-static"`。
