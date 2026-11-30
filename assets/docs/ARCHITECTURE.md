# 架构

## 目标状态

Epub Tool 的所有任务运行于一个平台无关 Rust 业务核心。Tauri 只负责权限、资源定位、平台文件操作和 IPC：

```text
Vue / TypeScript
  -> Protobuf JSON IPC
  -> Tauri commands + engine_adapter
  -> typed TaskSpec
  -> in-process EngineRuntime (spawn_blocking)
  -> epub_tool_core::run
  -> typed TaskEvent + TaskResult
```

所有平台使用同一个进程内运行时，不启动任务子进程。Tauri 异步命令通过阻塞线程池调用业务核心，避免长任务阻塞 UI 事件循环。

## 平台边界

桌面与 Android 使用唯一 `frontend/src/App.vue` 入口、protobuf 协议、命令适配器和任务引擎。`runtime/files.rs` 定义 `PlatformFiles`，按目标系统编译 `desktop_files.rs` 或 `android_files.rs`。Android 先将系统 URI 暂存到独立的应用缓存目录，保留文件名与任务后缀，读取失败时清理本次半成品，再把普通文件路径传入核心；结果通过系统保存对话框导出。外部打开事件排队后由前端读取。

能力查询控制目录选择、扫描、路径打开和字体入口。桌面启用 core 的 `font` feature；Android 不链接字体/OCR，OpenCC 从 APK 资源提取至应用数据目录。设置和历史使用同一持久化服务，Android 文件位于应用沙箱。核心保留独立的 crate 和类型化接口，应用通过 Cargo `path` 使用同仓库的 `epub_tool_core/` 源码，不需要单独检出或发布核心。

## 核心 contract

`epub_tool_core::task` 定义：

- `TaskType`
- `TaskOptions` 及其类型化 option structs
- `TaskSpec`
- `TaskEvent`
- `TaskResult` / `TaskSummary` / `FileIssue`

`proto/epub_tool/v1/engine.proto` 保留跨前端 IPC 的 wire contract。`engine_adapter` 在边界一次性转换 wire/core 类型。状态存储可以使用 JSON value，但任务请求、选项、事件与结果不能使用动态 value 中转。

## 统一任务引擎

每个任务实现 `EpubTask`：

- 声明 `TaskType`；
- 校验对应的 `TaskOptions`；
- 校验输入；
- 决定稳定输出后缀；
- 在 `EpubWorkspace` 上处理单本 EPUB。

`epub_tool_core::run` 统一处理输出目录、日志、批量进度、错误、跳过、结果汇总和最终事件。所有 EPUB 输出使用安全临时文件写入，并规范 `mimetype` 为第一个未压缩 ZIP 成员。

## 字体流水线

生产字体决策只有一条路径：

```text
EPUB members
  -> XHTML DOM + linked/inline CSS
  -> Stylo selector matching / cascade / computed style
  -> FontRequest(family stack, weight, style, stretch, character)
  -> FontFaceResolver(@font-face descriptors, unicode-range, src order)
  -> per-character font assignment
  -> FontEncryptionPlan
       -> font target scan
       -> encrypt_font
       -> decrypt_font
```

Stylo 负责选择器、级联和计算样式。外链 CSS、递归 `@import`、screen media、`@supports`、`@layer`、变量、继承、`!important` 和复杂选择器在同一引擎内处理。无法构建可靠计算结果时任务显式失败；没有第二套 cascade、手写 selector 或静默 fallback。

`FontFaceResolver` 保存多个 `@font-face`，按 family stack、style、weight、stretch、`unicode-range`、可解析 `src` 与来源顺序逐字符选择实际内嵌字体。字体扫描、加密与解密消费同一个 `FontEncryptionPlan`，不会各自重新判断字体。

字体容器层支持 TTF、OTF、WOFF、WOFF2：先得到 sfnt cmap，完成映射后重新写入原容器格式。CSS/OPF 的字体引用清理只消费已经选定的 family/path 集合，是任务完成后的资源清理，不参与 selector、cascade 或字符字体决策。

## 字体解密证据

每个候选混淆字符按以下步骤处理：

1. 从同一字体计划得到字体文件与字符；
2. 渲染实际字形；
3. 用内置 PP-OCRv6 ONNX 模型推理；
4. 保留每个时间步的 Top-5 token，并汇总稳定排序的文本候选；
5. 仅接受单字符且达到最低置信度的结果；
6. 其它结果写入复核标记。

复核标记包含原 codepoint、状态码、字体路径、置信度、Top-K JSON、原因和字形 PNG。低置信度、空结果、多字符结果或异常不会被猜测为某个字符。

## 运行资源

- OCR：`bundle-resources/ocr-models/PP-OCRv6_small_rec_onnx/`
- OpenCC：`bundle-resources/opencc/`
- macOS ONNX Runtime：由 `xtask` 下载、校验并解压到 `.desktop-runtime/`

桌面运行时从开发目录或 Tauri resource dir 定位资源，并通过 `EngineConfig` 显式传入共享核心。共享核心不推断平台路径；移动端首次运行将已打包文件复制到应用数据目录后以同样方式传入。

## 平台矩阵

| 平台 | 架构 / ABI | Runtime | OCR | CI 验证 |
| --- | --- | --- | --- | --- |
| Windows | x64、arm64 | in-process | ONNX Runtime | NSIS |
| macOS | x64、arm64 | in-process | ONNX Runtime | app、DMG |
| Linux | x64、arm64 | in-process | ONNX Runtime | deb、rpm |

目录选择、目录扫描、打开路径和输出文件访问均由桌面运行时直接处理。任务类型、运行时与字体 OCR 不因桌面平台而分叉。

## 验证边界

宿主单元/集成测试验证业务逻辑、类型化 contract 和进程内运行时。桌面安装包还需在目标系统完成启动、任务执行、输出和日志回归；代码签名、公证、商店上传属于外部凭据边界。
