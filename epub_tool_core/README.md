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

## 核心代码组织

`src/lib.rs` 提供对外入口。`task.rs` 定义任务请求、事件和结果，`book.rs` 集中定义书籍、章节、元数据、漫画和读书请求，`typeset.rs` 定义简排参数及预览数据。调用方仍从 `epub_tool_core::typeset` 导入 `Book`、`Chapter`、`MetadataEntry` 和 `ReadBookRequest`，从 crate 根导入 `ComicBook` 和 `ComicPage`。

在 `src/backend/` 中，按改动的职责选择入口。

| 入口 | 职责 |
| --- | --- |
| `mod.rs` | 定义 `EpubTask`、`TaskUpdate` 和 `TaskOutcome`，通过 `task_for` 注册任务。将 `read_book` 的 OPF 编辑请求直接交给元数据模块，其余请求交给简排导入模块。 |
| `runner.rs` | 检查任务支持情况，管理批次路径、工作区生命周期、事件顺序、进度、日志与输出发布。 |
| `epub/` | `workspace` 管理 ZIP 成员与临时存储，`paths` 解析包内路径，`references` 在资源改名后同步正文、样式和 OPF 引用。`cover` 识别并读取封面，`metadata` 解析和更新 OPF，`package` 为简排和漫画写入 OPF 与容器声明。 |
| `rewrite/` | `RewriteMode` 实现重排和文件名混淆、还原。整书资源重排、清单解析与未列入清单的资源检查都留在这里。 |
| `image/` | `task` 负责图片压缩及格式转换的处理策略，`encode` 提供图片编码，漫画制作也复用其中的 JPEG 编码。 |
| `font/` | `font_style` 通过 Stylo 计算样式，`plan` 提供共享的 `FontEncryptionPlan`。扫描、加密、解密和简排字体子集使用同一套字符分配逻辑。 |
| `typeset/`、`comic.rs`、`edit_metadata.rs`、`chinese_convert.rs` | 分别负责简排、漫画制作、元数据与封面编辑、简繁转换的任务流程。 |

跨任务复用时，把共同操作放到对应领域模块，通过模块入口提供给调用方。比如更换封面和图片转码都可能改变资源路径，两者各自决定新文件名，再调用 `epub::rewrite_references` 更新引用。仅查询封面或元数据时使用 `EpubWorkspace::open_lazy`，按需读取成员。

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
