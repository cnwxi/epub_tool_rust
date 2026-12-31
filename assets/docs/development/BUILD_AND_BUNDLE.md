# 构建、打包与发布

## 构建组成

应用由 Vue 前端、Tauri 壳层、统一 Rust EPUB 核心和运行资源组成：

- Windows、macOS、Linux、Android 都将同一 Rust 核心链接进应用进程；
- 核心源码随应用仓库检出，由 Cargo `path` 依赖接入，无需核心仓库或发布 tag；
- 桌面携带 float `PP-OCRv6_small_rec_onnx` 与 OpenCC 词典；Android 携带 int8 `PP-OCRv6_small_rec_int8_onnx` 与 OpenCC 词典；
- Protobuf 只用于 Tauri IPC，业务核心使用类型化 `TaskSpec`、`TaskOptions`、`TaskEvent`、`TaskResult`。

## 桌面构建

```bash
npm ci
npm --prefix frontend ci
npm run build:bundle-assets
npm run tauri:build
```

桌面 `beforeBuildCommand` 会执行 `build:bundle-assets`：

1. 构建 Vue 前端；
2. 以真实 Rust ONNX Runtime session 校验 OCR 模型；
3. 由 Tauri 生成包含 Rust 核心的目标平台 bundle；macOS 会先准备官方 ONNX Runtime xcframework 并静态链接其通用切片，因此 Intel 与 Apple Silicon 都不依赖 `ort-sys` 的预编译下载。

发布 workflow 的桌面矩阵：

| 平台 | 架构 | Bundle |
| --- | --- | --- |
| Linux | x64、arm64 | deb、rpm |
| Windows | x64、arm64 | NSIS |
| macOS | x64、arm64 | app、DMG |

当前 macOS 配置使用 ad-hoc identity，Windows 安装包也未配置生产证书。CI 能验证构建和打包；正式代码签名、公证和信誉链需要仓库外凭据。

## macOS ONNX Runtime

macOS 使用官方 ONNX Runtime `1.24.3` xcframework 的 `macos-arm64_x86_64` 切片。归档由项目的依赖预发布 [`deps-onnxruntime-c-1.24.3`](https://github.com/cnwxi/epub_tool_rust/releases/tag/deps-onnxruntime-c-1.24.3) 托管：该 Release 保存未修改的上游文件，标为预发布，不作为应用的 Latest Release。`xtask` 只从该预发布下载，校验 SHA-256（`b7eedc45932bac758ffd057cac0feb3f682269e47750b159e4c865145cbf0a8e`），提取 macOS framework，并生成供 `ort-sys` 使用的静态库目录。缓存位于已忽略的 `src-tauri/.desktop-runtime/`；离线时可用 `EPUB_TOOL_ORT_MACOS_ARCHIVE` 指向同一归档，本地归档也须通过同一校验。

## Android ONNX Runtime

Android 使用 Maven Central 上微软官方 `com.microsoft.onnxruntime:onnxruntime-android:1.24.3` AAR 中四个 ABI 的 `libonnxruntime.so`。`ort-sys` 自带的 Android 预编译包只覆盖 `aarch64-linux-android`，因此四个 ABI 统一改为链接 AAR：

```bash
# 可选；mobile-build / mobile-dev 会自动执行
npm run tauri:android:prepare
# 只准备指定 ABI
cargo run --locked --manifest-path xtask/Cargo.toml -- prepare-android-ort armv7 x86_64
```

`xtask` 只从项目的依赖预发布 [`deps-onnxruntime-android-1.24.3`](https://github.com/cnwxi/epub_tool_rust/releases/tag/deps-onnxruntime-android-1.24.3) 下载 AAR，校验 SHA-256（`67397e4a970e75617f765d2015ceaf911917e1d822276cfb5792744e8085cbce`），再按 ABI 提取到已忽略的 `src-tauri/.android-runtime/`；离线时可用 `EPUB_TOOL_ORT_ANDROID_ARCHIVE` 指向同一归档，同样必须通过 SHA-256 校验。`src-tauri/build.rs` 根据 Cargo 的 `TARGET` 输出 `-lonnxruntime` 链接参数，并把运行库同步到 `gen/android/app/src/main/jniLibs/<abi>/`。该 AAR 带 NNAPI 与 XNNPACK、静态链接 libc++，且满足 16KB 页对齐。

`gen/android` 由 `tauri android init` 生成且不提交。`xtask` 会在每次 Android 构建前检查生成工程，为 `buildSrc` 补上带 `pluginManagement` 的 `settings.gradle.kts`，并在根 `build.gradle.kts` 与 `buildSrc/build.gradle.kts` 的 repositories 里优先加入 Google Maven Central 镜像和阿里云镜像。这样 GitHub Actions 的共享出口 IP 访问 Maven Central 被 429 时，Kotlin/AGP 依赖仍能从镜像解析，不会在 APK 组装阶段失败。

### 依赖归档发布

macOS 与 Android 的 ONNX Runtime 归档都托管在本项目的 prerelease，构建链路只读这些预发布，不再访问上游 CDN 或 Maven Central。

| Release tag | 资产 | 用途 |
| --- | --- | --- |
| `deps-onnxruntime-c-1.24.3` | `pod-archive-onnxruntime-c-1.24.3.zip` | macOS 静态链接 |
| `deps-onnxruntime-android-1.24.3` | `onnxruntime-android-1.24.3.aar` | Android 四个 ABI |

两个资产均来自上游未修改文件，并在 `xtask` 中固定 SHA-256。更新或恢复资产时，先用同一 SHA-256 校验本地缓存（或从上游下载未修改文件），再覆盖上传：

```bash
gh release upload deps-onnxruntime-android-1.24.3 \
  src-tauri/.android-runtime/archives/onnxruntime-android-1.24.3.aar --clobber
gh release upload deps-onnxruntime-c-1.24.3 \
  src-tauri/.desktop-runtime/archives/onnxruntime-c-1.24.3.zip --clobber
```

首次引导或资产缺失时，`npm run tauri:android:prepare` 会明确提示缺少 prerelease 资产；`EPUB_TOOL_ORT_ANDROID_ARCHIVE` / `EPUB_TOOL_ORT_MACOS_ARCHIVE` 可指向本地归档。更新依赖版本时，需要同步修改 `xtask` 中的 URL、SHA-256 与 prerelease tag/资产名。

## 质量门槛

提交前应执行以下检查（发布 workflow 的打包成功不替代这些检查）：

```bash
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo fmt --manifest-path epub_tool_core/Cargo.toml -- --check
cargo fmt --manifest-path xtask/Cargo.toml -- --check
cargo test --locked --manifest-path src-tauri/Cargo.toml
cargo test --locked --manifest-path epub_tool_core/Cargo.toml
cargo test --locked --manifest-path epub_tool_core/Cargo.toml --no-default-features
cargo test --locked --manifest-path xtask/Cargo.toml
cargo clippy --locked --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo clippy --locked --manifest-path xtask/Cargo.toml --all-targets -- -D warnings
npm run protocol:check
npm run build
npm run build:verify-ocr-model
```

安装包还应在目标系统上做启动、任务执行、输出、日志和真实 EPUB 回归。

## 版本与 Release

版本唯一来源是 `src-tauri/Cargo.toml` 的 `package.version`，Vite、Tauri 与 Release workflow 均读取该值。版本采用“年.月.日”形式，同日修订可加 `-1`、`-2` 后缀。

每次修改版本号时，更新以下字段并保持一致：`src-tauri/Cargo.toml` 的 `[package] version`、`src-tauri/tauri.conf.json` 根级 `version`，以及 `src-tauri/Cargo.lock` 中 `epub_tool_newui` 包的 `version`（可通过 Cargo 命令刷新）。同时在 `assets/docs/changelog/CHANGELOGYY.md` 新增对应版本标题（格式为 `### 年.月.日`）和变更记录；`YY` 取版本号第一段，例如 `26.12.31` 写入 `CHANGELOG26.md`。Android 的 `versionName` 使用 Tauri 配置中的根级 `version`，因此不能只修改 Cargo 版本。

尚未随安装包发布的改动先记在最新年度文件顶部的「未发布」下。准备发版时，将本次包含的条目移到对应版本号下，并把「未发布」重置为「暂无待发布更新。」占位；每个版本以 5～10 个重点为目标，合并同一功能的多次修改，开发说明要写清实现变化、原因、关键标识符和影响范围，必要时补充迁移步骤、兼容性与验证结果，更完整的推导和设计资料可另见专项文档。

应用更新日志按年份独立保存，不再维护汇总文件，也不移动已发布版本。新一年度的第一个版本创建 `assets/docs/changelog/CHANGELOGYY.md`；如果「未发布」条目还在上一年度文件中，此时只迁移这部分未发布条目，已经发布的版本区块不跨文件移动、不改写、不重复收录。涉及共享核心接口的迁移说明写在应用日志的开发说明中。

CI 生成发布正文时按版本号第一段直接读取 `assets/docs/changelog/CHANGELOGYY.md`，从对应版本标题提取到下一个 Markdown 标题为止；文件或版本缺失时终止发布。

GitHub Release 发布 Windows、macOS 和 Linux 桌面安装包。

## Android 与统一发布

Android 的 `versionName` 来自 Tauri 配置根字段 `version`。它不会像部分桌面元数据一样回退到 Cargo 版本，因此每次发版必须同步修改 `src-tauri/tauri.conf.json` 和 `src-tauri/Cargo.toml`；CI 会在 APK 校验前拒绝两者不一致。

```bash
npm run tauri -- android init --ci --skip-targets-install
cargo run --locked --manifest-path xtask/Cargo.toml -- mobile-build android aarch64 --split-per-abi --apk --ci
```

`xtask` 初始化生成工程并同步 launcher 图标，`tauri.android.conf.json` 选择移动资源构建。基础配置包含 OpenCC；Android overlay 额外打包 int8 OCR 模型，各桌面 overlay 打包 float OCR 模型。Android 的 ONNX Runtime 使用官方 AAR 中四个 ABI 的 `libonnxruntime.so`：`xtask` 下载并校验 AAR，`src-tauri/build.rs` 按当前 `TARGET` 输出链接参数并同步到 `gen/android/app/src/main/jniLibs/<abi>/`（见「Android ONNX Runtime」）。打包后可在 APK 的 `lib/<abi>/` 下确认 `libonnxruntime.so`。Tauri 的 `macos-private-api` feature 与配置保持一致，仅在 macOS 上生效。

Android 构建前可单独校验移动模型：

```bash
npm run build:verify-ocr-model:int8
```

该命令在宿主机使用相同 ONNX Runtime 校验 int8 模型的输入输出形状与类别数。已在 Android 16 arm64 模拟器验证：debug APK 可安装启动并将 int8 模型解包到 `runtime-resources/ocr-models/`；独立 OCR 冒烟程序分别走 NNAPI、XNNPACK 和 CPU 三条路径完成字体加密→OCR 解密，三者的失败标记数与可见文本一致。仍建议在真实设备上补一次同类回归。

根目录 `.github/workflows/build.yml` 同时构建桌面矩阵和 Android 四 ABI：`aarch64`、`armv7`、`x86_64`、`i686`。发布 job 等待所有平台成功后汇总同一 release 的资产。

Android release 必须使用同一个长期保存的 keystore，否则 Android 会拒绝覆盖安装旧版本。首次生成 keystore（文件只生成一次，务必离线备份）：

```bash
keytool -genkeypair -v -keystore android-release.keystore \
  -storepass '<store-password>' -keypass '<key-password>' \
  -alias '<key-alias>' -keyalg RSA -keysize 2048 -validity 36500 \
  -dname 'CN=Epub Tool, OU=Development, O=cnwxi, C=CN'
base64 < android-release.keystore | tr -d '\n'
```

将输出和三个密码/别名配置为统一仓库的 `ANDROID_KEYSTORE_BASE64`、`ANDROID_KEYSTORE_PASSWORD`、`ANDROID_KEY_ALIAS`、`ANDROID_KEY_PASSWORD` secrets。CI 未配置这些 secrets 时会直接失败，不再生成临时签名 APK。APK 位于 `src-tauri/gen/android/app/build/outputs/apk/`；初始化目录和构建缓存均不提交。

## Homebrew Tap 更新

正式 `latest` 发布后，workflow 会更新 [`cnwxi/homebrew-tap`](https://github.com/cnwxi/homebrew-tap) 中的 `epub-tool-newui` cask。该步骤需要仓库 secret `HOMEBREW_TAP_TOKEN`：

1. 创建 fine-grained PAT，仓库选 `cnwxi/homebrew-tap`，权限至少 `Contents: Read and write`；
2. 把 PAT 加到 `cnwxi/epub_tool_rust` 的 repository secret，名称必须是 `HOMEBREW_TAP_TOKEN`。

未配置该 secret 时，发布 job 会跳过 tap 更新并给出 warning，不会再把空 token 传给 `actions/checkout`。手动补更可运行 `Update Homebrew Tap` workflow。`GITHUB_TOKEN` 不能向另一个仓库推送。
