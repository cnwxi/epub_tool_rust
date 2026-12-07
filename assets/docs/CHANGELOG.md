# 更新日志

### 26.12.7
处理日志改为在任务页直接导出当前 log.txt，桌面与移动端行为一致；移动端不再需要进入设置页导出会被后续任务覆盖的日志文件。<br>
资源重写任务保留未登记文件时，日志列出具体的 EPUB 内部路径，不再只报告数量。<br>
移除设置页「日志与设置文件」区块，统一桌面与移动端设置页；桌面端日志与设置文件路径仍可在关于页查看。<br>

### 26.12.6
合并文件重构、文件加密与文件解密的重复任务实现，统一由 `RewriteTask` 驱动并收敛工作区测试夹具；前端任务类型改由 `TASK_TYPES` 单一清单派生，清理无用样式、变量和遗留的 `pytest.ini`。<br>
收敛桌面文件扫描与路径辅助，重复的 `.epub` 扩展名判断抽为 `is_epub_file`，桌面专用路径函数按目标平台编译。<br>
统一任务页布局与操作区：字体面板的「刷新」移到描述下方全宽展示，处理日志按钮移到标题下方并列；输出目录信息并入卡片，选择/重置按钮等宽；卡片标题、描述与内容间距统一。<br>
卡片操作按钮统一为描边样式，禁用态统一为灰色填充；移除各页面标题上方的辅助标签。简繁默认方向改为繁体转简体；图片质量默认值改为 80，质量与 OCR 置信度统一按百分比展示。<br>
Android 设置页与更新提示恢复与桌面一致的下载入口，通过系统浏览器打开 Release 页面；版本卡片整体作为下载入口，仅保留当前版本、最新版本、最近检查与入口提示，移除独立按钮和重复状态说明。<br>
更新检查在 GitHub API 受限时自动回退 jsDelivr 的 GitHub tags 列表，单次请求超时 4 秒；两个源都不可用时仍可通过版本卡片打开 Release 页面。<br>

### 26.12.3
重做前端视觉系统：统一雾灰背景、深青强调色、状态色、表面和边框 token，并同步更新界面设计规范。<br>
优化任务页自适应瀑布流布局，按窗口宽度切换双列与单列排列，调整任务配置、文件队列、日志、结果和字体面板的空间布局。<br>
优化导航与任务操作：精简品牌区，新增跳转到主内容入口，统一 EPUB 导入区按钮样式；空队列时禁用清空和执行操作，减少重复标题与装饰。<br>
新增浅色、深色和跟随系统三种主题模式，并在系统主题变化时即时同步。<br>
统一概览图表与状态卡的颜色，成功、跳过和失败状态复用同一套语义色 token。<br>
更新应用图标为带浅色主题底色的圆角矢量书本图案，并同步生成 PNG、ICO 与 ICNS 图标资源。<br>
优化字体 OCR 解密的内存与性能：字形轮廓改为按需解析，不再在加载字体时展开全部字形，覆盖率完整的中文字体常驻内存由数百 MB 降至字体文件本身大小。<br>
OCR 输入宽度改为按字形自然比例缩放，最小画布取模型配置文本行宽度的一半，不再把每个字形补齐到完整训练宽度；识别质量保持基线水平，单字符推理耗时和激活内存明显下降。<br>
字体 OCR 期间将加密字体移出工作区并由渲染器持有，CSS 清理不再克隆全部成员；每个任务只解码一次 CSS，相同计算字体样式驻留复用，OCR 失败标记按目录缓存。<br>
ONNX Runtime 会话限制 intra-op 线程数量，避免单字形推理在桌面与移动设备上过度并行。<br>
修复字体扫描、加密和解密遇到 `display: none` 子树（例如导航文件中的 `hidden` landmarks）时误报「Stylo 未返回计算字体样式」并导致字体列表为空的问题；字体扫描与加密仍按 Stylo 结果跳过不渲染的内容，解密则为隐藏文本计算与 `display` 无关的字体级联并同步改写，避免 OCR 解密删除字体后隐藏导航遗留密文，错误信息也会带上对应的 XHTML 文件。<br>
修复字体 OCR 解密选择多个字体时的输出完整性：仅为实际需要 OCR 的字体移出工作区，未产生替换或失败结果的选中字体及其 CSS、OPF 清单项保留在输出中。<br>
Android 启用字体 OCR：新增 int8 QDQ 量化模型 `PP-OCRv6_small_rec_int8_onnx`（约 5.5 MB），仅量化 Conv/MatMul；移动端首次启动将模型解包到应用数据目录，会话优先尝试 NNAPI、其次 XNNPACK，初始化失败时回退 CPU。<br>
Android 构建启用 core 的 `font` feature 并打包 int8 OCR 模型；平台能力开放字体扫描、加密与 OCR 解密入口，目录扫描和路径打开仍保持桌面专属。<br>
新增 `npm run build:verify-ocr-model:int8`，用同一 ONNX Runtime 校验 int8 模型的输入输出形状与 CTC 类别数。<br>
工作区改为流式存储：仅 CSS 与 XHTML/HTML 默认进内存，图片、字体、OPF、NCX 等资产按输入 ZIP 索引惰性读取；任务生成的新资源写入单一临时 spool 文件，输出时流式复制。64 MB 单图片 EPUB 的 `reformat_epub` 峰值 RSS 由约 147 MB 降至约 13 MB，耗时基本不变。<br>
修复 Android 字体扫描命令仍返回“Android 不支持字体扫描或 OCR”占位错误的问题，字体列表、字体加密与 OCR 字体解密入口在 Android 上可用。<br>
工作区常驻成员扩展为 CSS、XHTML/HTML 与不超过 2 MiB 的 OPF、NCX、container/encryption XML、SVG；这些结构化文本不再每次从输入 ZIP 解压或改写后额外写入 spool，图片、字体、大文本和其他资产仍按需读取。<br>
Android 工作区临时目录改用应用缓存目录，工作区销毁时自动清理；新增流式存储单元测试，覆盖懒加载、spool 写入和字节级往返。<br>
ZIP 成员流式复制在声明长度后继续读取到 EOF，损坏成员会触发并传播 CRC 校验错误，不再以新校验值重新打包。<br>
EPUB 重写后的 XHTML、CSS、NCX 与 OPF 复用工作区常驻策略，超过 2 MiB 的文本写入 spool，避免多章大文本在写出前累积占用内存。<br>
Android OCR 的 NNAPI/XNNPACK 注册改为显式失败：注册失败会按 NNAPI、XNNPACK、CPU 的顺序继续回退，不再把 CPU 会话误报为 NNAPI。<br>
Android 支持选择目标文件夹批量导出全部处理结果；结果缓存按历史记录条数自动清理，超出保留条数的旧结果和不再被队列引用的导入暂存会被删除，已导出文件不受影响。<br>
修复 Android `armv7`、`x86_64` 与 `x86` 构建失败：四个 ABI 改用官方 ONNX Runtime Android AAR 中的 `libonnxruntime.so`，由 `src-tauri/build.rs` 按目标 ABI 链接并同步到 `jniLibs`，不再依赖仅覆盖 `aarch64` 的 `ort-sys` 预编译包，同时保留 NNAPI 与 XNNPACK。<br>
macOS 与 Android 的 ONNX Runtime 依赖归档统一托管在项目 GitHub prerelease（`deps-onnxruntime-c-1.24.3`、`deps-onnxruntime-android-1.24.3`），构建链路不再访问上游 CDN 或 Maven Central；Android AAR 经 SHA-256 校验后发布到该 prerelease。<br>
Android 构建在 `tauri android init` 后由 `xtask` 为生成工程注入 Gradle 镜像：为 `buildSrc` 增加独立的 `pluginManagement`，并在根工程与 `buildSrc` 的 repositories 中优先使用 Google Maven Central 镜像和阿里云镜像，避免 CI 共享出口 IP 访问 Maven Central 被 429 阻断 APK 组装。<br>
### 26.11.30
将桌面端和 Android 共用的 `epub_tool_core` 源码并入应用仓库，通过本地 Cargo 路径依赖构建，不再依赖独立仓库的 Git tag。<br>
EPUB 重排、文件名加密与解密时，未在 OPF 清单登记且未发现静态引用的附加文件（例如 `*-downloaded` 标记）会按原包内路径和原始字节保留；检测到引用或输出路径冲突时会报错，不会静默删除或覆盖。<br>

### 26.10.17

完善桌面与移动端界面适配：新增键盘焦点、触屏目标尺寸、减少动态效果和不支持毛玻璃时的回退；补齐横屏安全区与 Windows Mica 阴影适配。<br>
抽取设置滑块、日志和任务结果组件，统一样式并压缩重复模板。<br>

### 26.9.22
修复版本更新提示条按钮被全局换行规则挤成竖排圆形的问题；文案与胶囊按钮保持同一行，按钮不再被压缩换行。<br>

### 26.9.21
升级 `epub_tool_core` 至 `v26.9.21`。<br>
修复 EPUB 解密：ZIP 成员使用 UTF-8 文件名但未设置 language encoding 标志时，OPF 中百分号编码的中文 href 无法匹配实际资源。<br>

### 26.9.16
调整安卓客户端UI样式。
统一日志导出默认文件名为 `log.txt`，与应用实际日志文件保持一致。<br>
更新应用版本号并同步 Tauri、Cargo 与 Android 发布配置；补充版本号维护字段和文件说明。<br>

### 26.9.15
完成 Android 平台文件处理与资源管理能力并合并至统一桌面工程；桌面端与 Android 共用同一套前端、Tauri 入口、协议和 Rust 运行时。<br>
增强 Android APK 版本校验，确保生成的 `versionName` 与 Cargo 和 Tauri 配置保持一致。<br>

### 26.8.25
将平台无关的 EPUB、字体、图片和文本处理逻辑抽取至独立的 `epub_tool_core` 仓库；桌面端固定依赖 `v26.8.25`，继续通过类型化任务契约执行统一核心。<br>
保留 Tauri IPC、桌面进程内运行时、OCR/OpenCC 资源定位、窗口与 UI 适配；删除客户端中的重复 Rust 业务实现和核心回归测试。<br>

### 26.8.11
完成纯 Rust 统一业务内核重构：Windows、macOS、Linux、Android 与 iOS 全部在应用进程内执行同一个 Rust 核心，共享同一套 `TaskSpec`、`TaskOptions`、`TaskEvent` 与 `TaskResult`，不再启动任务子进程。<br>
全部现有 EPUB、字体、图片和简繁转换任务迁移至 Rust；删除 Python 后端、sidecar、依赖、生成代码、测试脚本及构建发布链路中的 Python 运行时要求。<br>
字体扫描、加密与 OCR 解密统一使用 Stylo 计算样式和共享字体决策计划，支持 family stack、weight、style、stretch、`unicode-range`、多 `src`、继承、CSS 变量、`!important` 与复杂选择器。<br>
完善 TTF、OTF、WOFF、WOFF2 的 cmap 读取、改写与原容器格式回写；OCR 解密保留置信度、Top-K 候选、失败状态和字形图片，低置信度结果不再猜测替换。<br>
接入 Android 与 iOS 的 ONNX Runtime 和 OCR 资源准备流程，移动端启用字体解密；新增 Rust `xtask` 负责模型校验、移动 ORT 下载校验、目标库提取和移动构建。<br>
重建 CI 质量门禁与跨平台构建矩阵：桌面覆盖 Windows、macOS、Linux 的 x64/arm64，Android 覆盖四种 ABI，iOS 覆盖 device Rust library 与 arm64 simulator app 编译验证。<br>
补充 Rust 单元测试、统一核心集成测试、进程内运行时回归，以及真实加密字体 EPUB 的 OCR 解密回归；同步更新架构、协议、本地开发、构建与发布文档。<br>
字体 OCR 进度改为首个字符、每 100 个字符及最后一个字符更新，类型化核心进度按批量文件位置折算为总体 `0..100`，并保证界面进度不回退；百分比统一显示一位小数。<br>
保持既有发布产物范围：Linux 仅生成 `deb/rpm`，Windows 仅生成 NSIS `Setup.exe`，macOS 生成 app/DMG。<br>

### 26.7.29
桌面应用任务执行、构建、打包与发布链路切换为纯 Rust 后端；Python 仅保留为黄金样本回归、问题定位与 OCR 模型维护工具，不再作为运行时 sidecar。<br>
迁移 EPUB 基础处理、图片处理、简繁转换、EPUB 加解密、字体加密与字体 OCR 解密至 Rust，并将 OpenCC 词库和 OCR ONNX 资源纳入版本管理与打包资源。<br>
保留 Protobuf + Buf 作为 Vue、Tauri 与 Python 黄金样本之间唯一的版本化协议源；Rust 任务引擎新增适配层，将 `EngineRequest` 的任务与 options oneof 转为内部任务输入，并将事件与结果重新包装为 `EngineEvent` / `EngineResponse`。<br>
更新本地开发、构建打包、任务协议与 CLI 文档，默认 `cargo run` 运行桌面应用二进制。<br>
调整 Linux x64 发布构建环境至 Ubuntu 24.04，以满足 Rust ONNX Runtime 预编译库对 glibc 2.38+ 符号的链接要求；该 Linux 产物的最低 glibc 运行时版本相应提高。<br>
恢复 Linux ARM64 发布构建：Rust ONNX Runtime 提供 `aarch64-unknown-linux-gnu` 预编译库；该产物同样要求 glibc 2.38+，首次 Linux ARM64 CI 运行将完成端到端构建验证。<br>
保留 macOS Intel 与 Apple Silicon 的发布矩阵，并由 CI 在各目标平台实际验证 Rust ONNX Runtime 的打包兼容性。<br>
恢复 Windows ARM64 发布构建：Rust ONNX Runtime 提供 `aarch64-pc-windows-msvc` 预编译库；首次 Windows ARM64 CI 运行将完成端到端构建验证。<br>
收敛平台安装包类型：Linux 仅生成 `deb/rpm`，Windows 仅生成 NSIS `Setup.exe`，避免 Windows 构建下载 WiX/MSI 工具链时受网络中断影响。<br>

### 26.7.25
完善 GitHub Actions 发布工作流：支持正式发布与预发布渠道选择。<br>
发布正文留空时自动提取对应版本的更新日志，并附加默认安装说明；找不到版本记录时主动终止发布。<br>
统一更新日志版本标题格式，并补充版本号、更新日志与发布正文提取规则的维护文档。<br>
修复自定义输出目录不存在或失效时的处理逻辑：任务运行器会创建缺失目录，桌面端会在检测到无效路径时将详情写入处理日志并恢复为源文件同级目录。<br>
新增输出目录校验命令，避免任务因路径配置失效而写入错误位置；清理重复的输出路径辅助函数并补充回归测试。<br>

### 26.7.23
重组 Python EPUB 处理服务目录：按 `epub/`、`font/`、`image/`、`text/` 与 `utils/` 划分实现，并同步更新任务加载与 sidecar 打包配置。<br>
统一各任务的输出文件后缀为任务脚本名；简繁转换使用 `chinese_convert_tc` 或 `chinese_convert_sc` 方向后缀。<br>
优化 WebP 转图片与图片压缩：透明图片默认无损转 PNG，非透明图片转 JPEG；新增 JPEG 质量与 PNG 降色选项，并同步更新资源清单和内容引用。<br>
修复图片引用重写：保留 `srcset` 中 Data URI 的内部逗号，并支持无描述符的逗号分隔图片候选同步更新。<br>
优化 macOS DMG：构建镜像时写入自定义卷图标标记，改善 Finder 中的安装包展示。<br>

### 26.7.22
扩展统一任务协议与桌面任务入口：新增图片压缩、图片转 WebP、更换封面、简繁转换等 EPUB 处理能力，并统一任务命名、输出路径、前端配置与 Python sidecar 打包依赖。<br>
新增安全 EPUB 工作区：校验 ZIP 成员路径、重复成员、解压大小与异常压缩比，并在输出时规范化 `mimetype` 位置和压缩方式。<br>
优化图片处理：图片压缩仅保留更小结果；图片转 WebP 会完成 JPG、PNG、BMP 的格式转换并保留已有 WebP 原始字节；图片与封面引用会同步更新 OPF、正文、CSS、SVG 与 NCX。<br>
优化更换封面：支持按书指定 JPG、PNG、WebP 封面，兼容 URL 编码的 OPF 路径，并更新常见内容页中的旧封面引用。<br>
新增 OpenCC 简繁转换：按 XML 声明或 BOM 识别原始编码读取文本，输出统一转换为 UTF-8，同时保留资源路径、ID、CSS 与脚本内容。<br>
补充新任务、EPUB 安全处理、引用更新、编码转换和 Worker 协议的自动化测试。<br>

### 26.7.21
重构桌面端信息架构：新增“功能概览”与独立“处理引擎”页面，侧边栏按概览、工具与系统分组展示；功能概览集中展示累计处理统计及各类任务入口。<br>
优化处理引擎管理：运行状态与 Worker 进程信息改为等宽双列卡片，最近任务历史迁移至处理引擎页面，并保留手动重启与自动恢复配置。<br>
优化设置交互：自动检查更新改为页头开关，日志与设置文件路径改为可直接打开的卡片；清理未使用的前端计算值与样式。<br>
统一界面动画策略为始终保留完整动效。<br>
修复 macOS DMG 安装引导：镜像现同时提供应用程序与 `Applications` 快捷方式，支持将 `.app` 直接拖拽至“应用程序”目录完成安装；本地和 GitHub Actions 构建均已覆盖。<br>

### 26.7.15
修复 Windows 下 Python Worker 输出包含孤立 UTF-16 代理字符时，Rust 无法解析 JSON 事件并导致处理引擎自动恢复及手动重启持续失败的问题；所有 Python 到 Rust 的 JSON Lines 输出现会统一净化非法代理字符，同时保留合法 Unicode 字符。<br>
修复 Windows 使用不同系统代码页时，Python Worker 可能错误解码 Rust 发送的 UTF-8 请求并导致中文文件路径乱码的问题；Worker 标准输入现固定使用严格 UTF-8 解码。<br>
规范 pytest 默认测试收集范围，避免误收集本地 `fixtures/` 目录中的测试文件。<br>

### 26.7.12
优化常驻 Python Worker：通过 JSON Lines 长连接复用处理模块与 OCR 运行时，新增父进程存活监控、运行状态展示、异常自动恢复与手动重启能力。<br>
优化 sidecar 启动与打包：改为 PyInstaller 目录式布局，完善 Tauri 资源复制和运行时查找逻辑，避免单文件 sidecar 的解压启动开销。<br>
补充 Worker 协议、任务模块按需加载及 ONNX-only sidecar 的测试覆盖。<br>

### 26.7.11
完善本地开发与编译文档：新增跨 macOS、Windows、Linux 的环境配置、依赖准备、Python sidecar 二进制编译、桌面打包及 `cargo metadata` 报错排查说明。<br>
更新开发环境 Node.js 版本至 `24.18.0`。<br>
README 新增桌面端界面预览，清理未使用的图片资源。<br>
重构项目结构。<br>

### 26.7.10
优化多看 slim 图片处理：解密与加密流程均改为只根据图片 `href` 文件名识别 `~slim`、`_slim`、`-slim` 或 `slim` 后缀，不再因 manifest `id` 包含 slim 而误判；同名 slim 图片会与原图使用统一基础 id / 文件名，并规范化输出为 `~slim`。<br>
修复资源链接携带 fragment 时的重命名问题：`decrypt`、`encrypt` 与 `reformat` 流程现在会先拆分字面 `#`，仅对路径部分解码、匹配和重命名，最后原样拼回 fragment，避免图片、CSS、字体、音视频、脚本、TOC 与 OPF guide/reference 中的 `#fragment` 丢失。<br>
修复 `%23`(#) 文件名被误判为 fragment 的问题，保留外部 URL、纯 fragment 和 CSS `url(#id)` 这类本地片段引用不被重写。<br>

### 26.7.9
修复输出 EPUB 的 OPF 元数据标记写入逻辑：工具生成标记现在会写入既有 `<metadata>` 节点，避免额外生成空标题的第二个 `<metadata>`，导致部分阅读软件无法正常显示书籍名。<br>

### 26.7.1
为本工具处理后生成的 EPUB 增加 OPF 元数据标记：输出文件的 `content.opf` 会写入 `<meta name="generator" content="Epub Tool" />`，便于识别由本工具生成或处理过的 EPUB。<br>
暂时注释 GitHub Actions 中的 medium OCR 发布矩阵，仅发布 small OCR 安装包，降低发布资产数量与体积；medium 模型仍保留本地维护和验证入口。<br>
扩展 GitHub Actions small 版构建矩阵：Linux、Windows、macOS 均覆盖 x64 与 arm64 两种架构。<br>

### 26.6.17
优化字体解密 OCR 失败占位字形显示：提高内联失败图片样式优先级，补充 `line-height:1`、`max-height:none!important` 与 `display:inline-block!important`，并调整图片高度和 baseline 对齐，减少失败字形在正文中偏小的问题。<br>

### 26.6.16
增强 EPUB 内嵌字体扫描与 `@font-face` 映射：`.woff2` 字体文件现已参与字体 family 识别、目标字体选择和正文字符归属。<br>
新增 `brotli` 基础依赖，为 WOFF2 字体解析与处理提供运行时支持。<br>
完善 CSS 导入条件解析：`@import url(...) supports(...)` 会按 supports 条件决定是否加载，避免不支持的导入规则污染字体映射。<br>
修复字体解密 OCR 字符归属：按最终生效字体选择器规则与继承关系收集文本，避免 class 与 `p` 等重叠选择器导致同一字符被错误归入多个字体。<br>
为字体解密增加当前字体 cmap 缺字过滤，跳过没有 glyph 的待 OCR 字符，减少无意义的 `OCR_EMPTY` 占位。<br>
同步优化字体加密的字符归属逻辑，避免加密阶段在重叠选择器下重复收集和替换文本。<br>
优化 OCR 失败回写 HTML：span 内只渲染字形缩略图，补充 `data-original-char`，并将字码、原始字符、错误类别写入图片 `alt`，提升未人工读校 EPUB 的可读性。<br>
记录后续字体选择精度方向：同一 `font-family` 下存在多个 `@font-face` 文件时，需要继续按 `font-weight`、`font-style`、`unicode-range` 和 CSS 后声明优先规则精确选择实际字体文件。<br>

### 26.6.15
修复字体混淆排版异常：混淆码位还原为旧版本使用的韩文音节区，并改为在原字体上就地更新 Unicode cmap，保留原字体度量、布局表与标点映射，避免阅读器两端对齐时出现异常大间距。<br>
优化字体混淆字母数字处理：半角拉丁字母数字仅在半角 ASCII 字母数字池内混淆，全角拉丁字母数字仅在全角字母数字池内混淆，标点符号继续保留原码位，避免半角字符被替换为宽字符造成排版异常。<br>
调整 GitHub Actions 发布构建：每个平台同时产出 small 与 medium 两类 OCR 安装包，本地默认构建使用 small 版。<br>
优化字体解密 OCR 高级选项交互：将 OCR 置信度阈值改为滑动条，步进为 `0.05`，保留原有默认值与任务请求传参逻辑。<br>
调整 OCR 字符范围下拉菜单样式：降低透明感、增加展开层级阴影，并在菜单打开时提升字体设置卡片层级，避免视觉上被下方“过程 / 处理日志”区域压住。<br>
统一 OCR 置信度相关界面文案为“OCR置信度阈值”，并优化阈值数值显示样式与滑动条区域对齐。<br>
更新 GitHub Release 安装提示：明确推荐使用 small 版安装包，速度更快且与 medium 版精度差异较小。<br>

### 26.6.14
优化 Python sidecar 打包体积：移除 OpenCV 运行依赖，OCR 图像缩放改用既有 Pillow 实现，打包后的后端可执行文件由约 78M 降至约 38M。<br>
清理未使用的 Python 运行依赖：移除 `pypdfium2`、`pyclipper`、`shapely`、`imagesize`，减少默认依赖安装和 sidecar 构建维护面。<br>
优化本地与发布构建流程：升级 GitHub Actions 相关依赖，调整构建脚本命名与说明，明确本地打包需安装 `requirements/requirements.txt` 与 `pyinstaller`。<br>
拆分 OCR 维护依赖：默认运行与打包仅使用 ONNX Runtime 依赖，Paddle 模型下载和 Paddle2ONNX 转换依赖迁移到 `requirements/requirements-ocr-conversion.txt`，避免默认构建安装维护期依赖。<br>
更新 OCR 模型维护文档与测试说明：补充 ONNX 模型校验、转换命令和 CLI 使用说明，测试用例同步适配新的依赖入口。<br>
修正字体解密维护提示：PaddleOCR 源模型仅作为 ONNX 模型刷新来源，默认字体解密继续使用内置 `PP-OCRv6_small_rec_onnx` 模型。<br>
优化字体解密 OCR 标点处理：与字体加密保持一致，真实中文标点不再进入 OCR；私用区混淆码位被识别为半角句号时归一为中文句号，并对句号等小字形启用自适应放大渲染，提升标点识别稳定性。<br>
调整 bundle 资源目录占位文件，确保打包资源目录结构可被版本管理保留。<br>

### 26.6.13
修复文件解密流程：检测到 `META-INF/encryption.xml` 标记 Text/Styles 资源时不再直接跳过，而是记录风险日志后继续尝试反混淆重构；若资源内容确实无法读取，则返回明确错误并中止处理。<br>
调整字体混淆字符范围：仅混淆中文、全角字母、全角数字等东亚宽字符；半角英文、半角数字、标点、符号与空格保持原码位，避免破坏英文断行、字距和标点避头规则。<br>
修复字体混淆子集裁剪逻辑：未参与混淆的半角字符与标点仍写回字体 `cmap`、字形和 metrics，避免生成字体缺字或触发阅读器字体回退。<br>

### 26.5.7
修复 macOS 上 ad-hoc 签名应用因 Hardened Runtime 强制要求公证导致的启动拦截：关闭 `hardenedRuntime`。<br>
优化设置页路径工具区域布局：桌面端双列对齐，窄屏自动退化为单列。<br>

### 26.4.18
重构桌面版任务页布局：`任务配置 / 文件队列 / 字体范围 / 处理日志 / 最近一次执行摘要` 统一接入真正的 Masonry 分列，桌面宽度下按最短列补位，窄屏自动退化为单列。<br>
统一任务页滚动容器层级：`file-table`、`log-list`、`result-block` 收敛为轻量滚动托盘，内部项继续保留卡片阴影，修复待处理列表阴影截断、矩形溢出与容器实现不一致的问题。<br>
统一“功能执行 / 设置 / 关于”三类页面的主画布与卡片底色体系，侧边栏改为固定不随右侧内容滚动，页面层级更稳定。<br>
精简并修复左右两侧自定义滚动条实现：轨道与 thumb 统一绑定真实滚动容器和实际可用高度，补齐滚动、尺寸变化与内容变化刷新，修复 thumb 与真实滚动比例不一致以及左侧滚动条仅在缩放窗口后出现的问题。
添加平台检测功能，根据平台设定UI效果。（MacOS透明毛玻璃，Windows、Linux磨砂玻璃）。更新版本号格式说明。更新彩蛋交互动画。添加设置持久化管理，添加设置文件路径显示与管理功能。<br>

### 26.4.11
修复 Windows 打包版控制台窗口与 Python stdout 编码问题：安装版不再额外弹出终端窗口，读取后端输出时兼容非 UTF-8 字节并恢复实时事件推送。<br>
修复日志路径判断与展示：开发环境继续写入仓库根目录 `log.txt`，打包版改为写入系统应用日志目录；设置页新增当前实际日志文件路径与 Windows/macOS/Linux 默认日志目录说明。<br>
修复任务执行过程中的实时反馈：任务进度、处理日志、待处理列表与最近一次执行摘要均按任务类型独立维护，并在执行过程中实时刷新。<br>
统一进度语义：任务执行与字体列表加载均改为显示“已完成 X/Y 本”，避免序号跳变或并发请求覆盖造成的误导。<br>
优化字体加密交互：新增文件后自动读取新 EPUB 的字体列表，刷新字体列表时只保留最后一次请求的进度更新。<br>
优化日志面板显示：界面中的“处理日志”改为倒序展示，便于优先查看最新输出；写入保存的日志文件仍保持原始顺序。<br>
新增输入源区域拖拽支持：支持在桌面端拖入 EPUB 文件或文件夹并自动递归收集 `.epub`，浏览器降级环境保留文件拖入支持。

### 26.4.9
新增 Tauri 桌面版界面，统一接入 `reformat`、`decrypt`、`encrypt`、`font_encrypt`、`transfer_img` 五类 EPUB 处理能力。<br>
新增 `python_backend/` 统一 CLI、JSON Lines 任务协议与运行器，桌面界面可显示任务进度、处理日志、执行摘要、失败与跳过原因。<br>
新增 Python sidecar 打包链路，桌面版打包时优先使用内置后端；本地开发环境下 sidecar 不存在时回退系统 Python。<br>
新增版本检查与 GitHub Release 跳转能力，支持自动检查更新、手动检查更新与下载最新版本。<br>
更新 GitHub Actions 打包 workflow，支持 Linux x64、Windows x64、macOS x64、macOS arm64 构建矩阵。<br>
整理 README 与核心文档，收口迁移期说明。

### 26.3.1
处理opf文件href属性值里出现< / >XML 保留字符，并且是“裸字符”出现在属性值中（没有写成 `&lt;` / `&gt;`）的情况导致标准 XML 解析器（如xml.etree.ElementTree.fromstring）直接报 not well-formed的错误。  
对DRM加密epub检测和忽略处理。

### 26.2.28
修复‘·’字符串过长windows显示超出可视范围的问题；迁移不再使用的代码至backup文件夹；增加推荐的epub处理工具仓库[epub-gadget]。

### 26.2.24
修复字体混淆在 CSS 选择器路径下的替换范围：由递归后代文本改为仅处理命中元素的直系正文文本节点，避免父子节点字体混用时出现跨节点误替换。  
字符采集阶段同步收窄为直系正文文本，统一“采集-映射-替换”口径，降低映射污染。  
新增 `iter_direct_text_nodes` helper，仅返回直系且可见的正文文本节点，并过滤注释节点。
字体加密筛选弹窗交互优化：修复列表区域不随窗口缩放的问题，支持窗口拉伸后列表区域同步扩展。  
改进长标签可读性：新增字体列表横向滚动条，便于查看 `[{epub}] 字体` 长文本。  
调整筛选按钮布局：`全选/反选` 按钮组整体居中显示。  
批量字体混淆目标改为“按书传递”：每本 EPUB 仅应用其自身勾选的字体 family，避免不同 EPUB 间同名字体互相影响。  
新增目标字体日志：在字体加密初始化时逐行输出本次将处理的目标字体 family。


更新测试样例文件：  
[下载链接](https://wwxq.lanzov.com/b0nz4q13i) 密码:8vfp

### 26.2.23
修复字体混淆写回HTML时的符号保真：保留原文中的实体格式（`&lt;`、`&gt;`），避免显示用标签文本被错误还原为真实标签导致XHTML标签不匹配。  
保护占位符实现：改用包含随机UUID的长token，降低与正文字符碰撞风险，提升实体保护逻辑鲁棒性。  
进一步修复占位符冲突边界：为每个实体单独生成并校验完整token，确保若正文中出现token样式文本也不会被误恢复替换。

### 26.2.15
修复字体混淆遗漏字体与符号实体化问题。修复字体混淆遇到无glyf字体时报错。调整字符清理逻辑，保留标点以减少字体回退造成的大间距。

### 26.2.13
优化字体加密选择与HTML列表生成，字体样式选择更新。增加加解密时对多看掌阅音视频私有属性文件链接的修改以修复加密后多看无法播放音频等问题。

### 25.11.23
绑定MACOS右键功能，移除界面中emoji，修改默认显示字体，设置最小显示宽高。

### 25.11.21
UI更新：界面布局调整，添加拖拽功能，添加简要使用说明。

### 25.7.6
删除字体混淆部分注释掉的无用代码，删除字符清理部分无效代码；调整界面默认宽度；调整、清理模块依赖。

### 25.6.17
优化文件处理，现在会删除处理失败的输出文件；简化UI部分代码，优化处理中进度条显示；black格式化代码；更新日志迁移到`CHANGELOG.md`

### 25.6.15
增加WEBP格式图片转换功能。https://github.com/cnwxi/epub_tool/issues/25<br>

### 25.4.27
界面更新，使用ttk控件替换tk以实现跨平台统一；功能更新，增加右键点击快速打开所在/输出文件夹、删除已添加文件、查看日志文件等功能，添加鼠标悬停显示更多信息功能，添加字体加密功能。https://github.com/cnwxi/epub_tool/issues/21<br>
使用 `20230418《ePub指南——从入门到放弃》编著：赤霓（第2版）`进行字体加密测试，执行过程无报错，具体查看内容有部分字符因复杂样式导致被意外混淆。 [下载链接](https://wwxq.lanzov.com/b0nz4q13i) 密码:8vfp<br>

### 25.4.23
移除命令行程序编译；移除mac编译-F参数；添加icon.icns图标适配macOS，优化显示效果；移除Ubuntu（Linux系统）编译。<br>

### 25.3.20
修复失效的自定义输出路径。<br>

### 25.3.1
图标打包进可执行文件。<br>

### 25.2.20
更新图标。<br>

### 24.12.25
修复在mac上的日志文件写入位置，更改日志写入方式，清理原始脚本中重复的无效循环。<br>

### 24.12.24
Update build.yml。<br>

### 24.12.23
调整UI、取消push自动构建。<br>

### 24.12.17
修复UI显示问题,分支整合。<br>

### 24.12.16
创建新分支并实现基本桌面 UI DEMO，功能已整合。<br>

### 24.11.17
添加文件夹手动选择需要处理文件，输入文件序号进行选择，不再是默认处理文件夹内全部epub文件，添加了输入检测提示，错误后会返回重新输入。<br>

### 24.10.24
修复未处理输入时拖入文件带引号导致的文件路径检查错误。<br>

### 24.9.9
因额外依赖库未打包到可执行文件，重新打包可执行文件。<br>
更新相关使用教程。<br>

### 24.9.8
为避免有人不会使用命令行工具，更新Windows系统下相关操作的基础流程。<br>
程序允许直接双击执行，后续再输入参数。<br>
对应操作忽略固定后缀跳过文件处理。_encrypt、_decrypt、_reformat<br>

### 24.8.29
修复混淆ID导致的反混淆不完全。修复存在异常opf时程序闪退问题。更新日志记录。https://github.com/cnwxi/epub_tool/issues/11<br>

### 24.8.28
整合代码，使用命令行批量处理epub文件。支持输入单个epub文件或epub文件所在文件夹，支持子目录遍历。修改输出路径，现为原epub文件同级路径，通过添加不同后缀`encrypt\decrypt\reformat`区分原文件和处理后文件。https://github.com/cnwxi/epub_tool/issues/11<br>

### 24.6.19
代码更新，使用相似度计算覆盖opf文件中未混淆的其他文件名情况。<br>

### 24.6.13
更新yml文件。<br>

### 24.6.12
针对cover页面未混淆的情况做更改。<br>
修改自动发布逻辑，修改py文件不触发CI，仅修改yml后触发。修改yml，无需手动执行才执行发布。<br>

### 24.6.8
CI配置文件更新。<br>

### 24.6.7
修改主函数逻辑，防止epub文件不存在导致的程序崩溃。<br>
加入CI自动构建。<br>
加入CI自动发布。<br>

### 24.5.28
修正`重构epub为规范格式_v2.8.3.py`中生成的content.opf文件内容格式。<br>

### 24.5.16
更改文件输出路径。<br>

### 24.5.9
针对多看~slim文件进行修改，处理html中使用`../`、`./`、`/`开头的链接。https://github.com/cnwxi/epub_tool/issues/1<br>

### 24.4.23
初始化仓库。<br>
