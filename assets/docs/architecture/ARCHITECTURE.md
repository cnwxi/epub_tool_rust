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

桌面与 Android 使用唯一 `frontend/src/App.vue` 入口、protobuf 协议、命令适配器和任务引擎。`runtime/files.rs` 定义 `PlatformFiles`，按目标系统编译 `desktop_files.rs` 或 `android_files.rs`。Android 先将系统 URI 暂存到独立的应用缓存目录，保留文件名与任务后缀，读取失败时清理本次半成品，再把普通文件路径传入核心。未单独设置目录的任务通过 MediaStore 写入公共目录 `Download/EpubTool`。用户可按任务更换目录，前端保存系统文件选择器（SAF）返回的目录树 URI 和名称，平台层持久化读写授权并在执行前校验。平台层为每个批次创建临时输出目录，每本书生成后通过 `TaskReporter::publish_output` 流式写入目标目录，写入成功后才报告成功。外部打开事件排队后由前端读取。

能力查询控制目录选择、扫描、路径打开和字体入口。桌面与 Android 均启用 core 的 `font` feature；Android 使用 int8 OCR 模型和官方 AAR 提供的 ONNX Runtime，OpenCC 从 APK 资源提取至应用数据目录。设置和历史使用同一持久化服务，Android 文件位于应用沙箱。核心保留独立的 crate 和类型化接口，应用通过 Cargo `path` 使用同仓库的 `epub_tool_core/` 源码，不需要单独检出或发布核心。

输出目录按任务保存在 `epub-tool.output-dirs` 中。Android 更换目录或恢复默认时，先将完整配置写入同目录临时文件并原子替换 `app-state.json`，成功后才更新界面并释放其他任务已不再使用的原目录授权。写入失败时保留原配置和授权，回收本次新增且没有任务使用的授权。

## 核心 contract

`epub_tool_core::task` 定义：

- `TaskType`
- `TaskOptions` 及其类型化 option structs
- `TaskSpec`
- `TaskEvent`
- `TaskResult` / `TaskSummary` / `FileIssue`

`proto/epub_tool/v2/engine.proto` 保留跨前端 IPC 的 wire contract。`engine_adapter` 在边界一次性转换 wire/core 类型。状态存储可以使用 JSON value，但任务请求、选项、事件与结果不能使用动态 value 中转。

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

## 字体 OCR 性能与内存

字体解密是全流程中内存压力最大的任务，处理方式针对移动设备做了约束：

- 字形由 `ab_glyph` 按需解析轮廓，不再在加载字体时展开全部字形轮廓。此前每次 OCR 会为覆盖率完整的中文字体一次性建立数十万字形轮廓结构，单个字体即可占用数百 MB 常驻内存。
- OCR 输入按字形自身宽高比缩放，画布宽度至少为模型配置文本行宽度的一半，不再把每个字形补齐到完整的 320 像素训练宽度。该下限保留了窄字形的右侧零值上下文，识别质量与全宽基线一致，同时把单字形推理时间和激活内存降低约一半。
- 加密字体在 OCR 期间从 `EpubWorkspace` 中移出并由渲染器持有，不再复制字体字节；CSS 清理不再克隆整个成员表。
- 每个任务只解码一次 CSS，并在所有 XHTML 的 Stylo 计算中复用；相同的计算字体请求按样式驻留为共享引用。
- OCR 失败标记按目录缓存，避免按“章节 × 失败字符”重复生成标记字符串。
- ONNX Runtime 的 intra-op 线程上限为 4，单字形推理避免过度并行造成的同步与 arena 开销。
- Android 使用 int8 QDQ 模型（仅量化 Conv/MatMul），桌面继续使用 float 模型。int8 模型由 21 MB 降至约 5.5 MB，同一压力样本峰值 RSS 由 202 MB 降至 171 MB；桌面 CPU 速度与 float 基本持平，识别结果更保守（错误更少、低置信度复核更多）。Android 会话依次尝试 NNAPI、XNNPACK，任一不可用时回退 CPU。
- int8 模型固化参数：ONNX opset 13、QDQ、per-channel、权重 QInt8、激活 QUInt8、Percentile 99.999、只量化 `Conv`/`MatMul`。量化前先把 Constant 权重折叠为 initializer；仅量化 Softmax 以外的算子可避免 QDQ 在 CPU 上反而变慢。校准集为约 900 个常用/生僻 CJK 与 ASCII 字母数字字形，按生产预处理（48 高、最小 160 宽、BGR、`pixel/127.5-1`）生成。模型文件为 `PP-OCRv6_small_rec_int8_onnx/`，用 `npm run build:verify-ocr-model:int8` 校验。

`epub_tool_core/tests/ocr_pipeline_benchmark.rs` 是可选的手工基准，使用真实模型和宿主字体构造加密 EPUB，逐字符对比原始文本并输出耗时、失败数和峰值内存。它默认被忽略，只在需要重新评估模型宽度或性能时运行；同一文件还提供真实 EPUB 的字体加密/解密验证。

参考基准（macOS arm64、PP-OCRv6 small、Arial Unicode，2000 个生僻 CJK 字形）：

| 指标 | 优化前 | 优化后 |
| --- | ---: | ---: |
| 字体解密耗时 | 13.6 s | 5.5 s |
| 进程峰值 RSS | 579 MB | 202 MB |
| 正确 / 错误 / 失败字符 | 1013 / 317 / 670 | 1009 / 318 / 673 |
| 单字体加载阶段峰值 RSS | 437 MB | 57 MB |

常用字样本（250 字）耗时由 1.92 s 降至 0.80 s，正确字符 247→248。识别规则、置信度阈值和失败复核语义未改变；宽度调整只影响模型输入的零值上下文，不引入猜测替换。

### 工作区流式存储

`EpubWorkspace` 不再把 EPUB 解压后的所有成员保存在内存中：

- **CSS、XHTML/HTML 与不超过 2 MiB 的小型结构化 XML 默认进内存**，包括 OPF、NCX、`META-INF/container.xml`、`META-INF/encryption.xml` 和 SVG。字体样式计算、文本重写、清单解析和简繁转换都会反复读取这些文件，常驻可避免每次 `by_index` + inflate 和改写后的 spool 往返。
- 图片、字体、音视频、其他二进制以及超过 2 MiB 的文本在加载时只记录输入 ZIP 的成员索引，**不解压、不进内存**；任务读取时才按成员解压。
- 任务产生的新资源（例如压缩后的图片、重构后的字体、OCR 失败字形 PNG）统一追加到工作区的单个临时 spool 文件，`MemberStorage` 只保存偏移和长度，避免为每张图片保留 `Vec<u8>`。
- 输出时按成员流式复制：内存成员直接写入，ZIP 成员从输入包按索引读取并复制，spool 成员按偏移读取；单成员使用 64 KiB 缓冲，不构造完整输出映射。
- 工作区临时目录由 `EngineConfig::temp_dir` 指定；Android 使用应用缓存目录，桌面回退到系统临时目录。工作区 `Drop` 时清理整个临时目录，成功、失败和跳过路径都不会遗留文件。
- Android 每本书写入完成或失败后清理临时输出。历史记录只保留摘要。缓存清理保留队列、草稿及排版素材引用的文件，清除仅由旧历史引用的临时结果。已保存到下载目录或自选目录的文件不受影响。
- `members_size()` 仅用于测试；生产代码通过 `member_names`、`read_member`、`with_member_bytes`、`insert_member`、`take_member_storage` 和 `replace_members` 访问成员。

实测：64 MB 单图片 EPUB 执行 `reformat_epub`，峰值 RSS 由约 147 MB 降至约 13 MB，耗时基本不变（约 0.9 s）。基准入口为 `epub_tool_core/tests/workspace_streaming_benchmark.rs`，默认忽略，通过 `EPUB_TOOL_BENCH_EPUB` 指定输入。图片压缩、元数据编辑中的封面替换和字体任务均按单资源处理，不再把全部图片或字体同时读入内存。

仍旧保留单成员 128 MB、总解压 768 MB 的安全上限；超过上限时返回明确错误，而不是让进程被系统杀死。

## 运行资源

- OCR（桌面）：`bundle-resources/ocr-models/PP-OCRv6_small_rec_onnx/`
- OCR（Android）：`bundle-resources/ocr-models/PP-OCRv6_small_rec_int8_onnx/`
- OpenCC：`bundle-resources/opencc/`
- macOS ONNX Runtime：由 `xtask` 下载、校验并解压到 `.desktop-runtime/`
- Android ONNX Runtime：由 `xtask` 从官方 AAR 下载、校验并解压到 `.android-runtime/`，`src-tauri/build.rs` 按 ABI 同步到 `jniLibs`

桌面运行时从开发目录或 Tauri resource dir 定位资源，并通过 `EngineConfig` 显式传入共享核心。共享核心不推断平台路径；Android 首次运行将 int8 模型和 OpenCC 词典复制到应用数据目录后以同样方式传入。

## 平台矩阵

| 平台 | 架构 / ABI | Runtime | OCR | CI 验证 |
| --- | --- | --- | --- | --- |
| Windows | x64、arm64 | in-process | ONNX Runtime | NSIS |
| macOS | x64、arm64 | in-process | ONNX Runtime | app、DMG |
| Linux | x64、arm64 | in-process | ONNX Runtime | deb、rpm |
| Android | arm64-v8a、armeabi-v7a、x86_64、x86 | in-process | int8 ONNX Runtime（NNAPI/XNNPACK，CPU 回退） | APK |

目录选择、目录扫描、打开路径和输出文件访问均由桌面运行时直接处理；Android 使用系统文件选择器、应用内暂存和自动保存。任务类型、运行时与字体 OCR 在桌面和 Android 上共用同一核心，但移动端使用 int8 模型并依赖执行提供程序加速。

## 验证边界

宿主单元/集成测试验证业务逻辑、类型化 contract 和进程内运行时。桌面安装包还需在目标系统完成启动、任务执行、输出和日志回归；代码签名、公证、商店上传属于外部凭据边界。
