# epub_tool_core

`epub_tool_core` 是 Epub Tool 桌面端与 Android 端共用的、平台无关的 EPUB 处理引擎。

该 crate 提供类型化任务契约和执行 API，不依赖 Tauri、Android API、protobuf、UI 状态或平台特定路径。

核心与[桌面及 Android 应用](../README.md)在同一仓库中维护，应用通过 Cargo `path` 依赖使用本 crate。

## API 边界

应用通过 `TaskSpec` 构造任务、通过 `EngineConfig` 提供由平台负责的路径，并通过 `TaskReporter` 接收进度：

```rust
let result = epub_tool_core::run(spec, config, reporter)?;
```

嵌入应用负责定位并传入 OpenCC 资源、OCR 模型目录、日志路径和全部平台文件权限。

## 功能特性

`font` 是默认启用的 Cargo 特性。桌面和 Android 应用都显式启用该特性，支持字体扫描、字体加密和 OCR 字体解密。

单独使用本 crate 时，如无需字体扫描和加解密，可设置 `default-features = false` 并省略 `font`，以免引入 ONNX Runtime 依赖。

## 开发

在本目录运行：

```bash
cargo fmt --all -- --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked --no-default-features
cargo test --locked --all-features
```

在 macOS 上，启用 `font` 的命令需要通过 `ORT_LIB_PATH` 提供兼容的 ONNX Runtime。仓库根目录的
`npm run build:verify-ocr-model` 命令会准备 macOS 静态库，并使用本 crate 的公开 OCR 校验 API 验证打包模型。详见[本地开发指南](../assets/docs/development/LOCAL_DEVELOPMENT.md)。
